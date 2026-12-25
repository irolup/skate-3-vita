//! The boot flow's movies in the game (Phase 5 C11f F3): `intro_movie` and `coach_frank_intro`, played by their
//! `fe_movie` row as retail does (82704C30): `vita-bake movies` puts each row's `.skm2` and `movies.json` (file, volume,
//! skip rules) in `ux0:data/SKATEVITA/movies/`; `vita_movie::Player` plays one over the held, black game, full screen
//! (`vita_render::video::VideoScreen`), with retail's skip rules (FE 24 input 8260B240, upstream `skip_step`) and the
//! fmv_popup chyron as the prompt.
use crate::fe_menus::FeMenus;
use std::time::Instant;
use vita_platform::controls::xbox;

/// The movies on the card.
pub const DIR: &str = "ux0:data/SKATEVITA/movies";

/// A row's skip rules (FE 24 input 8260B240 + can_skip 825E0680; b898 §2 / b955 §1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkipRules {
    pub skippable: bool,
    pub skip_after_ms: f32,
    pub back_exits: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipStep {
    None,
    ShowPrompt,
    HidePrompt,
    Leave,
}

/// One input step (upstream `movie_player::skip_step`): A or Start first shows the prompt, A while it shows skips; B
/// hides it, and leaves only on rows with back_exits. Nothing happens before the row's skip delay or on a row that is
/// not skippable, except B on a back_exits row.
pub fn skip_step(rules: SkipRules, elapsed_ms: f32, prompt: bool, a: bool, start: bool, b: bool) -> SkipStep {
    if b {
        return if rules.back_exits { SkipStep::Leave } else if prompt { SkipStep::HidePrompt } else { SkipStep::None };
    }
    if !(rules.skippable && elapsed_ms > rules.skip_after_ms) {
        return SkipStep::None;
    }
    match (a, start, prompt) {
        (true, _, true) => SkipStep::Leave,
        (true, _, false) | (_, true, false) => SkipStep::ShowPrompt,
        _ => SkipStep::None,
    }
}

/// One row of `movies.json`.
#[derive(Clone, Debug)]
struct Row {
    key: String,
    file: String,
    volume: f32,
    rules: SkipRules,
}

fn rows() -> Result<Vec<Row>, String> {
    let path = format!("{DIR}/movies.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let doc: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    Ok(doc["rows"].as_array().into_iter().flatten().filter_map(|r| {
        Some(Row {
            key: r["key"].as_str()?.to_owned(),
            file: r["file"].as_str()?.to_owned(),
            volume: r["volume"].as_f64().unwrap_or(1.0) as f32,
            rules: SkipRules {
                skippable: r["skippable"].as_bool().unwrap_or(true),
                skip_after_ms: r["skip_after_ms"].as_f64().unwrap_or(5000.0) as f32,
                back_exits: r["back_exits"].as_bool().unwrap_or(false),
            },
        })
    }).collect())
}

struct Playing {
    player: vita_movie::Player,
    rules: SkipRules,
    started: Instant,
    prompt: bool,
    /// A picture is on the texture (drawn from then on).
    shown: bool,
}

#[derive(Default)]
pub struct BootMovie {
    rows: Option<Vec<Row>>,
    screen: Option<vita_render::video::VideoScreen>,
    playing: Option<Playing>,
    /// The ended movie's player, dropped a frame later (the GPU may still read its last picture).
    ending: Option<vita_movie::Player>,
    /// The pad's buttons last frame (presses are new buttons).
    buttons: u16,
}

impl BootMovie {
    /// Starts the row `key`; false when it cannot play (no file, no row, a decoder error): the flow goes on without it.
    pub fn start(&mut self, key: &str) -> bool {
        if self.rows.is_none() {
            self.rows = Some(rows().unwrap_or_else(|e| {
                println!("BOOT_MOVIE {e}");
                Vec::new()
            }));
        }
        let Some(row) = self.rows.as_ref().and_then(|r| r.iter().find(|r| r.key == key)).cloned() else {
            println!("BOOT_MOVIE no row {key} in {DIR}/movies.json");
            return false;
        };
        let screen = self.screen.get_or_insert_with(vita_render::video::VideoScreen::new);
        let texture = screen.gxm_texture();
        let path = format!("{DIR}/{}", row.file);
        match vita_movie::Player::open_with_volume(&path, texture, row.volume) {
            Ok(player) => {
                let h = player.header();
                println!("BOOT_MOVIE {key}: {}x{}, {} frames, volume {}", h.width, h.height, h.frames, row.volume);
                self.playing = Some(Playing { player, rules: row.rules, started: Instant::now(), prompt: false, shown: false });
                true
            }
            Err(e) => {
                println!("BOOT_MOVIE {key}: {e}");
                false
            }
        }
    }

    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Once a frame with the pad's buttons (xbox mask): decodes what is due, runs the skip rules and the prompt. True
    /// once, when the movie ended or was skipped.
    pub fn frame(&mut self, buttons: u16, fe: &mut FeMenus) -> bool {
        self.ending = None;
        let pressed = buttons & !self.buttons;
        self.buttons = buttons;
        let Some(p) = self.playing.as_mut() else { return false };
        if p.player.update() {
            p.shown = true;
        }
        let elapsed = p.started.elapsed().as_secs_f32() * 1000.0;
        let step = skip_step(p.rules, elapsed, p.prompt, pressed & xbox::A != 0, pressed & xbox::START != 0, pressed & xbox::B != 0);
        if matches!(step, SkipStep::ShowPrompt | SkipStep::HidePrompt) {
            p.prompt = step == SkipStep::ShowPrompt;
            fe.set_movie_skip(p.prompt);
        }
        if step == SkipStep::Leave || p.player.finished() {
            println!("BOOT_MOVIE {} after {:.1} s", if step == SkipStep::Leave { "skipped" } else { "ended" }, elapsed / 1000.0);
            fe.set_movie_skip(false);
            self.ending = self.playing.take().map(|p| p.player);
            return true;
        }
        false
    }

    /// The picture, full screen (under the menus' layer, so the prompt shows over it).
    pub fn draw(&mut self) {
        if let (Some(p), Some(screen)) = (self.playing.as_ref(), self.screen.as_mut()) {
            if p.shown {
                screen.draw();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retail_skip_rules() {
        let skippable = SkipRules { skippable: true, skip_after_ms: 10000.0, back_exits: false };
        assert_eq!(skip_step(skippable, 9000.0, false, true, false, false), SkipStep::None, "not before the delay");
        assert_eq!(skip_step(skippable, 11000.0, false, true, false, false), SkipStep::ShowPrompt);
        assert_eq!(skip_step(skippable, 11000.0, true, true, false, false), SkipStep::Leave);
        assert_eq!(skip_step(skippable, 11000.0, false, false, true, false), SkipStep::ShowPrompt);
        assert_eq!(skip_step(skippable, 11000.0, true, false, true, false), SkipStep::None);
        assert_eq!(skip_step(skippable, 11000.0, true, false, false, true), SkipStep::HidePrompt);
        let fixed = SkipRules { skippable: false, skip_after_ms: 0.0, back_exits: false };
        assert_eq!(skip_step(fixed, 60000.0, false, true, true, false), SkipStep::None);
    }
}
