//! Runtime stock data, validation and bank storage. Stateless codec math is in core.
#![forbid(unsafe_code)]
mod manifest;
pub use manifest::{AssetError, GameAssets};
pub mod menu_images;
pub mod trick_guide;
pub mod challenge_map;
pub mod ice_camera;
pub mod scene_clip;
pub mod scene_clip_compact;
// Phase 5 pin 91e1d53e: the NIS scene table, movie rows and subtitles.
pub mod scene_table;
pub mod subtitles;
pub mod movie_pack;
pub mod movie_rows;
pub mod abin;
pub mod animation_banks;
pub mod animation_frames;
pub mod animation_metadata;
pub mod collections;
pub mod scoring;
// R2: the retail front-end menu tables (data side).
pub mod menu_tables;
mod scoring_fields;
pub mod attrib_hash;
pub mod input_config;
pub mod input_recording;
pub mod gesture_patterns;
pub mod physics_skeleton;
mod sha256;
pub mod state_graph;
pub mod skate_map;
pub mod retail_collision;
// skate_vita additions: loader file access and the baked binary JSON forms.
pub mod binary;
pub mod io_gate;
pub mod vfs;
// skate_vita: the movable props' package for the simulation (no texture pixels).
pub mod prop_package;
// Upstream PR #52 (the living world): AI skater lines, the living-world tables, the ped
// animation bank and navigation, the road network.
pub mod aipath;
pub mod living_world;
pub mod ped_anim;
pub mod ped_nav;
pub mod roads;
pub mod trigger_volumes;
pub mod tips_loader;
// Phase 5 C2: the career and challenge logic of upstream PR #68 (06f27a5c), copied as is.
pub mod career_save;
pub mod teammate_presets;
pub mod career_summary;
pub mod objective_program;
pub mod progression;
pub mod career_pack;
pub mod career_rows;
