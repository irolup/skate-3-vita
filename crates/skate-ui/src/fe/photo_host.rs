//! The photo challenges' screens (Phase 5 CP2; upstream `photo_picker.rs`): the shot picker FE 2 PhotoSelect
//! (`challenge/photoselect`) and MagazinePromo FE 69 (`mags_promo/mags_promo`). The picker's logic is skate-core
//! `photo_select`; this answers the movies' natives (HUDComponents table 8265B870, Mission.GetChallengePhotoLayout,
//! Game.GetPhotoMemcardAsset).
use crate::fe::apt_vm::Value;

/// The asset name the movies load the photo by (Game.GetPhotoMemcardAsset; ours: one name, the game draws the picture
/// under the texture key `asset/<name>`).
pub const MAGAZINE_PHOTO_ASSET: &str = "magazinepromo_photo";

/// Callback of MagazinePromo's retry confirmation (popup 0xD9: ID_COMMON_WARNING_TITLE / ID_REMATCH_CONFIRM_MESSAGE).
pub const MAGAZINE_RETRY_POPUP: &str = "photo.magazine_retry";

/// The retail edit tables (skatercollections `5CFA2765DFA23B43`, the export's `photo_edits`).
pub fn retail_edit_tables() -> skate_core::challenges::photo_select::EditTables {
    skate_core::challenges::photo_select::EditTables {
        brightness: vec![-0.2, -0.15, -0.1, -0.05, 0.0, 0.05, 0.1, 0.15, 0.2],
        contrast: vec![-0.5, -0.375, -0.25, -0.125, 0.0, 0.25, 0.5, 0.75, 1.0],
        saturation: vec![-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0],
        depth_of_field: vec![0.0, 0.05, 0.1, 0.15, 0.2],
    }
}

/// The magazine state for a layout kind (8264ECE8 adds 1 to 3 / 5 when the display flag is set: widescreen, inferred).
pub fn magazine_state(kind: Option<u8>) -> i32 {
    match kind {
        Some(k @ (3 | 5)) => i32::from(k) + 1,
        Some(k) => i32::from(k),
        None => 0,
    }
}

/// Mission.GetChallengePhotoLayout (826186D8): base 0 (the display flag, taken as widescreen), plus 1 for a single-page
/// magazine layout, 2 for a two-page one; no magazine layout: the base.
pub fn layout_label(kind: Option<u8>) -> i32 {
    match kind {
        Some(0..=2) => 1,
        Some(3 | 4) => 2,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default)]
pub struct PhotoHost {
    /// The picker is up, with this many shots and this layout label.
    pub picker: bool,
    pub shots: u32,
    pub layout: i32,
    /// MagazinePromo is up.
    pub magazine: bool,
}

impl PhotoHost {
    pub fn call(&self, object: &str, method: &str) -> Option<Value> {
        if !self.picker && !self.magazine {
            return None;
        }
        Some(match (object, method) {
            // mags_promo SetState asks the screen's own object (MagazinePromo.GetPhotoMemcardAsset, read 22 Dec).
            ("Game" | "MagazinePromo", "GetPhotoMemcardAsset") => Value::Text(MAGAZINE_PHOTO_ASSET.into()),
            ("Game", "GetOnlineTimeRemainingString") => Value::Text(String::new()),
            ("Game", "IsOnlineMode") => Value::Bool(false),
            (_, "PhotoSelect_GetNumPhotos") if self.picker => Value::Number(f64::from(self.shots)),
            (_, "PhotoSelect_IsSelectionAvail") if self.picker => Value::Bool(self.shots > 1),
            ("Mission", "GetChallengePhotoLayout") => Value::Number(f64::from(self.layout)),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_and_magazine_state_follow_the_kind() {
        assert_eq!((layout_label(None), layout_label(Some(1)), layout_label(Some(3)), layout_label(Some(5))), (0, 1, 2, 0));
        assert_eq!((magazine_state(Some(0)), magazine_state(Some(3)), magazine_state(Some(5))), (0, 4, 6));
        let host = PhotoHost { picker: true, shots: 8, layout: 2, magazine: false };
        assert!(matches!(host.call("HUDComponents", "PhotoSelect_GetNumPhotos"), Some(Value::Number(n)) if n == 8.0));
        assert!(PhotoHost::default().call("Game", "IsOnlineMode").is_none(), "closed: not answered");
    }
}
