//! Player reports about placed items (24 Dec 2026), played in a real session. Data-gated: `SKATE3_ASSET_ROOT` (the
//! install's `assets`) and `SKATE3_CATALOG_PAK` (a `vita-bake catalog` pack).
use glam::{Quat, Vec3};
use skate_core::input::xbox::XboxState;

use crate::live::Session;
use crate::object_dropper::Event;

const UP: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

fn assets() -> std::path::PathBuf {
    let assets = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::physics::dropped::mount_catalog(std::path::Path::new(&std::env::var_os("SKATE3_CATALOG_PAK").expect("SKATE3_CATALOG_PAK")), &assets));
    assets
}

/// A map with its park's bare lot (`DownTownSkatePark`) or a district.
fn session(map: &str) -> Session {
    let assets = assets();
    let map = skate_data::skate_map::SkateMap::load(&assets.join(format!("../maps/{map}.skate"))).unwrap();
    let mut s = Session::load_map(&assets, "Normal", Some(map)).unwrap();
    for _ in 0..60 {
        s.step(XboxState::default());
    }
    s
}

/// Places `item` (its catalogue name) with its origin at `at`, turned `yaw`, through the editor's own path.
fn place(s: &mut Session, item: &str, at: Vec3, yaw: f32) -> u32 {
    let assets = assets();
    let was_open = s.editor_open();
    if !was_open {
        s.open_editor().unwrap();
    }
    let id = s.dropper_catalog().unwrap().items.iter().find(|i| i.name == item).unwrap_or_else(|| panic!("no {item}")).id.clone();
    let dropper = s.dropper.as_mut().unwrap();
    let placed = dropper.editor.as_mut().unwrap().scene.drop_item(&id, at, Quat::from_rotation_y(yaw));
    dropper.apply(&Event::Placed(placed), &mut s.physics, &assets);
    if !was_open {
        s.close_editor();
    }
    placed
}

fn matrix(at: Vec3, yaw: f32) -> [[f32; 4]; 4] {
    let (sin, cos) = yaw.sin_cos();
    [[cos, 0.0, -sin, 0.0], UP, [sin, 0.0, cos, 0.0], [at.x, at.y, at.z, 1.0]]
}

/// A flat open spot of the ground near the skater: (x, z) of a `half` metre square whose heights agree.
fn flat(s: &Session, half: f32) -> Vec3 {
    let (p, _) = s.board();
    for ring in 0..60 {
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 16.0;
            let c = Vec3::new(p[0] + a.cos() * ring as f32 * 3.0, p[1], p[2] + a.sin() * ring as f32 * 3.0);
            let h = |dx: f32, dz: f32| s.physics.ground_below(c.x + dx, c.z + dz, c.y + 12.0);
            let Some(y) = h(0.0, 0.0) else { continue };
            let n = 12;
            let ok = (0..=n).all(|i| (0..=n).all(|j| h((i as f32 / n as f32 * 2.0 - 1.0) * half, (j as f32 / n as f32 * 2.0 - 1.0) * half).is_some_and(|v| (v - y).abs() < 0.01)));
            if ok {
                return Vec3::new(c.x, y, c.z);
            }
        }
    }
    panic!("no flat spot of {half} m near {p:?}");
}

/// The camera's downward angle, degrees.
fn pitch(s: &Session) -> f32 {
    let (_, now) = s.presentation().unwrap();
    let forward = now.camera.rotation * -Vec3::Z;
    -forward.y.asin().to_degrees()
}

#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn the_camera_stays_level_on_a_pad() {
    for (item, size) in [("none", 0.0), ("aa_padStreet_sm_Downtown", 0.75), ("aa_padStreet_lrg_Downtown", 3.0), ("aa_padVert_lrg_Downtown", 6.0)] {
        let mut s = session("DownTownSkatePark");
        let c = flat(&s, 14.0);
        eprintln!("== {item} at {c:?}");
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            if size == 0.0 {
                break;
            }
            place(&mut s, item, c + Vec3::new(i as f32 * 6.0 - 6.0, 0.0, j as f32 * 6.0), 0.0);
        }
        for on_board in [true, false] {
            for _ in 0..90 {
                s.step(XboxState::default());
            }
            s.teleport_ex(matrix(c + Vec3::new(0.0, size + 0.05, 0.0), 0.4), on_board).unwrap();
            for t in 0..240 {
                s.step(XboxState::default());
                if t % 40 == 39 {
                    let (_, now) = s.presentation().unwrap();
                    assert!(pitch(&s).abs() < 25.0, "{item} on_board {on_board} tick {t}: the camera looks {:.1} degrees down", pitch(&s));
                    eprintln!("  board {on_board} t {t} deck {:.2?} state {} cam {:.2?} pitch {:.1}", s.deck_position(), s.state_name(), now.camera.translation, pitch(&s));
                }
            }
        }
    }
}

#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn props_rest_on_a_pad() {
    let mut s = session("DownTownSkatePark");
    let c = flat(&s, 14.0);
    place(&mut s, "aa_padStreet_lrg_Downtown", c + Vec3::new(-3.0, 0.0, 3.0), 0.0);
    let names: Vec<String> = s.dropper_catalog().map(|c| c.items.iter().filter(|i| i.part == crate::object_dropper::Part::Props).map(|i| i.name.clone()).collect()).unwrap_or_default();
    eprintln!("{} props; pad at {c:?}", names.len());
    // The player away from it.
    for _ in 0..90 {
        s.step(XboxState::default());
    }
    s.teleport(matrix(c + Vec3::new(-10.0, 0.1, 0.0), 0.0)).unwrap();
    for name in names.iter().step_by(12) {
        for lift in [0.0, 0.5] {
            let id = place(&mut s, name, c + Vec3::new(0.0, 3.0 + lift, 0.0), 0.0);
            let y = |s: &Session| s.physics.dropped_body(id).and_then(|b| s.physics.prop_dynamics().unwrap().pose(b)).map(|p| p.0.y - c.y);
            let start = y(&s);
            for _ in 0..180 {
                s.step(XboxState::default());
            }
            eprintln!("  {name} lift {lift}: {start:?} -> {:?}", y(&s));
            assert!(y(&s).is_some_and(|y| y > 2.7), "{name} fell off or through the pad: {:?}", y(&s));
            s.physics.remove_dropped(id);
        }
    }
}

/// Pushes from `from` along `yaw` for `ticks`; every tick's (deck, speed, state).
fn ride(s: &mut Session, from: Vec3, yaw: f32, pushes: u32, ticks: u32) -> Vec<([f32; 3], f32, u32)> {
    for _ in 0..90 {
        s.step(XboxState::default());
    }
    s.teleport(matrix(from, yaw)).unwrap();
    let mut out = Vec::new();
    for t in 0..ticks {
        let mut pad = XboxState::default();
        if t > 30 && t < 30 + 40 * pushes && t % 40 < 14 {
            pad.buttons = 0x1000;
        }
        s.step(pad);
        assert!(s.error().is_none(), "{:?}", s.error());
        out.push((s.deck_position(), s.board().1, s.state_id()));
    }
    out
}

/// Rolling onto the wall and the cubes from each side: does the board lose speed at the foot?
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn the_foot_of_a_placed_piece_costs_no_speed() {
    let mut s = session("DownTownSkatePark");
    let c = flat(&s, 14.0);
    for name in ["dg_StadiumTransWall", "ab_Cubes", "oi_quarterpipe_md_Downtown"] {
        s.open_editor().unwrap();
        let b = s.dropper_catalog().unwrap().items.iter().find(|i| i.name == name).unwrap().cost.bounds;
        s.close_editor();
        let (lo, hi) = (Vec3::from(b[0]), Vec3::from(b[1]));
        let id = place(&mut s, name, c - Vec3::new((lo.x + hi.x) * 0.5, 0.0, (lo.z + hi.z) * 0.5), 0.0);
        for (dir, axis) in [(Vec3::X, Vec3::Z), (-Vec3::X, Vec3::Z), (Vec3::Z, Vec3::X), (-Vec3::Z, Vec3::X)] {
            let half = (hi - lo) * 0.5;
            let (reach, side) = (half.dot(dir.abs()), half.dot(axis));
            for k in [-0.7, -0.3, 0.1, 0.5, 0.8] {
                let base = c + axis * side * k;
                // Where the item starts along this line, and whether it starts low.
                let foot = (0..((reach * 2.0) * 50.0) as i32).map(|i| base - dir * (reach - i as f32 * 0.02)).find(|p| s.ground_heights(p.x, p.z, c.y + 1.0).1.is_some());
                let Some(foot) = foot else { continue };
                let high = |d: f32| { let q = foot + dir * d; s.ground_heights(q.x, q.z, c.y + 1.0).1.map_or(9.0, |v| v - c.y) };
                if high(0.02) > 0.06 || high(0.2) > 0.1 {
                    continue;
                }
                let run = ride(&mut s, foot - dir * 7.0 + Vec3::Y * 0.1, dir.x.atan2(dir.z), 3, 260);
                let along = |p: [f32; 3]| (Vec3::from(p) - foot).dot(dir);
                let at = |d: f32| run.iter().find(|r| along(r.0) > d).map(|r| (r.1 * 10.0).round() / 10.0);
                let far = run.iter().map(|r| along(r.0)).fold(f32::MIN, f32::max);
                let states: std::collections::BTreeSet<u32> = run[40..].iter().map(|r| r.2).collect();
                let lost = at(-0.2).zip(at(0.3)).map_or(9.0, |(a, b)| a - b);
                assert!(lost < 0.8, "{name} dir {dir:?} line {k}: the foot took {lost:.1} m/s");
                eprintln!("  {name} dir {:?} line {k}: speed 1 m before {:?}, 0.2 before {:?}, at 0.3 {:?}, at 0.8 {:?}; went {far:.1} m; states {states:?}", (dir.x, dir.z), at(-1.0), at(-0.2), at(0.3), at(0.8));
            }
        }
        s.physics.remove_dropped(id);
    }
}

/// The worst losses of speed in one tick while rolling at `height` above `floor`.
fn seam_losses(run: &[([f32; 3], f32, u32)], floor: Vec3, height: f32) -> Vec<(f32, Vec3, f32)> {
    let mut worst: Vec<(f32, Vec3, f32)> = run
        .windows(2)
        .skip(45)
        .filter(|w| w[1].2 == 100 && w[1].0[1] - floor.y > height && w[0].0[1] - floor.y > height)
        .map(|w| (w[0].1 - w[1].1, Vec3::from(w[0].0) - floor, w[0].1))
        .collect();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    worst.truncate(4);
    worst
}

/// Rolling over the seams of pads in a row.
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn pads_side_by_side_have_no_seam() {
    let mut s = session("DownTownSkatePark");
    let c = flat(&s, 16.0);
    // Pads span x 0..6 and z -6..0 of their own frame.
    for i in 0..4 {
        for j in 0..2 {
            place(&mut s, "aa_padStreet_sm_Downtown", c + Vec3::new(i as f32 * 6.0 - 12.0, 0.0, j as f32 * 6.0), 0.0);
        }
    }
    let t = std::time::Instant::now();
    s.dropper.as_mut().unwrap().weld(&mut s.physics, &assets());
    eprintln!("  LOSS weld {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
    for (label, from, yaw) in [("across", Vec3::new(-11.0, 0.85, 1.3), 90.0f32), ("at an angle", Vec3::new(-11.0, 0.85, -3.0), 75.0), ("along the seam", Vec3::new(-11.0, 0.85, 0.02), 90.0)] {
        let run = ride(&mut s, c + from, yaw.to_radians(), 4, 420);
        let losses = seam_losses(&run, c, 0.8);
        eprintln!("  LOSS {label}: {losses:.2?}");
        assert!(losses.iter().all(|l| l.0 < 0.3), "{label}: a seam stops the board: {losses:.2?}");
    }
}

/// Over the seams about a stock pad of the Fullpark once it was moved (its cover, welded to its neighbours'), and back.
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn a_moved_stock_pad_has_no_seam() {
    let assets = assets();
    let mut map = skate_data::skate_map::SkateMap::load(&assets.join("../maps/DownTownSkatePark.skate")).unwrap();
    map.extensions.push(crate::park_bake::bake(&assets, "Downtown_Fullpark").unwrap().0);
    let mut s = Session::load_map(&assets, "Normal", Some(map)).unwrap();
    for _ in 0..30 {
        s.step(XboxState::default());
    }
    s.open_editor().unwrap();
    let pads: Vec<(String, [f32; 12])> = {
        let d = s.dropper.as_ref().unwrap();
        d.scene().items.iter().filter_map(|p| Some((d.catalog.item(&p.item)?.name.clone(), p.affine()))).filter(|p| p.0.starts_with("aa_padStreet")).collect()
    };
    s.close_editor();
    let mut done = 0;
    for (name, pose) in &pads {
        let height = if name.contains("_sm_") { 0.75 } else { 1.5 };
        let m = super::to_glam(pose);
        let sides = [(Vec3::new(6.0, 0.0, -3.0), Vec3::X), (Vec3::new(0.0, 0.0, -3.0), -Vec3::X), (Vec3::new(3.0, 0.0, 0.0), Vec3::Z), (Vec3::new(3.0, 0.0, -6.0), -Vec3::Z)];
        for (edge, out) in sides {
            let (edge, dir) = (m.transform_point3(edge), m.transform_vector3(out).normalize());
            let side = dir.cross(Vec3::Y);
            // A pad with another behind the side, both flat.
            let level = |d: f32| { let q = edge + dir * d + side * 0.4; s.physics.ground_below(q.x, q.z, edge.y + 5.0).is_some_and(|v| (v - edge.y - height).abs() < 0.02) };
            if !(1..12).all(|k| level(k as f32 * 0.5) && level(k as f32 * -0.5)) {
                continue;
            }
            let start = edge - dir * 5.3 + side * 0.4 + Vec3::Y * (height + 0.1);
            let yaw = dir.x.atan2(dir.z);
            let stock = ride(&mut s, start, yaw, 3, 300);
            // Moved a millimetre: its own rows go, it stands on its cover, and its neighbours are welded to it.
            s.open_editor().unwrap();
            let d = s.dropper.as_mut().unwrap();
            let scene = &mut d.editor.as_mut().unwrap().scene;
            let (id, at, rotation) = scene.items.iter().find(|p| p.affine() == *pose).map(|p| (p.id, p.position, p.rotation)).unwrap();
            scene.set_pose(id, at + side * 0.001, rotation);
            d.apply(&Event::Placed(id), &mut s.physics, &assets);
            s.close_editor();
            let d = s.dropper.as_mut().unwrap();
            let t = std::time::Instant::now();
            d.weld(&mut s.physics, &assets);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            let covered = d.covered.len();
            let run = ride(&mut s, start, yaw, 3, 300);
            let far = |run: &[([f32; 3], f32, u32)]| run.iter().map(|r| (Vec3::from(r.0) - edge).dot(dir)).fold(f32::MIN, f32::max);
            let losses = |run: &[([f32; 3], f32, u32)]| seam_losses(run, edge, height).iter().map(|l| (l.0, (l.1 - edge).dot(dir), l.2)).collect::<Vec<_>>();
            eprintln!("  LOSS {name}: weld {ms:.1} ms, {covered} covered; past the seam {:.1} / {:.1} m; stock {:.2?}; moved {:.2?}", far(&stock), far(&run), losses(&stock), losses(&run));
            assert!(losses(&run).iter().all(|l| l.0 < 0.3), "{name}: a seam stops the board: {:.2?}", losses(&run));
            // Put back: everything has its own rows again.
            s.open_editor().unwrap();
            let d = s.dropper.as_mut().unwrap();
            d.editor.as_mut().unwrap().scene.set_pose(id, at, rotation);
            d.apply(&Event::Placed(id), &mut s.physics, &assets);
            s.close_editor();
            s.step(XboxState::default());
            assert!(s.dropper.as_ref().unwrap().covered.is_empty());
            let back = ride(&mut s, start, yaw, 3, 300);
            eprintln!("  LOSS   put back {:.1} m; {:.2?}", far(&back), losses(&back));
            done += 1;
            break;
        }
        if done == 3 {
            return;
        }
    }
    assert!(done > 0);
}

/// Dropping in: on foot on the deck behind a coping, the mount button held brings the board to the edge and its release
/// drops in. At copings of the map, of the stock park's pieces and of placed pieces.
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn the_skater_drops_in_at_a_coping() {
    let assets = assets();
    let which = std::env::var("REPORT_ITEM").unwrap_or("placed".into());
    let mut s = if which == "stock" {
        let mut map = skate_data::skate_map::SkateMap::load(&assets.join("../maps/DownTownSkatePark.skate")).unwrap();
        map.extensions.push(crate::park_bake::bake(&assets, "Downtown_Fullpark").unwrap().0);
        Session::load_map(&assets, "Normal", Some(map)).unwrap()
    } else {
        session(if which == "map" { "DownTown" } else { "DownTownSkatePark" })
    };
    let mut rails: Vec<([f32; 4], [f32; 4])> = Vec::new();
    if which == "placed" {
        let at = flat(&s, 9.0);
        // Its deck: a pad of the same height behind the coping.
        place(&mut s, "oi_quarterpipe_md_Downtown", at, 0.0);
        place(&mut s, "aa_padStreet_md_Downtown", at + Vec3::new(0.0, 0.0, 6.0), 0.0);
        place(&mut s, "aa_padStreet_md_Downtown", at + Vec3::new(0.0, 0.0, -3.0), 0.0);
        s.step(XboxState::default());
        rails.extend(s.physics.rail_view().query((at - 8.0).into(), (at + 8.0).into()).unwrap().iter().map(|h| (h.primitive.start, h.primitive.end)));
        eprintln!("  DROP {} rails about the placed quarter pipe at {at:.1}", rails.len());
    } else {
        rails.extend(s.physics.rail_view().rails.primitives().iter().filter(|p| (p.owner & crate::grind_world::props::PIECE_OWNER_TAG != 0) == (which == "stock")).map(|p| (p.start, p.end)));
    }
    let near = Vec3::from(s.board().0);
    let mid = |r: &([f32; 4], [f32; 4])| (Vec3::from_slice(&r.0) + Vec3::from_slice(&r.1)) * 0.5;
    rails.sort_by(|a, b| mid(a).distance(near).total_cmp(&mid(b).distance(near)));
    let mut done: Vec<Vec3> = Vec::new();
    for rail in &rails {
        let (a, b) = (Vec3::from_slice(&rail.0), Vec3::from_slice(&rail.1));
        let m = (a + b) * 0.5;
        if (a.y - b.y).abs() > 0.02 || a.distance(b) < 0.8 || done.iter().any(|d| d.distance(m) < 3.0) {
            continue;
        }
        let across = (b - a).normalize().cross(Vec3::Y);
        for out in [across, -across] {
            let h = |d: f32| { let q = m + out * d; s.physics.ground_below(q.x, q.z, m.y + 1.0).map_or(-9.0, |v| v - m.y) };
            // A deck level with the coping behind it; before it a quarter pipe: steep, then flatter.
            let deck = [-0.4, -0.8, -1.2, -1.6].iter().all(|&d| h(d).abs() < 0.2);
            let ramp = h(0.25) < -0.2 && h(0.25) > -1.2 && h(1.5) < -0.7 && h(1.5) > -4.0 && h(1.0) < h(0.5) - 0.05 && h(1.5) < h(1.0) - 0.02;
            if !deck || !ramp {
                continue;
            }
            done.push(m);
            let mut held = false;
            for back in [0.5, 1.0] {
                for _ in 0..90 {
                    s.step(XboxState::default());
                }
                let at = m - out * back + Vec3::Y * 0.1;
                s.teleport_ex(matrix(at, out.x.atan2(out.z)), false).unwrap();
                for t in 0..90 {
                    s.step(XboxState::default());
                }
                let distance = s.edge_distance();
                let stood = (Vec3::from(s.deck_position()) - m).dot(out);
                let mut states: Vec<(u32, u32)> = Vec::new();
                let mut low = f32::MAX;
                for t in 0..240 {
                    s.step(XboxState { buttons: if t < 70 { 0x8000 } else { 0 }, ..XboxState::default() });
                    assert!(s.error().is_none(), "{:?}", s.error());
                    if states.last().map(|l| l.1) != Some(s.state_id()) {
                        states.push((t, s.state_id()));
                    }
                    low = low.min(s.deck_position()[1] - m.y);
                }
                eprintln!("  DROP {which} coping {m:.1}: {back} m back (stood {stood:.2}): edge {distance:.2}, states {states:?}, board down to {low:.2}, ends {:.1} m out", (Vec3::from(s.deck_position()) - m).dot(out));
                // At the edge while the button is held; the release drops in.
                held |= distance <= 1.5 && states.get(1).is_some_and(|x| x.0 >= 70);
            }
            assert!(held, "no drop-in at the coping {m:.1}");
            break;
        }
        if done.len() == 4 {
            return;
        }
    }
    assert!(!done.is_empty());
    eprintln!("  DROP {which}: {} copings of {} rails", done.len(), rails.len());
}

/// Straight up a quarter pipe, right stick untouched: the stock park's own piece and the same one placed. A pop shows as
/// a jump of the board's energy at the lip, or another animation.
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn a_placed_quarter_pipe_rides_as_the_stock_one() {
    let assets = assets();
    let map_name = std::env::var("REPORT_ITEM").unwrap_or("Industrial_Fullpark".into());
    let lot = format!("{}SkatePark", map_name.split('_').next().unwrap().replace("Downtown", "DownTown"));
    let mut map = skate_data::skate_map::SkateMap::load(&assets.join(format!("../maps/{lot}.skate"))).unwrap();
    map.extensions.push(crate::park_bake::bake(&assets, &map_name).unwrap().0);
    let mut s = Session::load_map(&assets, "Normal", Some(map)).unwrap();
    for _ in 0..30 {
        s.step(XboxState::default());
    }
    s.open_editor().unwrap();
    let pieces: Vec<(u32, String, [f32; 12])> = {
        let d = s.dropper.as_ref().unwrap();
        d.scene().items.iter().filter_map(|p| Some((p.id, d.catalog.item(&p.item)?.name.clone(), p.affine()))).filter(|p| p.1.contains("quarterpipe") && !p.1.contains("corner")).collect()
    };
    s.close_editor();
    let mut done = 0;
    for (id, name, pose) in &pieces {
        let m = super::to_glam(pose);
        let b = s.dropper_catalog().unwrap().items.iter().find(|i| i.name == *name).unwrap().cost.bounds;
        let (lo, hi) = (Vec3::from(b[0]), Vec3::from(b[1]));
        let mid = Vec3::new((lo.x + hi.x) * 0.5, 0.0, (lo.z + hi.z) * 0.5);
        let ground = |s: &Session, q: Vec3| s.physics.ground_below(q.x, q.z, q.y + 6.0).unwrap_or(f32::NAN);
        let found = [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z].into_iter().find_map(|d| {
            let dir = m.transform_vector3(d).normalize();
            let reach = ((hi - lo) * 0.5).dot(d.abs());
            let foot = m.transform_point3(mid - d * reach);
            let ok = (1..9).all(|k| (ground(&s, foot - dir * k as f32) - foot.y).abs() < 0.02) && ground(&s, foot + dir * (reach * 2.0 - 0.1)) - foot.y > hi.y * 0.7;
            ok.then_some((foot, dir, reach * 2.0))
        });
        let Some((foot, dir, depth)) = found else { continue };
        let mut stock = Vec::new();
        for placed in [false, true] {
            if placed {
                s.open_editor().unwrap();
                let d = s.dropper.as_mut().unwrap();
                let scene = &mut d.editor.as_mut().unwrap().scene;
                let (at, rotation) = scene.get(*id).map(|p| (p.position, p.rotation)).unwrap();
                scene.set_pose(*id, at + Vec3::Y * 0.001, rotation);
                d.apply(&Event::Placed(*id), &mut s.physics, &assets);
                s.close_editor();
                s.step(XboxState::default());
            }
            for speed in [7.0, 8.0, 9.0, 10.0f32] {
                for _ in 0..90 {
                    s.step(XboxState::default());
                }
                s.teleport_at_speed(matrix(foot - dir * 3.0 + Vec3::Y * 0.1, dir.x.atan2(dir.z)), (dir * speed).into()).unwrap();
                let (mut last, mut line, mut gain, mut high, mut before) = (String::new(), String::new(), (0.0f32, 0.0, 0.0), f32::MIN, None::<f32>);
                for t in 0..200 {
                    s.step(XboxState::default());
                    assert!(s.error().is_none(), "{:?}", s.error());
                    let p = Vec3::from(s.deck_position());
                    let (along, y, v) = ((p - foot).dot(dir), p.y - foot.y, s.board().1);
                    let energy = v * v * 0.5 + 9.81 * y;
                    if y > 0.6 * hi.y {
                        if let Some(b) = before {
                            if energy - b > gain.0 { gain = (energy - b, along, y); }
                        }
                    }
                    before = Some(energy);
                    high = high.max(y);
                    let now = format!("{}/{}", s.state_id(), s.animation_name().unwrap_or_default());
                    if along > -0.3 && now != last && line.len() < 420 {
                        line += &format!(" t{t} {now}@{along:.1},{y:.2} v{v:.1};");
                        last = now;
                    }
                }
                eprintln!("  POP {name} {id} placed {placed} speed {speed} (depth {depth:.1} top {:.1}): high {high:.2}, most gained {:.2} J/kg at {:.1},{:.2};{line}", hi.y, gain.0, gain.1, gain.2);
                if placed {
                    let own: f32 = stock.remove(0);
                    assert!((own - high).abs() < 0.45, "{name} at {speed} m/s: {high:.2} m high, the stock one {own:.2}");
                } else {
                    stock.push(high);
                }
            }
        }
        done += 1;
        if done == 2 {
            return;
        }
    }
    eprintln!("  POP {map_name}: {done} of {} quarter pipes", pieces.len());
}

/// Every kind of placed rail, ground at 5 m/s from its end: does the skater keep moving? `REPORT_ITEM`: `<map>` or
/// `<map>:<part of the item's name>`.
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn placed_curved_rails_grind_to_their_end() {
    let what = std::env::var("REPORT_ITEM").unwrap_or("DownTownSkatePark".into());
    let (map, part) = what.split_once(':').unwrap_or((&what, ""));
    let (map, live) = map.strip_suffix('+').map_or((map, false), |m| (m, true));
    if live {
        crate::collision_window::configure(80.0, 30.0);
    }
    let mut s = session(map);
    if live {
        assert!(s.start_living_world(crate::living_world::LivingWorldSettings::default()));
        for _ in 0..120 {
            s.step(XboxState::default());
        }
    }
    let props = part == "props";
    let part = if props { "" } else { part };
    let c = flat(&s, if part.contains("Mega") { 16.0 } else if map.contains("Park") { 9.0 } else { 6.0 });
    s.open_editor().unwrap();
    let mut items: Vec<(String, Vec3, Vec3)> = s.dropper_catalog().unwrap().items.iter().filter(|i| (i.part == super::super::catalog::Part::Terrain) != props && i.template.is_some() && !i.name.ends_with("_Industrial") && !i.name.to_lowercase().ends_with("_university"))
        .filter(|i| if part.is_empty() { i.name.to_lowercase().contains("rail") || props && (i.name.contains("Pipe") && !i.name.contains("Quarter") || i.name.contains("Ledge")) || i.name.contains("Curve") } else { i.name.contains(part) })
        .map(|i| (i.name.clone(), Vec3::from(i.cost.bounds[0]), Vec3::from(i.cost.bounds[1]))).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    s.close_editor();
    for (name, lo, hi) in &items {
        let origin = c - Vec3::new((lo.x + hi.x) * 0.5, lo.y.max(-0.0), (lo.z + hi.z) * 0.5);
        let id = place(&mut s, name, origin, 0.0);
        let half = (*hi - *lo).max_element() * 0.5 + 0.5;
        let hits: Vec<_> = s.physics.rail_view().query((c - Vec3::new(half, 1.0, half)).into(), (c + Vec3::new(half, 6.0, half)).into()).unwrap().into_iter().filter(|h| h.primitive.owner >= crate::grind_world::props::PIECE_OWNER_TAG).collect();
        let Some(first) = hits.first() else {
            eprintln!("  RAIL {name}: no rails");
            s.physics.remove_dropped(id);
            continue;
        };
        // The rail's own chords, in order; from its first end.
        let chain: Vec<_> = hits.iter().filter(|h| h.primitive.owner == first.primitive.owner).collect();
        let (a, b) = (Vec3::from_slice(&chain[0].primitive.start), Vec3::from_slice(&chain[0].primitive.end));
        let length: f32 = chain.iter().map(|h| Vec3::from_slice(&h.primitive.start).distance(Vec3::from_slice(&h.primitive.end))).sum();
        let dir = (b - a).normalize();
        for _ in 0..90 {
            s.step(XboxState::default());
        }
        s.teleport_at_speed(matrix(a + dir * 0.3 + Vec3::Y * 0.35, dir.x.atan2(dir.z)), (dir * 5.0).into()).unwrap();
        let (mut line, mut last, mut ground, mut slow) = (String::new(), 0, 0, None);
        let mut path = 0.0;
        let mut before = Vec3::from(s.deck_position());
        for t in 0..150 {
            s.step(XboxState::default());
            assert!(s.error().is_none(), "{name}: {:?}", s.error());
            let p = Vec3::from(s.deck_position());
            let v = s.board().1;
            if (400..=405).contains(&s.state_id()) {
                ground += 1;
                path += p.distance(before);
                if v < 0.5 && slow.is_none() { slow = Some(t); }
            }
            before = p;
            if s.state_id() != last && line.len() < 200 {
                line += &format!(" t{t}:{}/v{v:.1}", s.state_id());
                last = s.state_id();
            }
        }
        let owners: std::collections::BTreeMap<u64, usize> = hits.iter().fold(Default::default(), |mut m, h| { *m.entry(h.primitive.owner & 0xFFFF).or_default() += 1; m });
        eprintln!("  RAIL {name}: at {c:.1} starts {a:.1} owners {owners:?} {} rails {} chords first {length:.1} m; ground {ground} ticks {path:.1} m{};{line}", hits.len(), chain.len(), slow.map_or(String::new(), |t| format!(", STUCK at t{t}")));
        if ["qa_", "qb_", "qc_", "cb_Ledge", "cc_Ledge"].iter().any(|n| name.starts_with(n)) {
            assert!(path > 0.7 * length, "{name}: {path:.1} of {length:.1} m");
        }
        s.open_editor().unwrap();
        let d = s.dropper.as_mut().unwrap();
        d.editor.as_mut().unwrap().scene.remove(id);
        d.apply(&Event::Removed(id), &mut s.physics, &assets());
        s.close_editor();
    }
}

/// Cross (Xbox A) pressed in a grind leaves it (retail Fill `8259A244`: a fresh press of X, A or B is ExitGrind).
#[test]
#[ignore = "needs the private install data and a baked catalogue"]
fn a_face_button_leaves_the_grind() {
    let mut s = session("DownTownSkatePark");
    let c = flat(&s, 9.0);
    let name = "za_BigMegaRailA";
    s.open_editor().unwrap();
    let [lo, hi] = s.dropper_catalog().unwrap().items.iter().find(|i| i.name == name).unwrap().cost.bounds.map(Vec3::from);
    s.close_editor();
    place(&mut s, name, c - Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5), 0.0);
    let rails: Vec<_> = s.physics.rail_view().query((c - 16.0).into(), (c + 16.0).into()).unwrap();
    let (a, b) = (Vec3::from_slice(&rails[0].primitive.start), Vec3::from_slice(&rails[0].primitive.end));
    let dir = (b - a).normalize();
    // Without a press the grind runs on; with one it ends within a third of a second.
    for (button, name) in [(0u16, "none"), (0x1000, "A"), (0x2000, "B"), (0x4000, "X")] {
        for _ in 0..90 {
            s.step(XboxState::default());
        }
        s.teleport_at_speed(matrix(a + dir * 0.3 + Vec3::Y * 0.35, dir.x.atan2(dir.z)), (dir * 5.0).into()).unwrap();
        let mut left = None;
        for t in 0..110 {
            s.step(XboxState { buttons: if (50..56).contains(&t) { button } else { 0 }, ..XboxState::default() });
            assert!(s.error().is_none(), "{:?}", s.error());
            if t == 49 {
                assert!((400..=405).contains(&s.state_id()), "grinding before the press: {}", s.state_id());
            }
            if t >= 50 && left.is_none() && !(400..=405).contains(&s.state_id()) {
                left = Some(t - 50);
            }
        }
        eprintln!("  EXIT {name}: left after {left:?} ticks, then state {}", s.state_id());
        if button == 0 { assert_eq!(left, None) } else { assert!(left.is_some_and(|t| t < 30), "{name}: {left:?}") }
    }
}
