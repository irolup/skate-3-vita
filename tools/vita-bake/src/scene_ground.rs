//! The places of the win and team scenes, dropped onto the ground (part of `vita-bake career`). Retail does it when such a
//! scene starts (828600C0: a ray from 1 m above the row's position to 500 m below; 828230A8: the scene stands at the hit,
//! up is the ground's normal). The Vita has only the collision around the player then, and many of these places are far
//! away, so the bake asks the whole map. The rows' positions are 0 to 4 m above the ground.
use serde_json::Value;
use skate_data::skate_map::SkateMap;
use std::collections::BTreeMap;
use std::path::Path;

const ABOVE: f32 = 1.0;
const BELOW: f32 = 500.0;

/// A placed scene on its map, and the ground found under it: height, normal, the row's own height over it.
type Places = BTreeMap<String, Vec<([f32; 3], Option<(f32, [f32; 3])>)>>;

/// The height at which the vertical line through `at` meets an upward triangle, with its normal.
fn meets(points: [[f32; 3]; 3], at: [f32; 3]) -> Option<(f32, [f32; 3])> {
    let [a, b, c] = points.map(|p| p.map(f64::from));
    let (x, z) = (f64::from(at[0]), f64::from(at[2]));
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let (e1, e2) = (sub(b, a), sub(c, a));
    let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    // A wall or the underside of something: the line does not stop there.
    if n[1] <= 1e-9 {
        return None;
    }
    let side = |p: [f64; 3], q: [f64; 3]| (q[2] - p[2]) * (x - p[0]) - (q[0] - p[0]) * (z - p[2]);
    if side(a, b) < -1e-9 || side(b, c) < -1e-9 || side(c, a) < -1e-9 {
        return None;
    }
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let y = a[1] - (n[0] * (x - a[0]) + n[2] * (z - a[2])) / n[1];
    Some((y as f32, n.map(|v| (v / len) as f32)))
}

/// Calls `visit` with each placed scene that stands on the ground, and its row's map.
fn each(v: &mut Value, map: &str, stands: &dyn Fn(&str) -> bool, visit: &mut dyn FnMut(&str, &mut serde_json::Map<String, Value>)) {
    match v {
        Value::Object(o) => {
            let map = o.get("map").and_then(Value::as_str).unwrap_or(map).to_lowercase();
            if o.get("located").and_then(Value::as_bool) == Some(true) && o.get("scene").and_then(Value::as_str).is_some_and(stands) {
                visit(&map, o);
                return;
            }
            o.values_mut().for_each(|v| each(v, &map, stands, visit));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| each(v, map, stands, visit)),
        _ => {}
    }
}

fn position(o: &serde_json::Map<String, Value>) -> Option<[f32; 3]> {
    let p = o.get("position")?.as_array().filter(|p| p.len() == 3)?;
    Some(std::array::from_fn(|i| p[i].as_f64().unwrap_or(0.0) as f32))
}

/// Moves every placed win and team scene of the races and contests onto the ground of its map (`position`, `up`).
pub fn drop_scenes(install: &Path, doc: &mut Value) -> Result<(), String> {
    let table = std::fs::read(install.join("assets/private/hud/scene/scene_000.bin")).map_err(|e| format!("scene_000.bin: {e}"))?;
    let stands: std::collections::HashSet<String> = skate_data::scene_table::parse(&table)?.into_iter().filter(|s| s.on_ground()).map(|s| s.name).collect();
    let stands = |name: &str| stands.contains(name);
    let mut places = Places::new();
    for family in ["races", "contests"] {
        each(&mut doc[family], "", &stands, &mut |map, o| places.entry(map.to_owned()).or_default().extend(position(o).map(|p| (p, None))));
    }
    let maps: Vec<_> = std::fs::read_dir(install.join("maps")).map_err(|e| format!("maps: {e}"))?.flatten().map(|e| e.path()).collect();
    for (map, list) in &mut places {
        let file = maps.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == format!("{map}.skate")));
        let Some(file) = file else {
            println!("  scene places: {} on {map:?}, no such map: kept as they are", list.len());
            continue;
        };
        let sim = SkateMap::load(file)?;
        let rwcm = sim.extensions.iter().find(|e| &e.tag == b"RWCM").ok_or_else(|| format!("{map}: no retail collision"))?;
        skate_data::retail_collision::visit_clusters(&rwcm.payload, |_, triangles| {
            for t in triangles {
                for (at, ground) in list.iter_mut() {
                    let Some((y, normal)) = meets(t.points, *at) else { continue };
                    if y <= at[1] + ABOVE && y >= at[1] - BELOW && ground.is_none_or(|(g, _)| y > g) {
                        *ground = Some((y, normal));
                    }
                }
            }
            Ok(())
        })?;
        let over: Vec<f32> = list.iter().filter_map(|(at, g)| g.map(|(y, _)| at[1] - y)).collect();
        println!("  scene places: {} of {} on the ground of {map} (the rows stood {:.2} to {:.2} m over it)", over.len(), list.len(),
            over.iter().copied().fold(f32::MAX, f32::min), over.iter().copied().fold(f32::MIN, f32::max));
    }
    for family in ["races", "contests"] {
        each(&mut doc[family], "", &stands, &mut |map, o| {
            let Some(at) = position(o) else { return };
            let found = places.get(map).and_then(|l| l.iter().find(|(p, _)| *p == at)).and_then(|(_, g)| *g);
            if let Some((y, normal)) = found {
                o.insert("position".into(), serde_json::json!([at[0], y, at[2]]));
                o.insert("up".into(), serde_json::json!(normal));
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_meets_the_top_of_a_triangle_only() {
        let floor = [[0., 2., 0.], [0., 2., 10.], [10., 2., 0.]];
        let (y, n) = meets(floor, [1., 9., 1.]).unwrap();
        assert!((y - 2.0).abs() < 1e-6 && (n[1] - 1.0).abs() < 1e-6);
        assert!(meets(floor, [9., 9., 9.]).is_none(), "beside it");
        assert!(meets([floor[0], floor[2], floor[1]], [1., 9., 1.]).is_none(), "its underside");
        let slope = [[0., 0., 0.], [0., 0., 10.], [10., 10., 0.]];
        let (y, n) = meets(slope, [2., 9., 1.]).unwrap();
        assert!((y - 2.0).abs() < 1e-5 && n[0] < -0.7 && n[1] > 0.7);
    }

    /// How far the feet of every placed scene's skaters are from the ground, with the rows as they come and as baked.
    /// `SCENE_INSTALL`: the install; `NIS_FEET`: `the_scenes_feet_for_the_ground_check`'s output (skate-vita).
    #[test]
    fn the_feet_of_the_placed_scenes_are_on_the_ground() {
        use glam::{Mat4, Vec3};
        let (Some(install), Some(feet)) = (std::env::var_os("SCENE_INSTALL"), std::env::var_os("NIS_FEET")) else {
            eprintln!("skipped: SCENE_INSTALL or NIS_FEET not set");
            return;
        };
        let install = Path::new(&install);
        let mut clips: BTreeMap<String, Vec<(usize, Vec3)>> = BTreeMap::new();
        for line in std::fs::read_to_string(feet).unwrap().lines() {
            let c: Vec<&str> = line.split('\t').collect();
            let n = |i: usize| c[i].parse::<f32>().unwrap();
            clips.entry(c[0].into()).or_default().push((c[1].parse().unwrap(), Vec3::new(n(3), n(4), n(5))));
        }
        let table = skate_data::scene_table::parse(&std::fs::read(install.join("assets/private/hud/scene/scene_000.bin")).unwrap()).unwrap();
        let on_ground: std::collections::HashSet<String> = table.into_iter().filter(|s| s.on_ground()).map(|s| s.name).collect();
        let mut doc: Value = serde_json::from_slice(&std::fs::read(install.join("assets/private/challenges.json")).unwrap()).unwrap();
        type Row = (String, String, [f32; 3], [f32; 3], Option<[f32; 3]>);
        let rows = |doc: &mut Value| {
            let mut out: Vec<Row> = Vec::new();
            let three = |v: Option<&Value>| v.map(|v| std::array::from_fn(|i| v[i].as_f64().unwrap() as f32));
            for family in ["races", "contests"] {
                each(&mut doc[family], "", &|n| on_ground.contains(n), &mut |map, o| {
                    out.push((map.to_owned(), o["scene"].as_str().unwrap().to_owned(), position(o).unwrap(), three(o.get("direction")).unwrap(), three(o.get("up"))));
                });
            }
            out
        };
        let before = rows(&mut doc);
        drop_scenes(install, &mut doc).unwrap();
        let after = rows(&mut doc);
        assert_eq!(before.len(), after.len());
        // Every foot sample: its map's points with (row, baked, actor), and the highest ground at most 1 m over the foot.
        let mut points: BTreeMap<&str, Vec<([f32; 3], (usize, bool, usize), Option<f32>)>> = BTreeMap::new();
        for (i, (b, a)) in before.iter().zip(&after).enumerate() {
            let raw = Mat4::look_to_rh(b.2.into(), b.3.into(), Vec3::Y).inverse();
            // skate-vita `ground_frame`
            let up = a.4.map_or(Vec3::Y, Vec3::from);
            let level = Vec3::from(a.3).with_y(0.0);
            let level = if level == Vec3::ZERO { Vec3::NEG_Z } else { level };
            let baked = Mat4::look_to_rh(a.2.into(), (level - up * up.dot(level)).normalize(), up).inverse();
            for (actor, foot) in clips.get(&b.1).into_iter().flatten() {
                for (frame, is_baked) in [(raw, false), (baked, true)] {
                    points.entry(&b.0).or_default().push((frame.transform_point3(*foot).to_array(), (i, is_baked, *actor), None));
                }
            }
        }
        for (map, list) in &mut points {
            let Some(file) = std::fs::read_dir(install.join("maps")).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().to_lowercase() == format!("{map}.skate")) else { continue };
            let sim = SkateMap::load(&file).unwrap();
            let rwcm = sim.extensions.iter().find(|e| &e.tag == b"RWCM").unwrap();
            let cell = |v: f32| (v / 4.0).floor() as i32;
            let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
            for (i, p) in list.iter().enumerate() {
                grid.entry((cell(p.0[0]), cell(p.0[2]))).or_default().push(i);
            }
            skate_data::retail_collision::visit_clusters(&rwcm.payload, |_, triangles| {
                for t in triangles {
                    let span = |k: usize| (cell(t.points.iter().map(|p| p[k]).fold(f32::MAX, f32::min)), cell(t.points.iter().map(|p| p[k]).fold(f32::MIN, f32::max)));
                    let ((x0, x1), (z0, z1)) = (span(0), span(2));
                    for key in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
                        for &i in grid.get(&key).into_iter().flatten() {
                            let Some((y, _)) = meets(t.points, list[i].0) else { continue };
                            if y <= list[i].0[1] + 1.0 && list[i].2.is_none_or(|g| y > g) {
                                list[i].2 = Some(y);
                            }
                        }
                    }
                }
                Ok(())
            }).unwrap();
        }
        let all: Vec<_> = points.into_values().flatten().collect();
        for (i, row) in before.iter().enumerate() {
            let mut line = format!("{} {} place {:.2} up {:.2}", row.0, row.1, row.2[1] - after[i].2[1], after[i].4.map_or(1.0, |u| u[1]));
            for baked in [false, true] {
                line += if baked { " | baked" } else { " | row" };
                for actor in 0..8 {
                    let mut gaps: Vec<f32> = all.iter().filter(|p| p.1 == (i, baked, actor)).map(|p| p.2.map_or(99.0, |g| p.0[1] - g)).collect();
                    if gaps.is_empty() { continue }
                    gaps.sort_by(f32::total_cmp);
                    line += &format!(" {actor}:{:.2}({:.2}..{:.2})", gaps[gaps.len() / 2], gaps[0], gaps[gaps.len() - 1]);
                }
            }
            println!("{line}");
        }
    }
}
