//! The camera takes of named NIS scenes: length, spaces, colour lanes, depth of field, freeze points.
//! `cargo run -p skate-data --example scene_takes -- <private/hud/scene dir> scene...`
use skate_data::ice_camera as ice;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(&args[0]);
    let table = skate_data::scene_table::parse(&std::fs::read(dir.join("scene_000.bin")).unwrap()).unwrap();
    let b = std::fs::read(dir.join("ice_000.bin")).unwrap();
    for name in &args[1..] {
        let Some(s) = table.iter().find(|s| s.name.eq_ignore_ascii_case(name)) else { println!("{name}: NOT IN THE TABLE"); continue };
        let tracks = ice::scene_tracks(&b, s.hash).unwrap_or_default();
        let colours = ice::take_colours(&b, s.hash).unwrap_or_default();
        let focus = ice::take_focus(&b, s.hash).unwrap_or_default();
        let freezes = ice::freeze_points(&b, s.hash).unwrap_or_default();
        let audio: Vec<u32> = ice::raw_element(&b, s.hash, "AUDIO_POST_ID").unwrap_or_default().iter().flat_map(|t| t.2.iter().copied()).filter(|v| *v != 0).collect();
        println!("{name}: audio lines {audio:?}, {} takes, edit {:?}", tracks.len(), ice::scene_edit(&b, s.hash).ok().flatten().map(|e| e.0.len()));
        for (i, t) in tracks.iter().enumerate() {
            let k = t.sample(0.0);
            println!("  {i}: {:.2} s spaces {:?} colour {:?} focus {:?} -> {:?} freezes {}", t.length, k.map(|k| (k.eye_space, k.look_space)), colours.get(i),
                focus.get(i).copied().flatten(), focus.get(i).copied().flatten().map(|f| f.camera(0.0)), freezes.get(i).map_or(0, |f| f.len()));
        }
    }
}
