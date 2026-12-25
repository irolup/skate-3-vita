//! Engine-independent recovered calculations. No rendering, file I/O, or ECS.
//! The game schedules these systems; full gameplay parity remains under review.
//! Arithmetic uses independent Rust implementations. Original-hardware numerical
//! agreement is unverified. See docs/correction for current source coverage,
//! confirmed integration gaps and the evidence still required.
#![forbid(unsafe_code)]
pub mod trick_guide;
pub mod challenge_map;
pub mod camera_track;
pub mod air;
pub mod animation;
pub mod camera;
pub mod colour_matrix;
pub mod graph;
pub mod input;
pub mod madd;
pub mod profile;
pub mod math;
pub mod physics;
pub mod player;
pub mod point_graph;
pub mod replay_buffer;
pub mod riding;
pub mod scoring;
pub mod trigonometry;
pub mod living_world;
pub mod triggers;
pub mod crossbar;
pub mod fe_blur;
pub mod fe_fade;
pub mod fe_input;
pub mod fe_popup;
pub mod fe_stack;
pub mod menu_values;
pub mod menus;
pub mod video_calibration;
pub mod cheats;
pub mod extras;
pub mod offline_profile;
pub mod text_entry;
// Phase 5 pin 91e1d53e: the pause manager's rules.
pub mod pause_man;
pub mod text_viewer;
pub mod spawn_skater;
pub mod free_skate_options;
pub mod indicator_trail;
pub mod minimap;
pub mod tips_loader;
pub mod career_stats;
pub mod hall_of_meat;
pub mod unlocks;
pub mod team_brand;
pub mod skater_record;
pub mod cas_rules;
pub mod stamp;
pub mod eastl_sort;
pub mod cac;
pub mod team;
// Phase 5 C2: the career and challenge logic of upstream PR #68 (06f27a5c), copied as is.
pub mod career;
pub mod presentation;
pub mod presentation_fade;
pub mod challenges;
pub mod music_player;
