//! Lists each map's water materials (families 14, 30 to 33): shader, triangles, area, bounds, colour.
use skate_data::skate_map::SkateMap;
use std::collections::BTreeMap;

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let map = match SkateMap::parse(&bytes).or_else(|_| SkateMap::parse_render_only(&bytes)) {
            Ok(m) => m,
            Err(e) => { println!("{path}: {e}"); continue; }
        };
        let mut rows: BTreeMap<(String, u32, usize), (usize, f32, [f32; 3], [f32; 3], f32)> = BTreeMap::new();
        for tri in map.geometry.indices.chunks_exact(3) {
            let v = [tri[0], tri[1], tri[2]].map(|i| &map.geometry.vertices[i as usize]);
            let m = v[0].material as usize - 1;
            let Some(d) = map.materials[m].retail_definition.as_deref() else { continue };
            let n = u32::from_le_bytes(d[16..20].try_into().unwrap()) as usize;
            let shader = String::from_utf8_lossy(&d[20..20 + n]).into_owned();
            let f = u32::from_le_bytes(d[20 + n..24 + n].try_into().unwrap());
            if !(f == 14 || (30..=33).contains(&f) || shader.contains("water") || shader.contains("ocean")) { continue }
            let r = rows.entry((shader, f, m)).or_insert((0, 0.0, [f32::MAX; 3], [f32::MIN; 3], 0.0));
            let p = v.map(|x| x.position);
            let (u, w) = ([0, 1, 2].map(|i| p[1][i] - p[0][i]), [0, 1, 2].map(|i| p[2][i] - p[0][i]));
            let a = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let len = a.iter().map(|x| x * x).sum::<f32>().sqrt();
            r.0 += 1;
            r.1 += len * 0.5;
            r.4 += a[1] / len.max(1e-9);
            for x in p { for i in 0..3 { r.2[i] = r.2[i].min(x[i]); r.3[i] = r.3[i].max(x[i]); } }
        }
        println!("== {path}");
        for ((s, f, m), (n, a, lo, hi, up)) in rows {
            let mat = &map.materials[m];
            let t: Vec<String> = mat.textures.iter().filter(|t| **t > 0).map(|&t| { let t = &map.textures[t as usize - 1];
                let c = t.rgba.chunks(4).fold([0u64; 4], |mut a, p| { for i in 0..4 { a[i] += u64::from(p[i]); } a }); let k = (t.rgba.len() / 4) as u64;
                format!("{} {}x{} avg {:?}", t.name, t.width, t.height, c.map(|x| x / k.max(1))) }).collect();
            println!("{s} f{f} m{m}: {n} tris {a:.0} m2 up {:.2} y {:.1}..{:.1} x {:.0}..{:.0} z {:.0}..{:.0} colour {:?} alpha {} {t:?}", up / n as f32, lo[1], hi[1], lo[0], hi[0], lo[2], hi[2], mat.color, mat.alpha_mode);
        }
    }
}
