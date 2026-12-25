//! The welcome screen's camera previews (Phase 5 C11f F3): retail plays `cameraLow` and `cameraHigh` (6.3 s clips of the
//! two views) into the Low / High pages' boxes. `vita-bake movie --beside` puts the two side by side in one 512 x 144
//! movie (one decoder for both); the player decodes it into a texture registered in the renderer (`KEY`) and the menu
//! stage draws its halves in the boxes. The clip loops while the screen is on a camera page.
use crate::fe_menus::FeMenus;
use vita_render::apt::Apt;

/// The video texture's key in the renderer (not a named menu image: the stage keeps those only when the set has them).
pub const KEY: &str = "video/camera_preview";
/// The baked movie on the card (`vita-bake movie cameraLow.vp6 camera_preview.skm2 512x144 1 1500k EN --beside cameraHigh.vp6`).
pub const FILE: &str = "ux0:data/SKATEVITA/movies/camera_preview.skm2";

#[derive(Default)]
pub struct CameraPreview {
    player: Option<vita_movie::Player>,
    /// A picture of this player is on the texture (the stage may draw it).
    shown: bool,
    /// The player goes one frame after the stage stopped drawing its texture (the GPU may still read the last frame).
    dropping: bool,
    /// The movie is missing or failed: not tried again.
    failed: bool,
}

impl CameraPreview {
    /// No preview holds the hardware decoder (one decoder library at a time: a movie started while it is held fails
    /// with 0x80620808, device 28 Nov).
    pub fn idle(&self) -> bool {
        self.player.is_none() && !self.dropping
    }

    /// Once a frame, over the game: plays while the welcome screen is on a camera page, loops, and goes with the page.
    pub fn frame(&mut self, apt: &mut Apt, fe: &mut FeMenus) {
        let wanted = fe.camera_preview_wanted() && !self.failed;
        if self.dropping {
            self.dropping = false;
            self.player = None;
            apt.remove_texture_key(KEY);
        }
        if !wanted {
            if self.player.is_some() {
                fe.set_camera_preview(None);
                self.shown = false;
                self.dropping = true;
            }
            return;
        }
        if self.player.is_none() {
            let texture = apt.add_video_texture(KEY);
            match vita_movie::Player::open(FILE, texture) {
                Ok(player) => self.player = Some(player),
                Err(e) => {
                    println!("CAMERA_PREVIEW {FILE}: {e}");
                    self.failed = true;
                    apt.remove_texture_key(KEY);
                    return;
                }
            }
            self.shown = false;
        }
        let Some(player) = self.player.as_mut() else { return };
        if player.update() && !self.shown {
            self.shown = true;
            fe.set_camera_preview(Some(KEY.into()));
        }
        if player.finished() {
            // Loops: a new player (the texture is not drawn until its first picture is on it).
            fe.set_camera_preview(None);
            self.shown = false;
            self.dropping = true;
        }
    }
}
