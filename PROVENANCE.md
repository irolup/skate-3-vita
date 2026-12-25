# Provenance

These are the reference repositories this project copies from or follows. Pinned commits are the ones this project is built against; `scripts/setup-references.sh` checks them out.

| Reference | URL | Commit |
|---|---|---|
| skate-3-rust-engine | https://github.com/SK8-ENGINE/skate-3-rust-engine | `3a099ce93cb6dd3191660ef1f02b87fa34b7724d`, a commit of pull request #68, which holds pull request #52 (copied at `cb79689`, resynced 2026-10-08 to `b3c9679`, 2026-10-13 to `2e16697`, 2026-10-17 to `618e824`, 2026-10-19 to `fad5aae`, 2026-10-21 to `b110bab`, 2026-10-23 to `74c124a`, 2026-10-24 to `36018e19`, then `0947dea5`, 2026-10-26 to `8df32c51`, 2026-11-10 to `3d14a7bb`; then on pull request #68: 2026-11-13 to `06f27a5c`, 2026-11-22 to `91e1d53e`, 2026-11-23 to `f850698f`, 2026-12-07 to `a9acadf6`, 2026-12-14 to `ae08cee9` and 2026-12-23 to `3a099ce9`: see **Resync to b3c9679**, **Resync to 2e16697**, **L1 resync to PR #52 head `618e824`**, **L1 resync to PR #52 head `fad5aae`**, **Resync to PR #52 head `b110bab`**, **Resync to PR #52 head `74c124a`** and **Resync to PR #52 head `36018e19`** (steps 6 and 7: `0947dea5`) and **Resync to PR #52 head `8df32c51`**). Phase 5 (from 13 Nov 2026) pins PR #68 head `06f27a5c`; the code reaches it in chunk C1: see **Phase 5 pin: PR #68 `06f27a5c`** |
| cargo-vita | https://github.com/vita-rust/cargo-vita | `c6bbf22` |
| vitasdk-sys | https://github.com/vita-rust/vitasdk-sys | `cee132f` |
| examples | https://github.com/vita-rust/examples | `5ef9e08` |
| book | https://github.com/vita-rust/book | `fec0a66` |
| vita-newlib-shims | https://github.com/vita-rust/vita-newlib-shims | `013e28c` |
| docker | https://github.com/vita-rust/docker | `c585981` |
| vitaGL | https://github.com/Rinnegatamante/vitaGL | `fdf4184` for the sources in `../../vitaGL`. The library linked is the newer build installed in `$VITASDK` (`libvitaGL.a` of 2025-08-28: no `vglEnd`, adds `vglShaderGxpBinary`); FFI is declared against `$VITASDK/arm-vita-eabi/include/vitaGL.h`. |

## Copied files

Add a row for every file or folder copied into this repo: the source path, the destination, the reference commit, and any edits made (PLAN.md §5.2 and §5.3 list the allowed ones).

| Source | Destination | Commit | Edits |
|---|---|---|---|
| `skate-3-rust-engine/crates/skate-core/` (whole crate: `src/`, `tests/`, `Cargo.toml`) | `crates/skate-core/` | `cb79689` | Only the PLAN.md §5.3 edit: every `.mul_add(` → `.madd(` (1,416 calls in 279 files), plus a `use crate::madd::Madd as _;` (`use skate_core::madd::Madd as _;` in `tests/`) after each file's leading `//!`/`#![…]` block (left out in 3 files that get it through `use super::*`). New `src/madd.rs` and `pub mod madd;` in `lib.rs`. `Cargo.toml`: a `no-fma` feature and a `[package.metadata.vita]` block. M3: see **M3 performance edits**. |
| `skate-3-rust-engine/crates/skate-data/` (`src/`, `tests/`, `Cargo.toml`, 5 of 9 `examples/`) | `crates/skate-data/` | `cb79689` | Byte-identical at M1/M2; M3 performance edits listed under **M3 performance edits**; M6 file-access edits under **M6 data edits**. Not copied: `examples/{apt_data,apt_movie_data,hud_data,scoring_flow_data}.rs`, which `#[path]`-include APT/HUD sources from skate-game (the HUD is cut). `tests/fixtures/retail-collision.rwcmset` (843 B, a synthetic upstream fixture) is present locally but **not committed**: `*.rwcmset` is a blocked pattern, so `tests/retail_collision.rs` only builds where the reference is next to the repo; copy the fixture from there. |
| `skate-3-rust-engine/crates/skate-mods/src/schema.rs` lines 136–190 (`TrainerTuning`, its `Default` and `valid()`) | `crates/skate-trainer-stub/src/lib.rs` | `cb79689` | Removed the serde derives and `#[serde(...)]` attribute; nothing else changed. Added one test. |
| `skate-3-rust-engine/crates/skate-game/src/`: `physics/` (incl. `climbing/`), `graph_host/`, `camera/`, `skater_animation/`, `animation_pose/`, `grind_world/`, `physics.rs`, `graph_runtime.rs`, `skater_animation.rs`, `animation_pose.rs`, `grind_world.rs`, `difficulty.rs`, `camera.rs`, `presentation.rs`, `scoring_runtime.rs`, `input.rs` + 6 `input/` files, and the headless `tests/` | `crates/skate-sim/src/` (same relative paths) | `cb79689` | 391 of 427 files byte-identical. See **skate-sim edits** below. |
| `skate-3-rust-engine/crates/skate-game/src/`: `apt_display.rs`, `apt_movie.rs`, `apt_scene.rs`, `apt_text.rs`, `apt_vm.rs`, `hud_runtime.rs` (the original HUD movie runtime; M9) | `crates/skate-ui/src/` (same names) | `cb79689` | **Byte-identical** (`cmp`); none of them uses Bevy. `scoring_hud.rs` (the Bevy renderer and lifecycle) is not copied: `vita-render` draws the batches and `skate-vita` drives the movie. `crates/skate-ui/src/tests.rs` is skate-data's `examples/hud_data.rs` (the reference's data-only HUD audit: 1,800 frames, `cb79689`) turned into an `#[ignore]` test, with the data path read from `SKATE3_ASSET_ROOT` |
| `skate-3-rust-engine/crates/skate-game/src/session_marker/`: `state.rs`, `noise.rs` (byte-identical, with their tests), `validation.rs` (only the Bevy import and `#[derive(Resource)]` removed), `mod.rs` (the update logic; M9) | `crates/skate-sim/src/session_marker/` | `cb79689` | `mod.rs` is the reference's update without the Bevy plugin/system/resource wrappers; no replay or vehicle checks (neither exists here); no map generation (a session is one map); the UI clock is the tick period instead of `Time<Real>` (identical at 60 Hz, pauses with the simulation); the three native audio ids are returned, not written as messages; `Noise` is exposed through `DissolveNoise`; `Session::step` runs it at the reference's place (after the input, before the controls) only when `set_session_markers(true)` (the oracle corpus never holds LB and its dumps stay 20/20 either way). `hud.rs` and `effect.rs` (Bevy rendering) are not copied: the game draws the overlay through `vita-render` |
| `skate-3-rust-engine/tools/prepare_hud.py` (`cb79689`; `prepare()` and its use of the vendored `tools/vendor/skate3_ui` extractor, MIT) | `tools/prepare_ui_screen.py` | `cb79689` | The logic of `prepare()` with the bundle and the output name as arguments instead of constants (and unresolved shapes recorded instead of raising); it imports `prepare_hud.font_mapping` and the vendored extractor from the reference checkout without copying them, read-only (`sys.dont_write_bytecode`). Output is the user's private data (`../game_data/ui-screens/`), never committed |
| `bevy_transform` 0.18.1 `src/components/transform.rs` (MIT OR Apache-2.0): `Transform` fields, `IDENTITY`, `Default`, `from_matrix`, `from_translation`, `with_rotation`, `to_matrix` | `crates/skate-sim/src/transform.rs` | crates.io 0.18.1 | Removed ECS/reflect derives and doc links. |

Dependencies (not copied): `texpresso` 2.0.2 (MIT, DXT encoder in vita-bake); `font8x8` 0.3.1 (MIT; Daniel Hepper's public-domain 8×8 font) draws the input lab's text in `crates/skate-vita/src/gfx.rs`.

Ported (re-implemented from reference logic, M5):

| Reference | Here | Notes |
|---|---|---|
| `skate-game/src/animation.rs` `present` + `render_basis` (`cb79689`) | `crates/skate-vita/src/skin.rs` | The same bone-local blend (`(bones[parent]·B)⁻¹ · bones[bone]·B`, lerp/slerp/lerp via the copied `presentation::blend`) and composition, producing GPU skin matrices `root · global · inverse bind` instead of Bevy joint transforms |
| `skate-game/src/world.rs` `spawn_test_world` colours and light, `presentation.rs` camera conventions | `crates/vita-render/src/{course,math}.rs` | Course group colours, the (4, 7, 4) sun, the clear colour; the camera looks along local −Z with the stock vertical FOV |
| `skate-game/src/retail_world.wgsl` + `retail_tone.wgsl` (lightmapped retail look: `lm² · albedo² · kd · exposure`, then the retail tone curve), `skate_world.rs` `render_groups` (triangles by their first vertex's 1-based material) and the horizon clear colour (environment[3..6]) | `shaders/park*.cg`, `tools/vita-bake/src/map.rs` | One fixed exposure instead of auto-exposure; no normal maps, detail, decals, specular or environment maps; water families dropped (PLAN §7) |
| `skate-game` skin binding (`animation.rs` `bind`: joints matched to the stock rig by name, non-joint ancestors must be identity) | `tools/vita-bake/src/main.rs`, `crates/skate-vita/src/skin.rs` | Checked at bake time (identity ancestors, joint parents) and at load (names) |

Followed but not copied: `crates/skate-vita/build.rs` takes its link-library list from the vitaGL samples' Makefile (`vitaGL/samples/*/Makefile`, `fdf4184`), as PLAN.md §6.2 says. `crates/skate-vita/src/vgl.rs` declares a few prototypes from the installed `vitaGL.h`. The unsafe self (`vita_make_fself_flags = []` in `crates/skate-vita/Cargo.toml`) and the look for `libshacccg.suprx` in `ux0:data` come from Tezla55's fork, https://github.com/tezla55/skate-3-vita (`b3442b6`, GPL-3.0); the look is written differently (after vitaGL's init, `find_shader_compiler`).

## skate-sim edits

All edits are the mechanical ones PLAN.md §5.2 allows. None changes a recovered routine, constant, iteration order or the `frame.rs` stage order. Desktop check: all 245 skate-sim tests give the same result as in the reference skate-game, both by default and with `SKATE3_ASSET_ROOT --include-ignored` (docs/milestones/M2.md).

| Edit | Files |
|---|---|
| `bevy::log::{info,warn,debug,error,info_span}` → `tracing::…`. `bevy::log` *is* a re-export of the tracing macros, and the call sites use tracing's structured-field syntax, which the `log` crate cannot parse. Release builds compile out info/debug (`release_max_level_warn`). | 16 files under `physics/`, `camera/`, `graph_host/action.rs`, `skate_world.rs` |
| `#[derive(Resource)]` and `use bevy::prelude::Resource` removed | `graph_runtime.rs`, `input/controllers.rs`, `physics/skater.rs`, `physics/controls.rs`, `camera/runtime.rs`, `physics.rs`, `input.rs` |
| `bevy::prelude::*` / `bevy::math::*` → the same glam 0.30.10 types (`bevy_math` 0.18.1 re-exports them) and the copied `Transform`; the prelude's `default()` → `Default::default()` | `physics.rs`, `physics/climbing/{mod,clip,contacts,ledge}.rs`, `animation_pose/authored_clips.rs`, `presentation.rs`, `skate_world.rs` |
| Bevy systems → plain functions: `physics::advance` (`Res`/`ResMut` → references; returns the error instead of sending `AppExit`; the caller applies `period()` as the next fixed timestep; vehicle check removed) and `controls::sample` (same body) | `physics.rs`, `physics/controls.rs` |
| New `physics::fixed_tick` = `controls::sample` then `advance`, the chained `SimulationSet::{Controls, Physics}` order | `physics.rs` |
| Bevy plugins and render-side systems removed: `PhysicsPlugin`, `physics::present`, `InputPlugin` + `poll_controllers`/`publish_actions`, `GrindGeometryPlugin`, `CameraPlugin` + `spawn`/`present`/`set_world_environment` (and its Bevy test), `PresentationPlugin` | `physics.rs`, `input.rs`, `grind_world.rs`, `camera.rs`, `presentation.rs` |
| `presentation.rs`: `capture` system → function with the fixed timestep passed in; replay recording/playback removed (replay deferred, §9) | `presentation.rs` |
| `skate_mods::TrainerTuning` → `skate_trainer_stub::TrainerTuning` | `physics.rs`, `physics/frame.rs`, `physics/ground_runtime/settings.rs` |
| Multiplayer: `physics/network.rs` keeps only `Proxies` (always empty), `bounds` and `xyz`, so `solve.rs`/`skeleton_feedback.rs` stay unchanged; `skate_net` snapshot code, `Schema`, `append`, `append_vehicle` not copied | `physics/network.rs` |
| Crash-report breadcrumb `crate::crash_context::requested(…)` removed (it only wrote a ring buffer that nothing in the simulation reads) | `physics/player_state/transition.rs` |
| APT HUD glue `ScoringRuntime::hud_input` and its `apt_vm`/`hud_runtime` imports removed (the APT HUD is cut) | `scoring_runtime.rs` |
| PLAN.md §5.3: every `.mul_add(` → `.madd(` (144 calls in 36 files) with `use skate_core::madd::Madd as _;`; `no-fma` feature forwarded to skate-core | 36 files |
| Partial copies of Bevy-coupled files: `skate_world.rs` = lines 27–356 (collision only); `input/platform.rs` = the `DevicePacket`/`DeviceError` types only; `animation.rs` = `native_matrix` only; `customiser.rs` = `scalar` + `apply_preferences` only | those files |
| New: `lib.rs` (crate root mirroring skate-game's module tree), `transform.rs` | |
| M9 HUD feed (no simulation change): `ScoringRuntime::hud_feed()` and the plain-data `HudFeed`, skate-game's removed `hud_input` field for field (same casts and divisions) plus the three pulse flags `new_trick`, `modified_trick`, `close_tricks` that `scoring_hud.rs` passed to `Runtime::update`; `Session::hud_feed()`. skate-sim does not depend on the HUD runtime: the caller builds `hud_runtime::Input` (`trick_metrics`: the trick name and four `false`, as `hud_input` did) | `scoring_runtime.rs`, `physics/live.rs` |
| M7 game API (no simulation change): `Session::{score, state_id}` (read-only HUD and sound-cue state), `Session::set_difficulty` (the stock `GamePhysics::set_difficulty`, as skate-game's menu), `Session::respawn` (the stock `SkaterRuntime::travel_to` to the world's spawn, as skate-game's pause-menu teleport); `ScoringRuntime::hud_sequence()` (read-only: sequence score, clean, sketchy, what the removed `hud_input` published) | `physics/live.rs`, `scoring_runtime.rs` |
| M6: `Session::load_map` (the same load on a retail map: `validate_runtime`, then `load_with_difficulty(Some(map))`, as skate-game's map startup) | `physics/live.rs` |
| M5 render API (read-only): `Session` calls the copied `presentation::capture` after each tick (as skate-game's capture system), exposes the snapshot pair, the stock bone names and `course_surfaces()` (the `ground::surfaces()` quads), and re-exports `Snapshot`, `blend` and `Transform`; run-live still 20/20 | `physics/live.rs` |
| M4 game-loop API (new files, no simulation change): `physics/live.rs` (`live::Session`: load + one tick in the oracle harness's order; `sim-oracle run-live` gives bit-identical dumps, 20/20), `input/live_input.rs` (the harness's slot-0 publication), `ScoringRuntime::trick_label()` (read-only; what the removed `hud_input` published) | `physics.rs`, `physics/live.rs`, `input.rs`, `input/live_input.rs`, `lib.rs`, `scoring_runtime.rs` |
| skate_vita hooks (feature `oracle`, off by default): `#[path]` modules for the shared oracle harness in `physics.rs` and `input.rs`, and its re-export in `lib.rs` | `physics.rs`, `input.rs`, `lib.rs` |

## skate-ui edits (M9)

`skate-ui` is the reference's HUD runtime, byte-identical until the front-end screens needed more. These edits extend it for the linked screens (`tools/link_ui_screen.py`, `docs/milestones/M9-progress.md` §3); none changes what the trick display does (`cargo test -p skate-ui -- --include-ignored` runs the reference's 1,800-frame audit on the owned data: unchanged).

| Edit | File |
|---|---|
| Opcodes `0xa5` (push member `operand` of the popped object), `0xa6` (pop a value into the variable `operand`, as `0x1d`) and `0x26` (Trace, ignored), used by the front-end init and construct blocks | `apt_vm.rs` |
| `Control::clip_actions` / `ClipAction` (decoded placement clip actions), `Placement::clip_actions`, `CREATION_EVENTS` (Load 0x1, Initialize 0x200, Construct 0x40000); the "clip actions are not implemented" error now only fires for undecoded ones | `apt_display.rs` |
| `Movie::class_for` (`Object.registerClass`: character → class), the `CONSTRUCTOR` pending entry queued by `create` for a registered clip (it takes the class's prototype), the creation clip events queued before the new clip's own frame actions (Flash's order: construct event, constructor, frame scripts), `create` and `remove` made `pub(crate)`, clips attached at `ATTACH_DEPTH` and above kept across a parent's seek | `apt_movie.rs` |
| `Shape::texture` optional (untextured solid fills draw with the texture key `WHITE`), `Vertex::uv` defaults to 0 | `apt_scene.rs` |
| Inventory fixes: constructors `TextFormat` and `Object` build plain objects; opcodes `0x42` InitArray, `0x43` InitObject, `0x4a` ToNumber, `0x4b` ToString, `0x44` TypeOf, `0x30` RandomNumber (always 0); `Pop` (`0x17`) on an empty stack is a no-op; `gotoAndPlay`/`gotoAndStop` with an unknown label do nothing; a font with no native layout is skipped and text in it draws nothing; a shadow font without the heavy foreground in the same movie draws the shadow alone; underflow errors name the block and opcode | `apt_vm.rs`, `apt_movie.rs`, `apt_text.rs`, `apt_scene.rs` |
| `_xscale` / `_yscale` set by a script scale (or, negative, mirror) a clip's placement axes (the trick analyzer mirrors its gesture in switch); unset, the placement's own scale stays | `apt_scene.rs` |
| Resync b3c9679: `trick_names.rs` is skate-game `scoring_hud.rs`'s `localize_trick` and `humanize_trick_id` (unchanged, pure functions), and `hud_runtime` passes `GetCurrentTrickName` and the first `GetCurrentTrickMetrics` value localized as a literal (`#…`), as upstream's `hud_runtime` does: the scorer now composes names from several localization ids | `trick_names.rs`, `hud_runtime.rs` |
| New files: `apt_attach.rs` (`attachMovie`, `removeMovieClip`), `menu_runtime.rs` (the runtime for linked screens: natives, `registerClass`, constructors, drains) | `skate-ui/src/` |
| P1 (replay editor): setting an array element past its end grows `length` (Flash's behaviour; the menu picker fills its items by index) | `apt_vm.rs` |
| P1: `Math.ceil`; `setTextFormat` keeps the format's colour, font and size on the field (`textColor`, `textFont`, `textSize`), and the scene and the width measure use them (`TextAssets::names`, `field_font`) | `menu_runtime.rs`, `apt_text.rs`, `apt_movie.rs`, `apt_scene.rs` |
| P1: `textHeight` on text fields; word-wrapped fields break lines at their width and at `^`; a NaN `_x`/`_y` (a layout from a clip's missing `_width`) draws at the origin instead of failing; helpers `clip_size`, `size_buttons` (measured `_width` of the button menus' icons), `text_fields`, `world_position`, `dim` | `apt_movie.rs`, `apt_scene.rs` |
| P1 new files: `replay_editor.rs` (the `FEReplayMenu` host of `replay_editor2` and the `replay_help` host), `popup.rs` (the `Popup` host of `sk8popup`) | `skate-ui/src/` |

## M3 performance edits

PLAN.md §5.4 allows performance changes that the oracle verifies. After each of these, `scripts/verify-parity.sh` gave 20/20 bit-identical dumps against the reference (mul_add build) and against the no-fma baseline, and the Vita dumps matched desktop no-fma. None changes a recovered routine's arithmetic, its operation order or the `frame.rs` stage order.

| Edit | Files |
|---|---|
| `madd`: `soft-fma` (correctly rounded `fmaf_exact`, fast path + `#[cold]` slow path), `fma-f64`, `madd-audit`/`madd-count` diagnostics | `skate-core/src/madd.rs`, `Cargo.toml` |
| Stage profile (feature `stage-profile`, zero-sized when off): `profile::Scope` in skate-core, tracing spans in skate-sim, `profile_take()`/`arithmetic()` | `skate-core/src/profile.rs`, `physics/board_step.rs`; skate-sim `lib.rs`, `physics/{frame,solve}.rs`, `skater_animation.rs` |
| Solver kernels `#[inline(always)]`; `packed::pass` generic over the kernel closure instead of `&dyn Fn` | `skate-core/src/physics/solver/{contact,contact_data,drive,joint,joint_data,packed}.rs` |
| World queries: skip a triangle whose bounds miss the union of the query volumes' bounds, only when authored query metadata is present (the per-volume test that follows rejected the same triangles) | `skate-core/src/physics/board_world.rs` |
| Action graph: operations borrowed from a shared `Arc<[ActionInstance]>` instead of deep-cloned on begin/update/end/hook | `skate-sim/src/graph_host/action.rs` |
| `Collections`: an index (id → row, keeping the first match as the linear search did) and per-path memoised `load()` behind an `Arc` | `skate-data/src/collections.rs` |
| Narrowphase stack traffic: `best_separating_direction` projects each candidate into one local interval per shape right before comparing it (was: two zero-filled 16-slot interval arrays, 1.5 KB per call); `maximum` fills the caller's zeroed feature record instead of returning 576 bytes by value. Same projections, same selection order | `skate-core/src/physics/world_contact/{projection,primitive_query,primitive_pair}.rs` |
| `BoardWorld::line_candidates`: with query metadata and valid bounds, each candidate mesh's triangles come from a per-mesh bounds hierarchy over the triangle bounds (new `board_world/triangle_index.rs`, built in `with_query_metadata`) instead of a linear filter of the whole mesh range; same indices, same order (union-bounds pruning, sorted per mesh; equivalence test in `board_world/tests.rs`). `candidate_ranges` split into `candidate_meshes` + mapping, same code | `skate-core/src/physics/board_world{,/broadphase,/triangle_index,/tests}.rs` |
| Pack once: new `PackedPrimitive` and `primitive_triangle_world_contacts_packed` / `primitive_pair_contacts_packed` (the old entries wrap them). `query_primitives` packs each volume once per query and each triangle on its first overlapping volume; the skater self-contact assembly packs each volume once per tick. `query_primitives` also takes its union-filtered triangles from the triangle hierarchy (same indices and order) | `skate-core/src/physics/{board_world.rs,world_contact/{mod,primitive_query,primitive_pair}.rs}`; skate-sim `physics/solve/assembly_contacts.rs` |
| Early reject in the generic SAT: `best_separating_direction_unless_above` (new, beside the unchanged `best_separating_direction`) compares the same candidates in the same order, face normals first, and returns None once the running best exceeds the caller's own gate threshold (later candidates only raise it; a NaN best never stops early). Both narrowphase entries form that threshold before the search (pure arithmetic, same expression). `separating_axis_candidates` split into `normal_candidates` + `edge_candidates` (same code). Equivalence test over 40,000 random pairs and thresholds | `skate-core/src/physics/world_contact/{axes,projection,primitive_query,primitive_pair}.rs` |
| Diagnostics, off by default: feature `kernel-bench` (narrowphase input capture + phase timing, `world_contact/kernel_bench.rs`, two `#[cfg]` capture calls); `primitive_query::contact_points` and `primitive_pair::separating_direction` made `pub(super)` for it | `skate-core/src/physics/world_contact/{mod,primitive_query,primitive_pair,kernel_bench}.rs`, `Cargo.toml` |
| Animation keys decoded on first use: `VbrStream` (the owned header of `VbrDecoder`, which now wraps it), `decode_frame_into`; the IDCT weights computed once per (frame, channel type) instead of per value, same operations; `ClipFrames::frames` is a `Frames` (decoded, or stock keys decoded on first use, each 8-frame block unpacked once); readers use `Frames::get`/`to_vec`. A corrupt key now errors when first sampled instead of at the clip's first use. | `skate-core/src/animation/vbr/{mod,transform}.rs`; `skate-data/src/animation_frames{,/native}.rs`; skate-sim `animation_pose.rs`, `animation_pose/authored_clips.rs`, `tests/animation_pose.rs` |

## M7 memory edit

The M3 lazy keys were never freed: playing on the Vita grew the heap by ~30 MB in four minutes, and all 131,642 stock keys would not fit in the 224 MB heap. Checked like the M3 edits: `verify-parity.sh` 20/20 + 20/20; `sim-oracle run-live` (which trims) 20/20 against the no-fma baseline with the default bound, and with `ORACLE_ANIM_BUDGET=0` (every idle clip released each second, then re-decoded) 20/20 no-fma and 20/20 against the reference (mul_add); the asset tests give the same results as before (231 passed, the same 17 failing).

| Edit | Files |
|---|---|
| A stock clip's decoded keys and unpacked blocks live in one cache behind a `Mutex` and are handed out as `Arc<[SampleWords]>`; `Frames::get` returns a `Key` (derefs to `&[SampleWords]`). `Frames::{decoded_bytes, release}`, `AnimationFrames::trim_decoded(budget)`: releases the keys of the least recently used clips not requested in the last two epochs while above the budget, down to three quarters of it. A failed key decode is no longer cached (it fails again identically). Callers: one `&` (`validate_samples(&clip.frames.get(i)?, …)`) and `zip(second)` → `zip(second.iter())` in `sample_clip`, same values in the same order. `live::Session` trims to `ANIMATION_BUDGET` (24 MiB) after every 60th tick | `skate-data/src/animation_frames{,/native}.rs`; skate-sim `animation_pose.rs`, `physics/live.rs`; sim-oracle `ORACLE_ANIM_BUDGET` |

## M6 data edits

For the baked packs (PLAN.md §3 "std::fs behind a trait", §7 `sim.pak`). No simulation code changes. With nothing mounted the loaders behave exactly as before (verify-parity 20/20 + 20/20); the corpus loaded only from `sim.pak` + `anim.pak` (strict, no disk) is 20/20 identical to the no-fma baseline (`sim-oracle run-live --packs`).

| Edit | Files |
|---|---|
| New `vfs` module (mounted in-memory files, else `std::fs`; strict mode) and `binary` module (magic-tagged binary records) | `skate-data/src/{vfs,binary,lib}.rs` |
| The loaders' file reads go through `vfs` (`read`, `read_to_string`, `is_file`) | skate-data `collections.rs`, `physics_skeleton.rs`, `manifest.rs`, `state_graph.rs`, `gesture_patterns.rs`, `input_config.rs`, `abin/bank.rs`, `skate_map.rs`; skate-sim `camera/runtime.rs`, `physics/climbing/clip.rs`, `animation_pose/authored_clips.rs` |
| The three JSON loaders also accept the binary form of their file (same values: strings as-is, numbers as their parsed integers), then run the same validation; `encode_json` writes it (desktop bake). `GameAssets::parse` split into deserialize + `validate` | `collections.rs`, `physics_skeleton.rs`, `manifest.rs` |

Not code edits, but they change timing: Vita builds use `-C llvm-args=-pre-RA-sched=list-ilp` (docs/toolchain.md), and Vita binaries link `tools/vita-libc/aeabi_mem.c`, which routes the AEABI memory builtins to SceLibc (docs/toolchain.md). The Vita dumps stay bit-identical to desktop no-fma.

Tests not copied (outside the sim): everything under skate-game `src/tests/` not listed above (`map_transition`, …) and the tests of uncopied modules (renderer, HUD, multiplayer, replay, customiser UI).

Synthetic fixtures: `maps/format-demo.skate` (737 B, made by the reference's `tools/make_skate_demo.py`) and `crates/skate-data/tests/fixtures/retail-collision.rwcmset` are not retail data, but their extensions are blocked, so they stay gitignored. `scripts/setup-fixtures.sh` copies them from the reference.

## M10 streamed collision (skate-sim, skate-core)

| Edit | Files |
|---|---|
| New `collision_window.rs`: cluster set decoded as `skate_world::retail_collision_world` does (lines 137-212 copied, triangles kept per query mesh), windows built from the meshes near the deck and the skater in archive order | `skate-sim/src/collision_window.rs` |
| `decode_native_edges` made `pub(crate)` | `skate-sim/src/skate_world.rs` |
| `BoardWorld::broadphase_limits` / `with_broadphase_limits` (read and carry the whole world's query paddings; additive, no change to any query) | `skate-core/src/physics/board_world.rs` |
| `GamePhysics::window`, `follow_window` (called once per tick before `frame::advance`), respawn candidates validated against a world built around them; all inactive unless `collision_window::configure` turned windows on | `skate-sim/src/physics.rs`, `physics/live.rs`, `physics/respawn.rs`, `tools/sim-oracle/harness/oracle_harness.rs` |

## Resync to b3c9679 (2026-10-08)

Upstream moved from `cb79689` to `b3c9679` (158 commits), with fixes the port lacked (the darkslide exit, state 202 `PhysicsAirSecondary`, crashed the session). Every copied file was merged three ways: ours (the `cb79689` copy plus the edits recorded above) against base `cb79689` and upstream `b3c9679`, with the PLAN.md §5.3 `madd` transform applied to base and upstream first (it reproduces 1,122 of the 1,202 copied files exactly; the other 80 are the recorded edits). 104 files took upstream's version unchanged, 13 merged cleanly, 36 new upstream files were copied (with the `madd` transform), 2 deleted files were removed, and 22 conflicts were resolved by hand as listed here. The edits above still apply; the commit column of the copy rows now reads `b3c9679` for the merged files.

| Edit | Files |
|---|---|
| Conflict: upstream's water exclusion (collision groups 7 and 16 skip water triangles) and its `break 'triangles` on a full contact buffer, merged into the M3 query loop (per-mesh index, pack once); the flush and the returned contacts are unchanged | `skate-core/src/physics/board_world.rs` |
| Conflict: upstream's own lookup index and `Field::array` / `FieldArray`; the M3 index is kept, `override_profile` is ported onto it (copy on write, index rebuilt), the binary pack form encodes `array` (kind `COL2`; a `COLL` sim.pak must be rebaked), upstream's index tests run against our index | `skate-data/src/collections.rs` |
| Conflicts kept as both: profile scope + upstream `solved_reactions`, `vfs`/`binary` + upstream modules, M3 test + upstream water tests; `input_config.rs` keeps `vfs` (no `fs` import) | `board_step.rs`, `skate-data/src/lib.rs`, `board_world/tests.rs`, `input_config.rs` |
| Upstream removed trainer tuning (`GamePhysics::trainer`, `GroundSettings::tuned`) and the vehicle ejection from the tick: taken | `physics.rs`, `physics/frame.rs`, `physics/ground_runtime/settings.rs` |
| `bevy::log` → `tracing`, `Resource` derives removed (as at `cb79689`) in the merged code | `scoring_runtime.rs`, `physics/input_teleport.rs`, `physics/offboard/contact_toolkit/world.rs`, `input/controllers.rs`, `camera/runtime.rs` |
| `physics::advance` stays the plain function; upstream's `board_surface` (read-only, for audio) added; its `dev_trace` checkpoints (debug builds only) come with `frame.rs` | `physics.rs` |
| Mod and host hooks left out of the solve (`apply_parts`, `solid_contacts::append`, `modding::player_physics::{joints, filter_joints, filter_drives, filter_possession, before_solve, after_solve, joint_loads}`, `capture_dynamics_reactions`): with no mods each is the identity or only observes; `solve.rs` and `network.rs` keep the `cb79689` copy | `physics/solve.rs`, `physics/network.rs` |
| New stand-ins for host crates: `dynamics.rs` (`SolidBody`, an uninhabited type: no Rapier solids can exist), `physics/solid_contacts.rs` (`constrain_ground`: upstream returns the target unchanged with no solids), `physics/offboard/mod_solid_ground.rs` (empty vehicle edge cache, no vehicle probed or found); `Proxies::{solids, groups}` (always empty); `skate_dynamics::SolidBody` → `crate::dynamics::SolidBody` | those files, `physics/offboard/{air_selector,ground_geometry,ground_sync}.rs`, `physics/network.rs` |
| `SkaterRuntime::{mod_part_overrides, mod_contact_frame, mod_joint_overrides}` removed (written, never read without mods) | `physics/skater.rs` |
| `custom_difficulty::load_collections` returns the stock collections without the Custom overlay (no Custom difficulty on the Vita; the overlay only adds `physics_mode/test`, which the stock difficulties never read, and would copy the shared table per load) | `custom_difficulty.rs` |
| `camera/angle.rs` (retail Camera Angle setting through `skate-mods`) not copied: `CameraRuntime::camera_type` is upstream's default, High (graph type 1). `skate_mods::presentation::CameraShotTuning` → the copy in `skate-trainer-stub` (serde removed); nothing sets one | `camera/runtime.rs`, `camera/shot_data.rs`, `skate-trainer-stub/src/lib.rs` |
| `presentation::capture` uses upstream's `presentation_frame()` (through the new skate-core `ManualCam`) and counts `cuts`; replay recording still left out | `presentation.rs` |
| Session marker: upstream's facing (`physics::facing_from_visual`) replaces the velocity projection; the `modifier` field for the menu-open sound; the Bevy plugin and message writers stay out | `session_marker/mod.rs` |
| `DevicePacket::kind` (always `None`) and a stub `ControllerKind`; `input/controller_kind.rs` (SDL) not copied, `ControllerInput` keeps the `cb79689` copy | `input/platform.rs`, `input/live_input.rs`, `input/controllers.rs` |
| skate-ui: upstream deleted `Draw::size`, `Vm::construct` (used here by vita-render and the menu runtime) and made `hud_runtime` localize through the Bevy `scoring_hud`: all three files keep the `cb79689` copy | `skate-ui/src/{apt_scene,apt_vm,hud_runtime}.rs` |
| Not copied: skate-data `src/xex/` (Xbox 360 executable decryption: it embeds the retail XEX key), `src/ocean_pca.rs` and `examples/xex_unpack.rs` (its only users, the ocean renderer's wave table read from the executable); never needed by the simulation |
| Not copied (Bevy, Rapier, SDL or upstream documentation): `tests/audio_state_capture.rs`, `input/tests/action_docs.rs`, `input/tests/controller_kind.rs`, `physics/camera_angle_tests.rs`, the Rapier platform test in `physics/foot_ik_queries.rs`, and the two HUD tests in `scoring_runtime/tests.rs` (`composed_names_localize_every_component`, `landed_multiplier_reaches_hud_across_repeated_tricks`) | |
| Physics setting (game API, no change to a solve): `GamePhysics::set_solver_iterations` / `Session::set_solver_iterations` set `settings.step.iterations`, which every board/skater solve reads. Upstream's 50 (retail, `settings::SIMULATION_ITERATIONS`) stays the default; the Vita's "Fast" physics uses 25 (the `cb79689` value, `physics/default.RWMaxIterations`). `ORACLE_ITERATIONS=N` applies it in the harness and `run-live`, and `reference.sh` sets the reference's constant to N, so both modes are checked against upstream | `physics.rs`, `physics/live.rs`, `tools/sim-oracle/{harness/oracle_harness.rs,src/main.rs,reference.sh}` |
| Trick stance (upstream changed the scorer's stance to `[switch, fakie, regular, nollie]`, the nollie flag from the descriptor, 825E51A0): `live::Score::stance` reads slot 3 | `physics/live.rs` |
| Oracle harness: the grind words are now the active grind name, the raw animation chromosome, word 136 and the distance (upstream removed `mod_grind` and `active_family`); `skate_vita_only!` wraps the window follow (reference.sh defines it empty for the reference build) | `tools/sim-oracle/harness/oracle_harness.rs`, `physics.rs`, `tools/sim-oracle/reference.sh` |

Tests after the resync (desktop): skate-core 640 passed, 2 failed (the same two fail in upstream's own build); with `SKATE3_ASSET_ROOT`, skate-sim 276 passed and 16 failed, the same set as before the resync minus `production_factory_routes_three_handlers_and_all_five_conditions_to_grind_owner`, which upstream fixed; skate-data fails `private_archive_decodes_all_clusters` as before.

## Retail audio (branch retail-audio, stage S0, 2026-10-09)

| Source | Destination | Commit | Edits |
|---|---|---|---|
| `skate-3-rust-engine/crates/skate-audio/` (whole crate: `src/`, `tests/`, `examples/`, `Cargo.toml`) | `crates/skate-audio/` | `b3c9679` | PLAN.md §5.3 as for skate-core: every `.mul_add(` → `.madd(` with `use skate_audio_fma::madd::Madd as _;` after the leading doc block; `no-fma` feature forwarded. Default build: all 253 runnable tests pass; no-fma: one golden-vector test (`grain::board::positions_match_the_golden_vectors`) differs by 1–2 ulps, the fused rounding it pins |
| `skate-3-rust-engine/crates/skate-audio-fma/` (whole crate) | `crates/skate-audio-fma/` | `b3c9679` | `.mul_add(` → `.madd(` in `body.rs`; new `src/madd.rs` (`Madd`: `mul_add`, or `a*b+c` with the `no-fma` feature) and `pub mod madd;` |
| Diagnostic stage profiler (feature `profile`, off by default; empty scopes otherwise): `src/prof.rs`, scopes in `runtime.rs`, `mixer.rs` (voice render), `bus/mod.rs` | `crates/skate-audio/src/` | | Timing only, no computation changed |
| Vita performance (retail-audio option A, measured with `scripts/vita-audio-bench.py`): `skate_audio_fma::biquad4` runs four channels of the biquad in NEON lanes (`neon.rs`, only with `no-fma` on ARM; unfused `vmla` = the same `a*b+c`, Vita output still bit-identical to the desktop); `dsp::biquad::kernel_many` feeds it the channels that take the plain kernel (HPF/LPF and PeakingIir2 `process`); `EqBuses::render` skips an idle bus (silent input and a state unchanged by the last silent block, or only the bias residue under 1e-12), dropping that residue from SFX Master (test `idle_buses_drop_only_the_bias_residue`: under 1e-11); `Buses` tracks touched / dirty EQ inputs so untouched ones are neither read nor cleared | `skate-audio-fma/src/{lib,neon}.rs`, `skate-audio/src/{dsp/biquad.rs,dsp/peaking.rs,bus/eqchain.rs,bus/mod.rs}` | | |
| `crates/skate-audio/tests/fma_paths.rs` `scene`, `drive`, `reverb01` | `tools/audio-bench/src/main.rs` | `b3c9679` | Voice count as a parameter, no poison variants |
| `skate-3-rust-engine/tools/asset_pipeline/audio_export.py` `BANKS` (`b3c9679`) | `tools/vita-bake/src/audio.rs` `BANKS` | `b3c9679` | The board set's bank names, without extensions. The exporter itself is not copied: the user runs the reference's `convert` (with the vgmstream r2117 Linux CLI) and `vita-bake audio` packs its output |
| Sample storage (retail-audio S1) | `crates/skate-audio/src/adpcm.rs`, `mixer.rs` | | `Pcm::channels` is `Vec<adpcm::Samples>` (`F32` as the reference, or `Adpcm`: 4-bit IMA in 64-frame blocks that decode alone, to `f32` as the reference converts PCM16); the voice and grain resamplers read ADPCM through a block reader, the `f32` path is the reference's code; every `Pcm { channels: … }` literal in tests, examples and the bench maps its planes into `Samples::F32` |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/skate_events.rs` (whole file) | `crates/skate-sim/src/audio_events.rs` | `b3c9679` | The `observe` Bevy system is a plain function (physics, skater, cues, memory, `dt` instead of `Time::delta_secs`); `bevy::prelude` → `glam::Vec3` and `tracing::info`; no `Resource` derive; the state-log block (diagnostic file) and the bindings only it used removed; `Riding` public (re-exported as `AudioRiding`). `Session::step` runs it after the presentation capture when the tick succeeded, `Session::take_audio` hands the publication out; `run-live` stays 20/20 bit-identical to the no-fma baseline |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/library.rs` (whole file) | `crates/game-audio/src/library.rs` | `b3c9679` | No Bevy: `load` is `load_with` without content overlays (the manifest as it is), the overlay types and tests, the Bevy clip playback (`Clip`, `clip`, `ambience`, `sample`, `release`) and its test removed; files read through `skate_data::vfs` (sound.pak mounted); `wav_pcm` also reads `.ima` (`skate_audio::adpcm`); the world sources' tuning stays raw JSON (`crate::world_sources`), mod-file paths go through a stand-in that never matches (`crate::skate_mods`) |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/player_audio.rs` (whole file) | `crates/game-audio/src/player_audio.rs` | `b3c9679` | `bevy::log` → `tracing`; `skate_events::Riding` → `skate_sim::AudioRiding`; the two mod-only tests (`event_tags_fire_on_real_posts`, `rules_mute_and_layer_the_players_pop_grind_and_landing`) removed |
| `…/game_audio/grain_bed.rs` (whole file) | `crates/game-audio/src/grain_bed.rs` | `b3c9679` | The Bevy system `update` removed (its body is `Native::grain_bed_update`); `bevy::prelude` → `glam` / `tracing`; `timing::lock` (a plain lock with its profiler off) → `lock` |
| `…/game_audio/native.rs`: the host clock, `Pass`, the constants, `Native`, `PendingPass`, `WorldInstances`, `start*`, `ensure_bank`, the player bank loading, `bank_id` / `bank_loaded` / `loaded_banks`, `redeliver`, `release`, `hold_flag_inputs`, `azimuth` | `crates/game-audio/src/native.rs` | `b3c9679` | No prefetch worker, front end or resident mod banks (fields and calls removed); `HostClock::pass` takes the step count; `azimuth` takes the camera's position and forward (`Listener`); the Bevy systems `mixmap_frame`, `mixmap_tick`, `grain_bed::update`, `reverb_frame` are methods called in the reference's order by `Native::frame` (resources as `FrameInput`; reverb01 and no reverb zones: map audio regions not ported); `Native::render` = `Runtime::fill_stereo` (the Bevy stream) |
| `…/game_audio/mod_audio.rs`: `EventKind`, `Source`, `EventRow`, `EventBuf`, `MAX_EVENTS`, `record`, `Observed` and its `SpliceHost` impl, `intern`, `player_slot` | `crates/game-audio/src/mod_audio.rs` | `b3c9679` | Unchanged; `mod_rules::RuleSet` is an empty stand-in (no mods: never made, mutes nothing) |
| Vita host integration (retail-audio S1 step 4b) | `crates/skate-audio/src/adpcm.rs`, `mixer.rs`; `crates/game-audio/src/library.rs`, `grain_bed.rs`, `native.rs`; `crates/skate-data/src/vfs.rs` | | `Adpcm` keeps `(bytes, start)` so an `.ima` shares the mounted pack (`pcm_from_ima_shared`, `vfs::read_shared` / `mount_range` / `unmount`); `Library::read_pcm` / `shared_pcm` for the bank and grain WAVs (was read, copied and decoded). `Mixer::render`'s loop / fade path reads ADPCM through the block reader (`Voice::sample_read`; it decoded a 64-frame block per output sample). `Native::renderer` (`Renderer`: `fill_stereo` from the audio thread), `set_max_voices`, `voices`. All bit-identical (sim-oracle `audio-render` WAVs byte-equal) |
| Vita audio performance | `crates/skate-audio/src/dsp/reverb.rs`, `bus/env.rs` | | `ReverbModel1::process` runs one comb at a time over the block when every comb delay is at least the block (same sums in the same order; test `the_blocked_combs_match_the_per_sample_loop`). An env side faded to weight 0 whose wet outputs stayed under 1e-12 for 1 s stops rendering (LFOs keep running) until its weight rises |
| Streamed collision memory (retail-audio S1 step 4b) | `crates/skate-core/src/physics/board_world.rs`, `crates/skate-sim/src/collision_window.rs`, `physics.rs`, `physics/respawn.rs` | | `BoardWorld::new_in` / `with_query_metadata_in` (bounds buffer reused) and `into_buffers` (`WorldBuffers`); collision windows take their triangle, bounds and surface buffers from a pool (`reserve_buffers` at boot on the Vita, `recycle` from the window free thread, a finished build of an ended session, `Drop for Window` / `GamePhysics` / respawn `Scene`). Same contents: `scripts/verify-windows.sh` 20/20 with `bg:80,20` (University, DownTown), `bg:80,12` (University), `bg:60,8` (DownTown) |
| Packs on the card (retail-audio S1 step 4c) | `crates/skate-data/src/vfs.rs`, `crates/vita-pack/src/lib.rs` | | vfs entries are a range of a buffer in memory or a range of a pack file on the card (`mount_disk`, read on every access); `vita_pack::verify_file` hashes a pack in 1 MiB pieces. The Vita mounts sim.pak, anim.pak and ui.pak this way (38 MB less resident; index cached in `<pack>.idx`) and leaves the grains' unused speed bands out of sound.pak (6.7 MB; renders byte-equal without them) |
| Animation banks loaded once (retail-audio S1 step 4c) | `crates/skate-data/src/animation_banks.rs` | | `AnimationBanks::load` memoised per asset root, as `Collections::load` (M3): every session asked for OnBoard.abin (10.8 MB, two blocks per load) and OffBoard.abin again, which a fragmented Vita heap stopped having. verify-parity 20/20 (fma vs reference, no-fma vs baseline) |

| Background checks yield to the loaders (retail-audio S1 boot fix) | `crates/skate-data/src/io_gate.rs`, `vfs.rs`, `crates/vita-pack/src/lib.rs`, `district.rs` | | New `io_gate`: a loader's card read (vfs disk entries, the `sound.pak` mount) holds a `Foreground` guard; `verify_file` of the packs and of the districts calls `wait_background` before each piece (at most 1 s of waiting per piece). No data changes |

## Resync to 2e16697 (R1, 2026-10-13)

Upstream `main` moved from `b3c9679` to `2e16697` (11 commits: the grinds' per-volume world-query box and rail bails, the merged PRs #57-#60 with the retail menus 1, see-through fences). The port's physics, data and audio code was merged three ways as at `b3c9679` (ours / base / upstream, the `madd` transform applied to base and upstream first, `tools/sim-oracle/reference.sh` rebuilt at the new commit). Only what the Vita needs was taken; the rest is PC-side (the Bevy host and its menus) or belongs to later milestones.

| Taken | Files | Edits |
|---|---|---|
| The world query's per-volume box (`82777E70` / `8277BC58`): the swept, scaled box every triangle is tested against (also without query metadata), `VolumeMotion` in `BoardWorldVolume` (replaces `linear_velocity`), the capsule and box bounds in the recovered operation order (`82AD97A0`, `82AD9558`) | `skate-core/src/physics/board_world.rs`, `board_world/broadphase.rs`, `board_world/tests.rs`, `physics/tests/board_world.rs` | `.mul_add(` → `.madd(` (+ `use crate::madd::Madd as _;`); merged clean with the M3 per-mesh index and union filter (the union now includes the swept box, as upstream's cluster preselection does) |
| `linear_velocity: …` → `motion: VolumeMotion::of(…)` in the four volume constructors | `skate-sim/src/physics/colliders.rs`, `skeleton_colliders.rs`, `solve/assembly_contacts_tests.rs` (upstream `network.rs` has no counterpart: the network is a stand-in) | mechanical |

| Not taken (and why) | Upstream files |
|---|---|
| Retail menus: the menu tables, values, movies and the Settings, pause, Trick Guide screens come with R2 / M12 | `skate-core/src/menus.rs`, `menus_tests.rs`, `menu_values.rs`, `skate-data/src/menu_tables.rs`, `tests/menu_tables.rs`, `skate-game/src/retail_menus.rs`, `retail_menu_movies.rs`, `graphics_menu.rs`, `tools/prepare_menu_movies.py`, `tools/asset_pipeline/menu_tables.py` |
| The PC APT runtime and its menu support (our `skate-ui` has its own; the in-game HUD is unchanged) | `skate-game/src/apt_*.rs`, `hud_runtime.rs`, `scoring_hud.rs` (a refactor: `localize_trick` moves to `apt_text`; ours is `skate-ui/src/trick_names.rs`) |
| Audio option volumes into the MixMap Master inputs (`RetailVolumes`; the defaults write the same 32767 as before, so the board sounds are unchanged); to be taken with the Game Settings screen (R2) or A2 | `skate-game/src/game_audio/mod.rs`, `native.rs`, `emitters.rs` |
| PC host, mod VM, overlays and tools: frame-time counter, mods, scripting SDK, the app and the window | `skate-game/src/app.rs`, `main.rs`, `frame_timing/`, `modding/`, `skate-mods/`, `sdk/` |
| Rendering: see-through fences and grates (`environment.transparent`); our renderer and bake are separate (an optional visual follow-up: the material flag in `vita-bake`, alpha in `vita-render`) | `skate-game/src/retail_render.rs`, `retail_world.wgsl`, `tools/asset_pipeline/retail_material.py`, `asset_exports.py`, `versions.py` |
| A headless diagnostic of the PCU Library rail bails (needs the PC host's camera and assets) | `skate-game/src/tests/grind_bail.rs` |
| Docs and examples | `docs/hails-additions/`, `skate-data/examples/` |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/frontend.rs` (whole file; unchanged between `b3c9679` and `2e16697`) | `crates/game-audio/src/frontend.rs` | `2e16697` | No Bevy: `bevy::log` → `tracing`; the Bevy system `frame` is `Native::frontend_frame` (`native.rs`: this frame's requests, then on a pass the object once, volume from the MixMap's Master output 0); the tests are not copied (they need the install; `lib.rs` `the_marker_sounds_start_retails_splice_sounds` checks the same Splice sounds, 235 / 237 / 236, against the baked pack) |
| Session-marker sounds (retail-audio A2, part 1) | `crates/game-audio/src/frontend_marker.rs`, `native.rs`, `crates/skate-sim/src/session_marker/mod.rs` | | `frontend_marker`: `skate_sim`'s audio ids → the `fe` records of `ui_audio::SessionMarkerSounds`' defaults (`cellphone_activate`, `_place_marker`, `_marker_error`, `_goto_marker`); `FrameInput` gains `frontend` (record keys) and `teleport` (the Go To Marker hold, written to `player.teleport_effect`: `Class_Treatment`'s crackle); `Native::has_frontend`. skate-sim: `AUDIO_OPEN` (LB pressed, the reference's `SessionMarkerAction::Opened`). The Vita keeps `sk8_menu` resident (1.2 MB) |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/ambience.rs` (`update`, `mixmap_output`, `crossfade_ready`; `2e16697`) | `crates/game-audio/src/ambience.rs` | `2e16697` | No Bevy: `AmbienceHost` + `Native::ambience_update` / `ambience_output` (called around the MixMap tick as upstream's systems are ordered). The native phase machine (`skate_audio::world::ambience::Controller`), the zone lookup (`Library::region_key`) and the MixMap's AMBIENCE controls are upstream's. The beds are the runtime's direct voices (bank `1 << 22`) over streamed `.ima` files instead of Bevy voices; `RETAIL_SCALE` is taken out as upstream does while the native player runs. **Not ported yet:** the crossfade bank's transition sounds (the phase machine still reports `start_crossfade` / `stop_crossfade`), the per-map fallback bed, the mod events. `FrameInput.map` (name and load number) |
| Streamed samples (retail-audio A2) | `crates/skate-audio/src/stream.rs`, `adpcm.rs`; `crates/skate-data/src/vfs.rs`; `crates/game-audio/src/library.rs`; `tools/vita-bake/src/audio.rs`; `crates/skate-vita/src/packs.rs`, `retail_audio.rs` | | New `Samples::Stream`: one ADPCM channel of a file on the card, a window of three 36 KiB chunks kept filled by a prefetch thread (silence on an underrun), the first chunks read on the opening thread; the decoder is the same (`decode_block_bytes`), test `a_stream_decodes_like_the_in_memory_samples`. `vfs::disk_location`, `Library::bed_pcm` (streams from the pack when mounted from the card, else reads it), `vita-bake ambience` (`ambience.pak`, 137.5 MiB, `private/audio/ambience/<bed>.ima`), `packs::mount_on_card`, the prefetch thread on core 0 at priority 170 (`skate_audio::stream::set_thread_init`) |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/emitters.rs` (the sound-emitter half: `reach`, `falloff`, `Emitter`, `Node`, `prefetch_near`, `update`; unchanged between `b3c9679` and `2e16697`) and `native.rs` (`unload_map_banks`, `has_bank`, `post_emitter`, `claim_emitter_state`, `release_emitter_state`, `set_emitter_position`, `emitter_payload`, `write_position`, `azimuth`) | `crates/game-audio/src/emitters.rs` | `2e16697` | No Bevy; the five MixMap emitter states, the `c_emitter` posts redelivered every frame, the record test and the falloff are upstream's. **Not ported:** the reverb zones (`eVolumeType` 5), published emitters (`WorldEmitter`), the mod rules and events. The `.ems` list per map is a table (`ems_files`; upstream reads it from the stock collections). The azimuth uses the listener's forward vector (no camera roll). **Vita additions:** a loaded bank no started emitter plays and the listener is `EVICT` (90 m) away from is unloaded again (`Native::unload_bank`); a node starts only when its bank is already read (`Prefetch::ready`), never a card read on the host thread |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/native/prefetch.rs` (whole file minus the tests) | `crates/game-audio/src/prefetch.rs` | `2e16697` | `crate::library` paths; the worker runs the stream thread's init (core 0, priority 170: `skate_audio::stream::run_thread_init`); `ready()` (non-blocking). What it hides is the card's latency, not decoding |
| World banks and voices (retail-audio A2) | `tools/vita-bake/src/audio.rs`, `crates/skate-audio/src/mixer.rs`, `crates/skate-vita/src/retail_audio.rs` | | `vita-bake audio` also writes `world.pak` (the 95 banks the maps' sound emitters play, 81 MiB: samples and bank programs; read by proximity from the card) and keeps their manifest entries in `sound.pak`; `Mixer::world_reserve` (0 = the reference): voices of the world group open only while fewer than `max_voices - world_reserve` play (8 on the Vita) |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/crossfade_groups.rs` (whole file; `pub(crate)`) and `ambience.rs` (`start_crossfade`, `stop_crossfade`, the crossfade half of `mixmap_output`) | `crates/game-audio/src/crossfade_groups.rs`, `ambience.rs` | `2e16697` | The zone crossfades' four looping directional voices per zone pair, from the layout table (the reference checks it against the banks' programs; ours does not rebuild it from the program), as direct voices over the crossfade bank's samples (mixer bank `(1 << 22) + 1`). `Main_Ambience_Crossfade_*` go to `world.pak` (`vita-bake audio`) |
| `skate-3-rust-engine/crates/skate-game/src/game_audio/emitters.rs` (`reverb_zones`, `zone_records`, `zone_enabled`, `zones_at`) and `native.rs` (`reverb_frame`) | `crates/game-audio/src/emitters.rs` (`ZoneHost`), `native.rs` (`reverb_frame`) | `2e16697` | No Bevy; published `ReverbZoneVolume` zones not ported. `reverb_frame` takes the preset of the map's `audio_reverb` region under the skater (`Library::region_key`; reverb01 where none) and the zones the listener is inside (the `.ems` files' `eVolumeType` 5 records), as upstream |
| Pack index shipped by the bake (retail-audio A2) | `crates/vita-pack/src/files.rs`, `tools/vita-bake/src/audio.rs`, `crates/skate-vita/src/packs.rs`, `scripts/vita-run.py` | | `vita_pack::files::{index_of, encode_index, decode_index}`: `vita-bake audio` / `ambience` write `<pack>.pak.idx` (payload hash, then name, offset, length per file) next to the pack, `vita-run --upload-packs` uploads it, the Vita reads it instead of one pass over the pack (11 s of card time for a 137 MB pack); the format is the one the Vita already cached |
| LiveArea art (2026-10-14) | `static/sce_sys/icon0.png`, `pic0.png`, `livearea/contents/bg.png`, `startup.png` | | The project author's own images (`images_app_vita/`), converted to 8-bit palette PNGs with alpha kept as tRNS (the installer rejects RGB PNGs). Replaces the placeholders `tools/make-livearea-art.py` generated; that script is removed. No Skate 3 asset. |

## L1a: upstream PR #52 (living world), simulation part

Taken from the PR branch (`pull/52/head` at `ca647a3`, based on upstream `main` `2e16697`) although it is not merged upstream (the user's decision, PLAN.md §20). Method as for R1: a three-way merge per file (ours / base `2e16697` / PR head) with the `madd` transform applied to both sides first.

| Part | What | Edits |
|---|---|---|
| skate-core | 34 modified files merged without conflict; 84 new files (`living_world/*`: population, peds, traffic, NPC skater lines and AI, DMO streaming; `riding/skitching/*`, `player/offboard/move_object*`, `player/ghost.rs`, `riding/grounded/state/board_path*`) | `madd` in `board_path.rs`; `board_world.rs`: the M3 per-mesh triangle index is rebuilt where upstream rebuilds its query index (`append_triangles`, `replace_triangles_batch`: props created and moved) |
| skate-sim (skate-game's physics) | 52 files merged clean; conflicts resolved in `physics.rs` (our collision window kept beside upstream's prop layer, prop dynamics and prop carry; the Bevy plugin, systems and `present` left out), `frame.rs`, `solve.rs` (prop-layer contacts before our stage span), `skater.rs` (`Takedown`), `respawn.rs`, `camera.rs` (Bevy camera left out), `skate_world.rs` (render left out, `PropCollisionLayer` taken), `air_trajectory/grind.rs`; new: `prop_dynamics.rs`, `prop_carry.rs`, `prop_layout.rs`, `skitch_state.rs`, `ground_runtime/skitch.rs`, `board_path.rs`, `grind_world/props.rs`, `graph_host/motion_skitching.rs` and their tests | Bevy log macros → `tracing`, Bevy derives and systems (`apply_prop_tuning`, `sync_prop_transforms`, `apply_carry_settings`, `apply_respawn_settings`, `emit_respawns`) removed; `prop_carry_hud.rs` and `manual_landing_log.rs` (PC HUD and log) not taken; `solid.id` → `solid.id()` on the stand-in `dynamics::SolidBody`; stand-ins `frame_timing::hitch` (no clock), `trace_all::on` (false), `modding::player_physics::apply_parts` (no mods: no overrides), and `living_world.rs` with the PR's `vehicles::{CarGrabSpline, CAR_GRAB_TAG, parse_grab_splines}`, `npc_skaters::{PROXY_ID_TAG, prop_volumes}`, `peds::prop_obstacle_inputs`, `npc_sim::{WIPEOUT_BIT, walker_input}` copied verbatim; the Bevy-world tests of `skate_world.rs` and `skater_context_tests.rs` (Rapier solids) are not compiled |
| skate-data | `animation_metadata.rs`, `skate_map.rs` merged; new `aipath.rs`, `living_world.rs`, `ped_anim.rs`, `ped_nav.rs`, `roads.rs` and their tests | `lib.rs`: the new modules beside ours (the PR's `xex`, `ocean_pca`, `menu_tables` are main's, left out as in R1) |

Checks: the PR's reference (`reference.sh` with `ORACLE_REFERENCE` at the PR head) gives the same 20 dumps as `2e16697` on the Course (the living world adds, it changes no default physics); `scripts/verify-parity.sh` 20/20 and 20/20; skate-core 1011 of 1012 tests (the known `a_moving_group_8_body…` failure, also on main), skate-sim 277 of 278 (`embedded_static_rwcm_hits_distinct_actor_query_ids`, also on main).

## L1b: movable props (PR #52's props on the Vita)

Upstream renders the props in Bevy (`skate_world` render, `sync_prop_transforms`); ours is new code, and four upstream behaviours are changed (marked `skate_vita (L1b)` in the source).

| Part | What | Origin |
|---|---|---|
| skate-data `prop_package.rs` | `<map>.props` (SKPR): the `.skate` prop package without texture pixels (materials, texture metadata, positions, indices, extensions) | ours |
| skate-sim `skate_world.rs` | prop loaders read through `skate_data::vfs` and prefer `<map>.props`; `prop_template_ranges` (id → template draw range for the renderer) | upstream loaders, vfs ours |
| skate-sim `living_world::dmo_stream` | the DMO streaming census (spawn within 90 m, cull at 100 m, pool 49, every 4 ticks) driven from `Session::step` after the tick | port of PR #52's Bevy system, logic verbatim |
| skate-sim `live.rs` | `Session::prop_poses` / `prop_counts`, `PropDynamics::render_pose` (with the instance scale) | ours |
| skate-core `board_world` | `QueryIndex::refit` (exact: node bounds recomputed bottom-up, results sorted), incremental `TriangleIndex::rebuild` (changed meshes only), `triangles_overlapping` (a triangle range against bounds through the per-mesh hierarchy); the upstream `fingerprint` test compares query results instead of the index structure | ours (M3 index) |
| vita-bake `props`, `prop-stats`; vita-pack `PropRender`, `Kind::Props` | `props.pak`: per world the `.props` package, the template render (`.render`), a slim sidecar `.json` and a slim `living_world/tables.json`; `VITA_BAKE_MOVABLE_PROPS=1` drops the static copies of movable props from park and district renders | ours |
| vita-render `scene.rs`, `shaders/prop.vert.cg` | template meshes drawn per instance with a model matrix, frustum-culled, the world's light and fog; textures uploaded when the props load | ours |
| skate-vita | `props.pak` mounted, the props render handed to the main thread at world load, poses published every tick; feature `stage-profile` prints the prop stages (`STAGES` line) | ours |

Changed upstream behaviour (all props-only: the Course has no props, parity unaffected):

- **Skater push against the prop's triangles** (`PropDynamics::triangle_contacts`), not its contact box: the box of a quarter pipe is a 2 m wall at its lip and a rail's a slab under the bar, so riding up a ramp or beside a rail shoved the prop away. A contact whose face is turned up (normal y > cos 45°) carries the skater and does not push (riding a quarter pipe kept it awake). Test `legacy_push_keeps_bench_awake_with_parked_deck` now expects no push (the deck sits clear of the bench's faces).
- **Props seated on the floor** (`PropDynamics::seat`): the parks place props 2.5 cm above the floor and they sleep where placed, so a ramp's lip was a step of a wheel's radius. Once per stream-in an upright sleeping prop is lowered onto the floor below its box bottom (gap up to 6 cm); the seated pose becomes the spawn pose. Test `a_prop_placed_above_the_floor_is_seated`.
- **Base-plane edges welded to the floor** (`skate_world::floor_base_edges`): the edges on a prop's lowest plane take the floor as their neighbour (no convex bit, the floor normal's cosine) instead of the prop's own bottom face, whose knife-edge held wheels back at a ramp's lip. Test `a_ramp_lip_on_the_floor_does_not_hold_a_wheel_back`.
- **Foot IK sees the props** (`foot_ik_queries::query`): the props' world after the static one. Walking on a prop still uses the static ground otherwise (biped ground query, contact scene); feet sink a little on props.

**Memory and districts (the districts' props: DownTown 786, University 479).** Upstream keeps every prop's collision in the layer (~150,000 triangles in a district: +34 MB steady, +53 MB peak on the Vita, DownTown ran out of memory). Ours:

- `skate_world::PropTemplate`: a prop type's triangles (scale folded), surface tags and edge features (welded within the template; base-plane edges on the floor) once per template range, scale and handedness; instances share them.
- Collision slots: a map prop has triangles only while streamed in. `PropCollisionLayer::rebake_many` takes `LayerPose` (`None` streams out: the triangles parked at `HELD_PARK`, the slot freed for the template); an instance without a slot takes a free one or new triangles (`BoardWorld::append_triangles_batch`, one index rebuild); a rebake to the pose already baked is skipped. Maps load unbaked (`prop_layer_unbaked`); bodiless instances are baked where placed; `build_prop_layer` (tests) bakes every instance. `PropDynamics::prepare_streamed` (each step and at load) gives streamed-in bodies their slot and seat in one batch. Test `streamed_props_share_their_templates_collision_slots`.
- The census's first pass runs at session load (a district's first tick took 1.3 s).
- Result on the Vita: DownTown heap 131-149 MB in use, peak 151 MB (before L1: 137 / 153); University's prop triangles 149k → 1.6k.

**Performance (DownTown, exact: census decisions, skater dumps and final prop poses bit-identical on DownTown and BlackBoxPark scenarios).**

- skate-core `living_world::dmo::DmoStream::step`: scores once per pass and lazily, the live objects in a `BTreeSet` ordered by (`total_cmp` key, id) for the eviction front, the touching groups' members precomputed (upstream rescanned every placement per spawn attempt and per group member): census 7.7-9.2 → 0.5-1.4 ms/tick.
- `living_world::dmo_stream`: the placements built for a fill only (`dmo_placement_count`); `Session::prop_poses` walks the streamed bodies (`streamed_poses`) instead of building and sorting the placements every tick.
- `GamePhysics::stream_props`: a pass's collision takes each instance's last state (the census evicts and respawns the same props with a full pool: six bakes per pass for no change).
- `PropDynamics::row_corrections` / `contact_corrections`: the static triangles whose bounds reach the box (`near_triangles`, padded by the world's broadphase limits), in upstream's order, instead of every triangle of the candidate meshes (~12 ms per awake prop per tick); no solve when no body is awake.
- Push loop: the volumes' bounds once per step and their union as a reject.
- Prop rail queries (`RailSource for PropDynamics`): the bodies with rails in id order (`rail_bodies`), tested in place with the same distance reject, instead of building and sorting every prop's posed rails per query; `rail_poses` uses the same list. Test `prop_rail_queries_match_the_posed_list`.

Measured (Vita, `stage-profile`): BlackBoxPark riding the quarter pipe 15.8-18.3 ms/tick before (prop step 4-7 ms) → 12.5-14.8 ms (prop step 0.9-2.5 ms); DownTown at the spawn: without props 14.4-17.5 ms/tick (A/B, same build, `props.pak` renamed), with props 15.4-17.0 ms in normal play (the prop paths 2-3 ms), more when the district's collision window rebuild (1.8-3 s at ~50k triangles, not prop work) stalls the tick. `scripts/verify-parity.sh` 20/20 and 20/20.

`skate-vita` feature `stage-profile`: `STAGES` (skate-core `profile` scopes, `z_*`) and `SPANS` (the sim's tracing spans; `span_profile.rs` copied from `tools/sim-bench/src/profile.rs`) every 600 ticks.

## L1: district collision windows (M10 streamed collision, made to keep up in DownTown)

Ours (M10 code). At DownTown's spawn (windows of ~50,000 triangles, rebuilt every 8 m, `packs::WINDOW` 60 m / 8 m) a rebuild took 1.8-3 s on the Vita and the tick waited for it 6-15 times a run, with or without props. Phases on the device (`WINDOW_PHASES`, now printed with `stage-profile` too): card reads 0.2-4.7 s, decoding 0.1-0.7 s, index 0.4-1.4 s.

| Part | What |
|---|---|
| skate-core `board_world/triangle_index.rs` | trees hold indices local to their mesh (the mesh's first triangle added at query time); `MeshTree`, a shareable mesh hierarchy; local indices order as the absolute ones, so the trees and results are the same |
| skate-core `board_world.rs` | `triangle_bounds_of` (the per-triangle bounds every world computes), `with_query_metadata_prebuilt`: a world from given triangle bounds and mesh trees (the partition checks kept) |
| skate-sim `collision_window.rs` | a decoded cluster's runs keep their triangle bounds and `MeshTree`; a window copies them instead of recomputing them for every triangle |
| vita-pack `district.rs` | `DistrictFile::reopen` (a second handle sharing the index); `read_range` is a foreground read (`skate_data::io_gate`) |
| skate-vita `packs.rs` | the collision reads on their own handle (they queued behind the tile streaming on one lock); the pack and district verify threads below the window builder (190 < 170; the 257 MB blake3 check starved it) |

Exactness: DownTown with streamed windows (60 m / 8 m, 11 rebuilds) dumps bit-identical to the previous builder; parity 20/20 and 20/20. Device (DownTown spawn, props on): 165 rebuilds, mean read 228 + decode 185 + index 101 ms (later in the session 100-500 ms a rebuild), 7 waits all in the first minutes, ticks 12.5-14.4 ms (16-27 before); the district verify now takes 264 s in the background.

## L1 resync to PR #52 head `618e824` (2026-10-17)

The PR moved 86 commits after L1a's `ca647a3` (living world, traffic, retail prop and car collision, and PR #62's menus folded into the branch). Method as L1a (`git merge-file` per copied file, ours / `ca647a3` / `618e824`, the `madd` transform on both upstream sides): 78 files merged cleanly, 11 resolved by hand, 7 test files merged, 5 new files taken.

| Part | What | Edits |
|---|---|---|
| skate-core | living world (peds, NPC tricks and reactions, traffic follow), grab scene, skitching, input, animation; new `animation/raw.rs`, `input/skater_intent.rs`, `living_world/npc_reactions.rs`; `board_world.rs`: upstream's `QueryScratch` (a query's output and retention buffer outside the world, `query_primitives_in`) | our M3 query body (triangle candidates from the per-mesh trees, volumes packed once, profile counters) kept inside upstream's `query_primitives_in`; the PR #62 menu modules (`crossbar`, `fe_*`, `menus`, `menu_values`, `trick_guide`, `video_calibration`, `camera_track`, `rumble`) left for R2 |
| skate-data | collections (`FieldArray::items`), living world, ped animation, scoring; tests | `collections.rs`: the binary form is `COL3` (it carries `items`; the scoring tables read them; `sim.pak` rebaked); `ice_camera`, `scene_clip`, `trick_guide`, menu tables left for R2 |
| skate-sim | 46 physics / camera / grind / input files; new `physics/world_handle.rs` (the static world behind an `Arc` with its own query scratch, for simulated NPC skaters on other threads), `camera/water.rs` | `GamePhysics.world` is a `WorldHandle` beside our collision `window`; `PropCollisionLayer` keeps our templates and slots and takes upstream's sharing (`WorldHandle`, `Arc` instance and template lists, `share`, `world_handle_mut`) and the templates' retail collision shapes (`PropShape`, `load_dmo_collision` through `vfs`, `build_prop_layer_with`; a shape's native edge codes, no base-plane edits); `network.rs`: `Proxies` takes `actors`, `dynamics_before`, `dynamics_deltas`, `ProxyMark`, `mark`, `truncate`, `capture_dynamics_reactions` (`append`, `append_solid`: multiplayer / Rapier, not copied); `solve.rs`: `prop_query`, our spans (upstream's PC hitch phases and mod hooks left out as in L1a); `frame.rs`: the NPC solve phase (`frame_timing` stand-in `PHASE_SOLVE_NPC`); `capture_context_body` (`skate_net`) not copied; Bevy logging → `tracing` |
| vita-bake | `props`: the sidecars keep `collision` | `props.pak` from the new setup export (`prepared-618`) |

Reference: built from `618e824` (`reference.sh`; the scratch copy's `splash.rs`, a Win32 splash that links user32 / gdi32 / kernel32 even in test builds, replaced by no-ops to link on Linux): the 20 Course dumps equal the previous reference's; the port (mul_add) 20/20 against it, no-fma 20/20 against its baseline. Tests: skate-core 1053 passed (the old known failure fixed upstream), skate-data all, skate-sim 285 of 286 (`embedded_static_rwcm_hits_distinct_actor_query_ids`, as before). Setup export: the PR's `tools/prepare_assets.py` at `618e824` on the user's disc (`prepared-618`; menus and ocean need the XEX tools, not run): retail collision shapes for the props (BlackBoxPark 12/12, DownTown 714/786) and the cars (`vehicles.json` `collision`).

## L1c: traffic (PR #52 `618e824`)

| Part | What | Edits |
|---|---|---|
| skate-sim `dynamics.rs` | the solid boundary of `crates/skate-dynamics/src/solid.rs`: `SolidCollider`, `SolidBody`, `SolidContact`, `SolidBody::contact`, `valid_contact` (verbatim) | `parry3d` 0.30.2 directly (the parry rapier 0.35.3 re-exports) instead of `rapier3d`; a `rapier3d` module gives the copied code its upstream paths (`rapier3d::{prelude, parry}`); the Rapier world (mod bodies, definitions, deformation) not copied. Replaces the uninhabited `SolidBody` stand-in |
| skate-sim `physics/solid_contacts.rs`, `physics/offboard/mod_solid_ground.rs` | upstream's files (parry contacts of the native volumes against a solid; the walking constraint; vehicle edges, probe and classification) replace the empty stand-ins | `skate_dynamics::` → `crate::dynamics::`, Bevy math → glam, the madd transform; the walking-constraint tests build their box solid directly (no Rapier world) |
| skate-sim `physics/network.rs`, `solve.rs`, `skeleton_feedback.rs` | `Proxies::append_solid` (verbatim); the solve's two `solid_contacts::append` calls; `solid.id` | — |
| skate-sim `physics/traffic_car_tests.rs` | the traffic-car tests of `physics/skater_context_tests.rs` and their rig | `skate_dynamics::` → `crate::dynamics::`; the rest of that module needs Bevy, `skate_net` or the peds and stays out |

| skate-sim `living_world/vehicles.rs` | skate-game `living_world/vehicles.rs`: the car data (`parse_vehicle_data`, `CarCollision`, grab splines, grind rails), `car_from_record`, `apply_vehicle_records`, `drive_traffic`, `look_ahead`, `proxy_with`, `apply_vehicle_hits`, `push_vehicle_proxies`, `push_vehicle_grab_splines`, `car_rails`, `grab_object_at`, `traffic_readout` (verbatim) | Bevy removed: a car entity is a `CarEntity` (its `TrafficCar` and `CarMotion`) in `TrafficState::index`, systems are functions, messages a `Vec`; reads through `skate_data::vfs`; not taken: the look (Bevy scene, retail car material), the engine / horn / alarm audio, the mod horn patches (`skate_mods`), peds and simulated NPC skaters in the look-ahead and holders (L1d / L1e) |
| skate-sim `living_world.rs` | skate-game `living_world/mod.rs`: `KindSetting`, the settings' `apply`, `PopulationState`, `load_data`, `step_population`, `report_due`, `readout`; `LivingWorldState` runs them in upstream's system order (`before_physics`: `multiplayer::prepare` with no peers, the car proxies and grab splines; `after_physics`: observers, population, the prop obstacles, the car records, hits, drive) | `LivingWorldSettings` keeps the fields the Vita uses (no mod overrides); skaters and peds off by default until L1d / L1e; `load_data` without the NPC skater data (L1d); the prop obstacles (`PedObstacles`, filled by upstream's peds plugin only with the ped navmesh loaded) updated from the props for the cars without that gate |
| skate-sim `physics/live.rs` | `Session::start_living_world` (opt-in: the oracle corpus runs without it), `set_living_settings`, `car_poses`, `living_counts`; the living world's two calls in `step` | ours |
| skate-sim `physics/network.rs` | `prepare`: the single-player body of skate-game's `multiplayer::prepare` | — |
| skate-sim `physics/traffic_car_tests.rs` | `a_skater_latches_onto_a_traffic_car_rides_and_lets_go` | the log subscriber line dropped (no subscriber crate) |
| skate-vita, vita-render (cars on the Vita) | `living.pak` mounted after `props.pak`; the living world started after each load with the app's settings, the car models handed to the main thread; the cars published with each tick's presentation pair and drawn between their two poses (upstream `present_car_pose`); the skinned car draw (the skater's skinning shader; the wheel joints spun about x) with the retail paint rule (`car.frag.cg`, upstream's documented `vehicle_defaultPS` rule) and the glass blended without depth write (`car_glass.frag.cg`); `enable_game_switches` (upstream `LivingWorldPlugin`: prop grab and skitching always on in the game) | ours; the retail car lighting, normal maps and environment cube not drawn (the skater's lighting) |
| skate-vita `settings.rs`, `app.rs`, skate-ui `crossbar.rs` | the Traffic setting (Off, Low 0.2, Medium 0.4, Retail 1.0; saved, version 6), in the crossbar's OPTIONS menu and the plain Settings screen, applied live (`Session::set_living_settings`); upstream's `KindSetting` density, retail's Free Play traffic scale semantics (the census area's cap x density) | ours; default Medium (the Vita's tick budget); in OPTIONS and the plain Settings screen (the SKATE menu movie shows nine options) |
| vita-bake `living.rs`, `main.rs` | `living.pak`: slim `tables.json` and `vehicles.json`, `roads.bin`, the districts' census grids, the spawnable car models as skinned models (`skinned_model`, split out of `bake_skater`; the glass blended) | ours |

| skate-sim `dynamics.rs` (performance, exact) | `SolidBody::contact`: one contact query with the prediction widened by the step's motion bound (`skin + travel`) instead of upstream's at `skin`; within `skin` it is the same contact, beyond `skin + travel` the sweep cannot hit within the step and is skipped | Vita: the car contacts went from 10 ms to 1.6 ms a tick near traffic; both car tests' per-tick deck hashes unchanged (`fold` in `traffic_car_tests.rs`) |
| skate-sim `dynamics.rs` (Vita deviation, the user's choice 2026-10-17) | `SolidBody::contact`'s sweep is parry's linear `cast_shapes` at both bodies' linear velocities instead of `cast_shapes_nonlinear` (which also turns them at their angular velocities) | 3 vs 46 us a sweep on the desktop, about 1.5 ms each on the Vita, 10-15 of them in a tick brushing a car at speed; only a not-yet-touching volume's predicted hit differs (by its turn within the step); touching contacts unchanged. Car knock test: wipeout still at tick 6 |
| skate-core `living_world/traffic/follow.rs` (performance, exact) | `step`: the occupancy lists and snapshot map, built at the top of every car's turn, are built on first use from the same state (the turn works on a copy of its car, written back at its end) | the Vita spent about 1 ms a tick allocating them for 15 cars; DownTown 20 s traffic: per-tick car pose hash identical to the original `step`; traffic tests 56/56 |
| vita-bake `main.rs` | an opaque material's texture is baked with alpha 255 | the cars' body atlas keeps a mask in alpha, which DXT1 made transparent black |

Check: with no solids the dumps are unchanged (parity 20/20 and 20/20); `a_traffic_car_knocks_the_skater_down_above_the_contact_limit` on DownTown: first wipeout at tick 6, upstream's recorded value; the skitch test: latched at tick 3, 99 ticks skitching. `downtown_traffic_spawns_and_drives` (20 s idle at the DownTown spawn): 23 cars spawned, 10 left, 13 live, 12 moving at 6.2 m/s on average.

## L1d: NPC skaters, replay tier (PR #52 `618e824`)

| Part | What | Edits |
|---|---|---|
| skate-sim `living_world/npc_skaters.rs` | skate-game `living_world/npc_skaters.rs`: NPC data, stance, trick profile, the puppet clip and layer rules (`puppet_clip` .. `sequence_attributes`), `NpcStanceTrack`, `root_rotation`, the proxies (`proxy`, `prop_volumes`, `NpcSkaterPropContact`), the pose (`puppet_pose_in_flags`, `stance_tail`, `sequence_part`, ...), `npc_readout` (verbatim); `apply_records`, `advance`, `track_stance`, `push_proxies` | Bevy removed: an NPC entity is an `NpcEntity` in `NpcState::index`, systems are functions, events a `Vec`; `present_pose` runs on the fixed step from the cursor (upstream: every render frame from the cursor one tick back plus the render fraction) and the renderer blends the last two steps' poses like the player's; not taken: the roster look (the stock skater is drawn, upstream's fallback without the roster), the blended fade materials (the Vita's renderer fades), audio, the simulated tier (`npc_sim`), the client mirror, the backwards log; `native_animation_style` from `custom_models.rs` (verbatim) |
| skate-sim `living_world/npc_avoid.rs` | skate-game `living_world/npc_avoid.rs`: the NPC obstacle avoider (verbatim per-NPC body) | cars from the traffic state, props from their obstacle boxes, no peds yet (L1e), single player |
| skate-sim `living_world.rs` | upstream `load_data`'s skater part (`skater_profiles.json`, `skater_paths/<District>.bin`, `npc_voices`, `npc_records`), the skater settings (fade, line chain, tricks, avoider, prop contact; the mod override maps kept empty), the skater world in the census; the NPC steps in `after_physics` (`apply_records`, `avoid`, `advance`, `track_stance`, the pose) and their proxies in `before_physics` | the inline `npc_skaters` stand-in module replaced by the file |
| skate-vita, vita-render, skate-ui | the NPC poses published with each tick, a palette each from the player's binding, the skater mesh drawn per NPC (culled as a 2 m sphere; fading NPCs blended, `skin_fade.frag.cg`); the AI Skaters setting (On / Off, settings v7, OPTIONS / plain Settings); the plain menu's rows close up to stay above the hint line | ours |
| skate-sim `npc_skaters.rs` (performance, exact) | `stance_and_pose`: upstream's `track_stance` and `present_pose` share one build of the layers (both build them from the cursor at sub-frame 0 here); `npc_puppet_layers_cached`: each phase's resolved clip remembered per NPC (`puppet_layer_clip` is a function of fixed inputs); the stance step's clip lengths and attributes read once per clip | NPC step 0.046 → 0.028 ms a tick on the desktop (Vita: 2.9 ms before); DownTown 20 s NPC pose and stance hash identical |
| vita-bake `living.rs` | `living.pak` carries `skater_profiles.json` and the districts' `skater_paths` | — |

Check: `downtown_npc_skaters_ride_and_pose` (20 s idle at the DownTown spawn): 3 NPC skaters riding (retail's desired count), all posed; 760 lines, 47,988 nodes, loaded in 126 ms; NPC cost on the desktop 0.045 ms a tick. Parity 20/20 and 20/20.

## L1e: pedestrians, stage 1 (body tier; PR #52 `618e824`)

| Part | What | Edits |
|---|---|---|
| skate-sim `living_world/peds.rs` | skate-game `living_world/peds.rs`: `PedData` (load, navmesh, playable set), `PedLooks`, `Pedestrian`, `PedNavSettings`, the obstacle inputs, `PedBody`, `PedEvent`, the skater / ped contact rules (`skater_hit`, `ped_hit`), `ground`, `PedMind` (verbatim), the pose helpers (`reference_globals`, `ped_bone_basis`, `ped_globals`, `ped_draw_alpha`, `lod_for`), `advance_peds`' step loop (verbatim); `apply_ped_records`, `release_rejected`, `update_ped_obstacles` | Bevy removed: a ped entity is a `PedEntity` in `PedState::index`; data through `skate_data::vfs`; `present_ped_pose` runs on the fixed step for the peds in view (opacity above 0) and the renderer blends the last two steps; not taken in stage 1: the behaviour runtime (`think_peds`; `PedMind` stays at its default, upstream's wandering ped), hand props (two stand-ins with the default values where `advance_peds` reads them), audio, the still / floating / blocked diagnostics |
| skate-sim `living_world/ped_body.rs`, `vehicle_contacts.rs` | peds as solids in the skater solve (`part_proxy`, `bone_world`, `push_ped_proxies`); cars pushing peds (`car_box`, `resolve`, `ped_vehicle_contacts`) | over the living world's ped and traffic state; the body uses the present step's pose when the ped has one |
| skate-sim `living_world.rs`, `vehicles.rs`, `npc_avoid.rs` | the ped steps in upstream's order (records, rejected, obstacles, advance; car contacts after peds and cars; ped bodies before the solve); the peds in the cars' look-ahead and the NPC avoider (verbatim blocks); ped settings (fade, obstacles, car contacts, body) | the prop obstacles now follow `update_ped_obstacles` (navmesh gate), shared with the cars as upstream |
| vita-bake `living.rs`, `main.rs` | `living.pak`: the ped tables, `navmesh.bin`, `PedestrianSkeletonPres.abin`, every ped model (`skinned_model_nodes`: LOD0 and LOD1 in one model, `LOD1:` / `TINT:` material names, textures shared); glTF `extras` read for the retail material type | ours |
| skate-vita, vita-render, skate-ui | ped models uploaded, bound to the ped rig per model (`PedBinding`: joints by name, the followers, identity basis), drawn per LOD with the retail tint rule and the fade (`ped.frag.cg`); the skin palette at 40 joints (peds have 39); the Pedestrians setting (Off / Low / Medium / Retail, default Low; settings v8) in a WORLD crossbar menu with Traffic and AI Skaters | ours |

Memory (the Vita ran out of heap with stage 1 as first ported: upstream decodes every ped clip at load, 38 MB, and keeps the navmesh records beside the mesh): `ClipCache` decodes a clip with the same `PedBank::clip` the first time a ped needs it and drops the clips not asked for in 2 s once 8 MB are held (they decode again to the same frames); the navmesh records are not kept (only a mod's rule change reads them); the ped data loads only while peds are on. DownTown 20 s at retail density: per-tick ped position, heading and pose hash identical to the decode-everything version, decoded clips at most 7.9 MB; ped data 14 MB and navmesh 11.7 MB on the desktop (43.5 and 17.1 before). The Vita's `HEAP` line also counts the small blocks now (`small=`). Device (DownTown, Medium traffic, 3 NPC skaters, Low peds): the heap reached about 260 MB of 304 (fragmented) during the first minute's streaming and a 1 MB block failed; ticks 26 ms. The user's decision (2026-10-17): peds opt-in, Pedestrians Off by default on the Vita (settings v9 resets v8's Low); the peds' classes in their own `ped_tables.json` (every living-world loader parses its tables whole); clip budget 6 MB (ped hash unchanged).

Check: `downtown_peds_walk_and_pose` (20 s idle at the DownTown spawn, retail density): 15 peds on the navmesh, 11 in view and posed, 364 m walked; desktop cost 0.07 ms a tick. Parity 20/20 and 20/20.

## L1e: pedestrians, stage 2a (behaviour runtime; PR #52 `618e824`)

| Part | What | Edits |
|---|---|---|
| skate-sim `living_world/ped_graph.rs`, `ped_mood.rs` | skate-game files verbatim: the ped AI graph on the shared graph runtime (`PedGraph`, operations parsed into `PedOp`); the mood, chase, takedown, sight, sit, starting hand prop, conversation and reaction-set tables | none |
| skate-sim `living_world/ped_plugins.rs` | skate-game file: plugin classes, descriptors, `plugin_odds`, the placed waypoint groups, the map's hotpoint props | reads through `skate_data::vfs`; the peds' classes from `ped_tables.json` (fallback `tables.json`) |
| skate-sim `living_world/ped_hand_props.rs` | the hand prop records and idle-action usages (`HandPropRecord`, `HandPropData`) verbatim | glam instead of Bevy's prelude, `vfs` reads; `sync_hand_props` (ours, stage 2a): every request takes upstream's "no model" path (the ped holds nothing); the held object, its release as a prop body and the proxies come with stage 2b |
| skate-sim `living_world/peds.rs` | `think_peds` verbatim (perception, mood posts and reactions, the AI graph and the plugin graphs on the brain, plugin props and offers, conversations, chase groups and intercept, flee, RunFromHonker, takedowns, speech state), `PedPluginProps`, `PedConversations`, `PedChaseGroups`, `SkaterTakedownRequest`, `plugin_controller_for`, `apply_skater_takedowns`; `PedData`'s behaviour fields and the behaviour part of `load_ped_data` | Bevy removed: the query is the ped index (id order), messages are `PedState` vectors (the ped events read through a cursor, as upstream's message reader), `Local`s are `ThinkLocals`; no speech or tazer sound (no ped audio on the Vita), no still-ped reports, no client role |
| skate-sim `living_world/vehicles.rs` | `TrafficEvent::HonkedAt` sent where upstream sends it (after the car's pose) | the horn sound itself is not ours |
| skate-sim `living_world.rs` | the chain in upstream's order: records, rejected, obstacles, `think_peds`, `sync_hand_props`, `apply_skater_takedowns`, `advance_peds`; `PedBrainSettings` (retail defaults) | the skater's wiping-out bit from its processed input (upstream `gather_observers`) |
| vita-bake `living.rs` | `ped_tables.json` with the behaviour classes; the compiled ped graphs and plugin descriptors (`.stategraph`) under their stock paths; `waypoints.json`, `hand_props.json` | ours |

Check: `downtown_peds_walk_and_pose` (20 s idle at the DownTown spawn): 15 peds, at the end 8 in plugins (seats, bins, conversations), 4 wandering, 2 starting a conversation, 1 greeting; 2 conversations; deterministic (PED_HASH 507ae464bfaea8c2 twice); `think_peds` 0.15 ms a tick on the desktop. TRAFFIC_HASH unchanged.

## L1 resync to PR #52 head `fad5aae` (2026-10-19)

The PR moved 80 commits after `618e824` (living world fixes, the Challenge Map, the Steam launcher, Better Water). Method as before (`git merge-file` per copied file, ours / `618e824` / `fad5aae`, the `madd` transform on both upstream sides): 68 files merged cleanly, the rest resolved by hand; the five living-world files ported without Bevy (`peds.rs`, `ped_body.rs`, `ped_hand_props.rs`, `vehicles.rs`, `npc_skaters.rs`) were merged the same way and their Bevy-side blocks ported by hand.

| Part | What | Edits |
|---|---|---|
| skate-core | living world: peds (brain, mood store evicting by priority, chase and the new `peds/chase_alert.rs`, conversations that passers-by join through the offer scan, plugins with the seats-in-water rule, nav, wander), NPC skaters (`ai_record`, `ai_signals`, `controller_b`, `npc_tricks`), population, replay; `dmo.rs` (`step_kept`: a kept prop scores like a keep placement), `board_world.rs` (`set_rejection_flags`), skeleton body collision feedback and update, grab scene, move object | `dmo.rs`: upstream's live score inside our memoized eviction queue (a placement's live and candidate scores cached apart, compared as upstream's `front` and `best`) |
| skate-sim physics | on foot: props are walker step geometry (`BipedWorld`: map and prop world), the prop collision types (heavy 12 / light 14 / held 13) the walker filters, ped part contacts on foot; grab slots, carry stick sides and turn ease, the skitch grab, the bail clamp on props, kept props near the player, `moved_ids`; the solve's ped part velocities after the solve (`Proxies::ped_after`, `SkaterRuntime::{ped_hits, ped_after}`) | `skate_world.rs`: `set_collision_type` over our template slots (an instance that takes a slot or new triangles has its type written again, `forget_collision_type`; appended slots already have meshes of their own, upstream's `portable_world` splits); `physics.rs`: `biped_world` beside our collision window; `grab_view` (a PC gizmo viewer) a stand-in with `logging()` off; Bevy log macros → `tracing` |
| skate-sim living world | `think_peds` (the seat push gate as a step, seats in water, conversation offers for founders and passers-by, the plugin graph's End on leaving, a held sit avoid, the approach route dropped with the move, tazer clips, refusals for conversation areas, a lost prop's waypoint released, the map-change reset); `advance_peds` (tazer clips; the local skater's ped reaction from the solve's contact with the ped body, the torso's speed after the solve); `ped_body.rs` (retail part material, no friction; capsule inertia, the parts turn in the solve; proxy ids from the ped serial, `proxy_serial`; the bodies stay through a reaction; `reaction_part_speed`); `ped_hand_props.rs` (the record rotation as Rz Ry Rx, the attach locator from `hand_props.json` `attach`, the tazer's clip states); `ped_mood.rs` / `ped_plugins.rs` / `ped_hand_props.rs` read one parsed tables document; `vehicles.rs` (a car drawn one tick behind its current pose, `drawn_prev`); the census keeps moved props (`step_kept`, `moved_ids`); `PedBrainSettings::plugins` | our loader reads the tables once through `skate_data::vfs` (`PedData::read_tables`, `ped_tables.json` first) and passes the parsed document to every reader; `CarPose` publishes the drawn pair; the map-change resets of `sync_hand_props` and `PopulationState::install` (`continue_serials_from`) are not needed (the Vita builds a new living world for each world it loads) |

| Not taken (and why) | Upstream files |
|---|---|
| The Challenge Map and the retail menu changes (R2) | `skate-core/src/challenge_map.rs`, `menus.rs`, `skate-data/src/challenge_map.rs`, `menu_tables.rs`, `skate-game/src/challenge_map*.rs`, `retail_menu*.rs`, `crossbar_host.rs`, `tools/prepare_menu_movies.py` |
| The HUD's central message (ZAP!, Tazed!, BAM!) and the chase alerts over peds: presentation over the PC HUD; the chase messages' choice is in skate-core (`chase_message`) for later | `skate-game/src/hud_central.rs`, `living_world/ped_alerts.rs`, `peds.rs` `post_chase_messages`, `tools/prepare_chase_arrows.py` |
| Loading behind the PC loading screen (the Vita loads the living world with the world) | `living_world/preload.rs`, `mod.rs` early loads, `peds.rs` `early_load_ped_data` |
| NPC skater speech and the skater-bump lines (no NPC audio on the Vita), the ambience read-ahead at map load | `skate-audio/src/player/contacts.rs`, `state.rs`, `world/skater_speech.rs`, `world/skaters.rs`, `skate-game/src/game_audio/*` |
| The simulated NPC tier (not ported), NPC log lines and the roster look | `living_world/npc_sim.rs`, `npc_skaters.rs` |
| PC host: launcher, Steam launcher, setup, SDK docs, mods, Better Water, XInput rumble, trace-all switches and timing diagnostics, the grab visualizer, the APT runtime (`skate-ui` keeps its own) | `app.rs`, `main.rs`, `setup.rs`, `tools/steam-launcher/`, `sdk/`, `skate-mods/`, `modding/`, `water_*.rs`, `input/platform.rs`, `trace_all.rs`, `system_timing.rs`, `physics/grab_view.rs`, `living_world/opt_ins.rs`, `apt_*.rs` |

Reference: built from `fad5aae` (`reference.sh`; in the scratch copy `splash.rs` and `setup.rs` `local_stamp`, which link Windows libraries even in test builds, replaced by no-ops): 19 of the 20 Course dumps equal `618e824`'s (`04_kickflip` differs from tick 1701 upstream); the port (mul_add) 20/20 against it, no-fma 20/20 against its baseline; Fast physics (25 iterations) 20/20 against the reference and its baseline. Tests: skate-core 1074 passed, skate-sim 307 of 308 (`embedded_static_rwcm_hits_distinct_actor_query_ids`, as before). DownTown (20 s idle at the spawn): traffic 13 cars, 12 moving at 6.2 m/s; the skitch test latched at tick 3, 99 ticks skitching; the car knock's first wipeout at tick 6 (both unchanged); 3 NPC skaters posed; 15 peds (4 in plugins, 6 starting conversations, 2 conversations), deterministic (PED_HASH 3c87b0e441ed4c93 twice).

**Performance after the resync (exact).** On the Vita, DownTown's tick went from 16-18 ms to 26-44 ms after this resync. Most of it came from upstream's grab-slot fix (every streamed-in prop is in the grab scene now; before it, ids of 2^24 and up were left out, 2 of DownTown's 786 props): the grab scene was rebuilt from every prop twice a tick, each spline's geometry allocated again and every record checked again (3-17 ms on the Vita).

| Change | Files | Check |
|---|---|---|
| A body's grab-scene splines built once (`set_grab_splines`; the keys, scaled points and approach depend only on the grab slot, the axis scale and the splines) | skate-sim `physics/prop_dynamics.rs` (`grab_scene_splines`) | carry, skitch and car-knock tests unchanged |
| `set_props` / `set_cars` replace their provider's objects in place and check only the new ones, with the same checks in the same order; a spline the registry already held under the same object id (the same `Arc` geometry, descriptor, `word_272` and assembly identities) only needs its frame and object vector finite | skate-sim `physics/offboard/grab_scene.rs` (`replace`, `check`) | as above |
| The collision-type pass runs only when a type can have changed (the held prop, the bodies or their tuning: `collision_type_epoch`; a slot taken or an instance added: `collision_types_stale`); upstream walked every body every tick | skate-sim `physics.rs`, `prop_dynamics.rs`, `skate_world.rs` | DownTown ped, NPC, traffic, skitch and knock hashes unchanged |
| The census asks `PropDynamics::is_moved` for the ids it scores instead of building the moved set over every body each pass | skate-sim `living_world.rs` | as above |

Vita (DownTown, Low traffic and peds, NPC skaters, on foot and on board): grab scene 0.3-0.9 ms a tick (was 2.6-17), tick 19-24 ms (before the last two rows; they took 0.6 and 0.27 ms). The rest of the difference to before the resync is retail behaviour taken with it: ped body parts that turn in the solve (+1 ms), on-foot queries that see the props (+0.5-1 ms).

Known upstream issue (`fad5aae`): with prop grab on (the game's mode), carrying newspaper box 2198011218 by its authored grab records sinks it below the floor, in upstream's engine too (`downtown_dragged_props_rest_on_the_floor` with `set_prop_grab_enabled(true)`); the test runs with the switch off, as upstream's.

## DownTown performance (exact, 2026-10-20)

Every change here keeps every simulated and drawn value: `living_world::perf_bench::downtown_perf_bench` (3000 ticks of DownTown as the Vita plays it: Fast physics, Low traffic and peds, NPC skaters, on foot and on the board; `--features stage-profile,oracle`) hashes every tick's skater dump and every drawn pose (skater, cars, NPC skaters, peds, hand props, props) and gives `1c5bcc5f282bfa7d` before and after each one; the ped, traffic, NPC, skitch and car-knock hashes are unchanged and parity is 20/20 and 20/20. Most of the cost was memory traffic the Vita's caches do not hide: loops over all 786 prop bodies (large records) for the ~50 streamed in, and allocations per query.

| Change | Files |
|---|---|
| `PropDynamics::live`: the streamed-in bodies' indices (ascending), kept by `set_dormant`, `spawn_body`, `remove_body`; the step (stream-in, upright, push, awake list), the contact pass, the grab objects, the streamed poses, the nearest body and the obstacle boxes walk it instead of skipping dormant bodies one by one; `live_rail_bodies` the same for the rail queries | skate-sim `physics/prop_dynamics.rs` |
| `dmo_placement_count` is a count kept at load (the census asked every tick and counted every body) | skate-sim `physics/prop_dynamics.rs` |
| `think_peds`: the ped seats follow their props only when a prop's pose can have changed (`PropDynamics::pose_epoch`, bumped by every pose write: integration, teleport, placement, seating, tuning, bodies added or removed) or a prop is settling (the pass wrote back the same seats for every one of DownTown's 887 plugin props each tick); the streamed-out test per id (`is_dormant`) instead of a set of every dormant body | skate-sim `living_world/peds.rs`, `physics/prop_dynamics.rs` |
| The grab scene's props are rebuilt only when their inputs changed (`PropDynamics::grab_signature`: each grabbable body's grab slot, frame, velocities, position and inertia as bits, and the splines' generation) | skate-sim `physics.rs`, `physics/prop_dynamics.rs` |
| World queries: `QueryIndex::query_into` (the traversal stack an array, the result into a caller's list), the candidate meshes from a per-thread scratch list (`with_candidate_meshes`, a nested query gets its own) and `candidate_mesh_indices_extend` for the walker's ground queries; the same indices in the same order | skate-core `physics/board_world.rs`, `board_world/{broadphase,query_index}.rs`; skate-sim `physics/offboard/ground_query/world.rs` |
| Solid contacts: the skater's volume shapes built on the stack (the same parry shapes `SharedShape` builds) and every shape's bounds once per call (`ShapeSphere`, `SolidBody::contact_near`; `contact` is `contact_near` over the bounds it computed) instead of per pair | skate-sim `dynamics.rs`, `physics/solid_contacts.rs` |

Tools: the bench above (it writes its pads as a scenario with `BENCH_INPUT_OUT`, and prints the stage spans with `BENCH_SPANS=1` through sim-bench's subscriber); `scripts/vita-render-bench.py --park DownTown --features stage-profile` plays such a scenario on the Vita with the living world and the saved settings (`autoplay.rs`: districts start the living world; their dump is not kept) and prints the stage totals.

## R2a: retail menus 2, data side (PR #52 `fad5aae`)

| Part | What | Edits |
|---|---|---|
| skate-core `crossbar.rs`, `fe_blur.rs`, `fe_fade.rs`, `fe_input.rs`, `fe_popup.rs`, `fe_stack.rs`, `menu_values.rs`, `menus.rs`, `menus_tests.rs`, `video_calibration.rs` | the retail front end's pure parts: the menu registry and its value rules, the crossbar model, the screen stack, pad input, popups, fades, the pause blur's parameters, Video Calibration | the `madd` transform (`menu_values.rs`); `rumble.rs` (no rumble on the Vita), `trick_guide.rs` and `camera_track.rs` (the Trick Guide, a later step) not taken |
| skate-data `menu_tables.rs` | the menu tables' records, their JSON form and `to_menu_data` | the data side only: `extract`, `json_from_xex` and the table locators are not copied (they unpack the executable with upstream's `xex` module, which holds the retail key; this repo holds no part of it); a data test reads the user's extracted tables |
| `tools/menu-tables` (ours) | writes `menu-tables.json` from the user's own `default.xex` with the reference checkout's `skate_data::menu_tables::json_from_xex`, built from that checkout (its own workspace, a path dependency on `../skate-3-rust-engine`, the lock at `fad5aae`): upstream setup's `skate3rust --extract-menu-tables` | — |
| vita-bake `ui.rs` | `ui.pak` carries the menu movie set (`private/menu-movies`, without the Challenge Map's world map images) and `private/menu-tables.json` | ours |

User's disc: 47 pause items, 35 settings rows, 13 settings screens, 8 mode menus, 70 FE screens, 8 Trick Guide categories; the movie set is 35 movies (`ui.pak` 18.7 -> 31.6 MB).

## R2b: retail menus 2, the front end on the Vita (PR #52 `fad5aae`)

| Part | What | Edits |
|---|---|---|
| skate-ui `fe/` (`apt_display`, `apt_imports`, `apt_movie`, `apt_scene`, `apt_stage`, `apt_text`, `apt_vm`, `fe_language`, `crossbar_host`, `settings_host`, `popup_host`, `image_renderer_host`) | upstream skate-game's APT runtime and screen hosts, beside this crate's older runtime | `crate::X` -> `crate::fe::X`; no Bevy; mods (`PopupMods`) not taken; stand-ins for the Trick Guide, Challenge Map and prompt-glyph hosts. Memory (exact): one shared `SharedText` (language and fonts, no fonts JSON tree kept), `Font.glyphs` shared; a movie's characters, actions and display states shared by its clones (`Arc`, copy on write at the link / createTextField / setTextFormat writes), display states kept every 8 frames and the frames between replayed. Speed (exact, frame-by-frame draw hash unchanged): object field names interned (`Name`), `Vm::set` in place; clips in a vector by id (`Instances`); `seek` keeps the last frame's list per clip (`cursor`), updates the children map and placements in place, and a settled clip's frame without controls only writes its children's names again (`settled`, cleared by attachMovie / createTextField / removeMovieClip); the enterFrame pass walks the clips once (`born`); the unresolved-import set computed once; `create` reads the character without copying it; function bodies, functions and their constant pools shared, register banks reused. `fe::profile` (feature `fe-profile`): phase timers |
| skate-ui `fe/menu_stage.rs`, `retail_menus.rs`, `retail_menu_movies.rs` | `retail_menu_stage.rs` `setup` / `update` / the draw list without Bevy: the pause menu, Game Settings, popups, Video Calibration | the Trick Guide and the Challenge Map not taken yet; `PAUSE_ROOTS` (the lean set: `read_lean`); FE sound names from `private/menu-sounds.json` (or the manifest's `frontend` field only); no keyboard, no env switches; a stage error stops the front end (the game drops it) |
| skate-vita `fe_menus.rs`, `app.rs` | device test: loads after the other UI loaders, Triangle on the pause menu opens it (waits with a note while it loads); the world behind the pause menu is captured once and drawn as an image (`vita_render::read_rgba`, `Apt::draw_screen`) | ours |
| vita-bake `ui.rs` | `private/menu-sounds.json` (the fe sound names) in `ui.pak` | ours |
| `tools/prepare_menu_screens.py` | the reference's `prepare_menu_movies` with the Vita's extra roots (HUD meters, replay screens) | ours |

DownTown on the Vita, new pause menu open: update 30 -> 4.1 ms, the pause screen 38-45 -> 58-60 fps; the front end's memory on the desktop 49 -> 17.6 MB.

## R2c: the retail front end is the Vita's main and pause menu

| Part | What | Edits |
|---|---|---|
| skate-core `crossbar.rs` | A on a sub-option row reports `SelectSubOption { tab, row, sub }` | ours (NOT RETAIL YET: retail's sub-option select cases, sub_8261BC30 by kind, are not decoded) |
| skate-ui `fe/menu_stage.rs` | `boot_with` (the host edits the menu data, sub-option lists and settings screens before the registry), `Frame::sub_options`, `close`, `set_sub_options`, `closable` (a menu Back and Start do not close) | ours |
| skate-vita `vita_menus.rs` (ours) | the Vita's layout of retail's free skate menu (`FreePlay`): Respawn, Parks / Districts / Training (sub-option lists: the column holds six rows), Main menu, Quit, Replay Editor (instant and saved replays), On Screen Help, Controls, Stick calibration, Game Settings; the career, online, Challenge Map, Trick Guide, music and extras items leave it. A `VitaMain` mode of the same crossbar is the main menu. Game Settings: retail's Difficulty and effects volume drive the Vita's; three screens for the Vita's own settings (controls, world, system); retail rows without a Vita equivalent stay greyed | ours |
| skate-vita `app.rs`, `fe_menus.rs` | the front end opens on the main and pause screens (the plain menus without it); the loading screen at startup (pic0.png and a turning circle) until the world and every UI loader are ready, then straight into the game; the same screen while a world loads; the world behind the main menu is frozen too | ours; the M9 crossbar (`crossbar_ui.rs`, `handle_crossbar`, `crossbar_menus`) removed |

## R2d: the Trick Guide (list) and the menus' button prompts

| Part | What | Edits |
|---|---|---|
| skate-core `trick_guide.rs` | the Trick Guide screen's model: three-level list, picker callbacks, slots, stance remap | verbatim |
| skate-data `trick_guide.rs` | the guide from the skater collections and the menu tables | `Interned` field data (`as_str`); ours: `to_json` / `from_json` (vita-bake writes `private/trick-guide.json` into ui.pak; the Vita does not load the collections a second time) |
| skate-ui `fe/trick_guide_host.rs` | FETrickTutorial and the picker natives | `crate::fe`; the mods' layers (`TrickGuideMods`) not taken |
| skate-ui `fe/menu_stage.rs` | upstream's Trick Guide flow (FE 14: open on black, fade-in count, Back up / close on black, queued screen states); `PAUSE_ROOTS` adds `tricks/trickguide`; button prompts are reported (`prompts`) instead of dropped | the 3D demo scene not yet (R2d step 2); the stance is the default (regular) |
| skate-vita `fe_menus.rs`, `app.rs`, `vita_menus.rs` | Learn > Trick Guide in both menus; the prompts drawn as the Vita's controller glyphs (the replay screens' icons and plates) | ours |
| vita-bake `ui.rs` | `private/trick-guide.json`; the M9 `core_menu` screen is no longer packed | ours |

## R2d step 2: the Trick Guide's 3D demo

| Part | What | Edits |
|---|---|---|
| skate-core `camera_track.rs`, skate-data `ice_camera.rs`, `scene_clip.rs` | the ViewScene camera tracks (`ice_000.bin`) and the one-clip scene banks (`trickguide/<name>1.abin`) | verbatim |
| skate-vita `trick_demo.rs` | skate-game `trick_guide_scene.rs` without Bevy: the highlighted entry's clip after the 60 ms settle, the clip's bones as a simulation snapshot (the skater's binding skins it), the camera from the track fitted to the clip (`place`, dutch roll, lens) or the side view | the set stays at the origin and the skater is posed in its space (upstream parents the set to the player root: the same picture); the set's sky, sun and fog not drawn; a clip that fails is not read again while highlighted |
| vita-render `scene.rs` | a demo slot (`load_demo`, `draw_demo`: the set and the skater only); the park's buffer setup shared (`park_gpu`, `delete_park`) | ours |
| vita-bake `map.rs` (`trickguide`) | `trickguide.pak` and its `.idx`: the set as a map pack, the camera tracks, the 312 clips (29 MB, read from the card one at a time) | ours |
| skate-vita `app.rs`, skate-ui `menu_stage.rs` | the demo replaces the frozen world while the guide is open (`trick_guide_demo`); the pack is mounted during the loading screen | ours |

## R2e: the Challenge Map

| Part | What | Edits |
|---|---|---|
| skate-core `challenge_map.rs` | the map screen's model (tree, tabs, back, picker, markers) | verbatim |
| skate-data `challenge_map.rs` | the tree, pictures and markers from the collections | `Interned` field data; ours: `Baked` (`bake`: skate-game `retail_menus::challenge_map` with the teleports of `teleports.json`; `to_json` / `from_json`: vita-bake writes `private/challenge-map.json` into ui.pak) |
| skate-ui `fe/challenge_map_host.rs` | the map screen's natives | `crate::fe` |
| skate-ui `fe/menu_stage.rs` | upstream's FE 17 flow (open on the `progression` root, B / tab keys, close at the root, the marker quads, a picked location through the registry: `teleport:<key>` closes the menus and is reported); `register_teleports` (only the locations whose world the host has), `teleport` | `PAUSE_ROOTS` adds `map/challengemap` |
| skate-sim `live.rs` | `Session::teleport` (`travel_to` a locator) | ours |
| skate-vita `app.rs`, `lab.rs`, `fe_menus.rs`, `vita_menus.rs` | Single Player > Challenge Map in both menus; a location teleports here or loads its world first (the request waits for the load); named images (world maps, marker icons) upload on first draw and go when the menus close | ours |
| vita-bake `ui.rs` | `private/challenge-map.json`; the world map images (14 MB) stay in ui.pak on the card | ours |

## Resync to PR #52 head `b110bab`, step 1: simulation and living world (2026-10-21)

The PR moved 36 commits after `fad5aae` (ped fixes, ped body A, skate.Park layouts, the Challenge Map's unlocks and skate.Park folder, Instant Replay, DLC). Method as before (`git merge-file` per copied file, ours / `fad5aae` / `b110bab`, the `madd` transform on both upstream sides): 40 files merged cleanly, 17 resolved by hand (upstream's Bevy systems kept out; their logic ported into our Bevy-free functions). The front-end runtime and Instant Replay are step 2.

| Part | What | Edits |
|---|---|---|
| skate-core | living world: the stored contact reaction during a takedown attempt (b326), knockdown re-hits (b372), recovery intervals, obstacle snap-out, chase reachability (`reach_failed`, `apply_reach_report`), wander re-path to the same target, NPC flip latch, `controller_b` start snap radius; new `living_world/ai_push.rs` (used by upstream's simulated NPC tier only); wipeout side-on mid-trick factor (b448); grab-scene registry without the O(n²) id scan (b334) | `ai_push.rs` with `madd` |
| skate-data | `challenge_map.rs` (the World field filter, `LocationUnlocks`, the skate.Park folder, leaves sorted by label text, b447-b458), `ped_anim.rs` (recovery intervals, ground restart times), `skate_map.rs` (declared-size check) | `bake` takes `LocationUnlocks` and sorts by the `label_key` / `name` of `teleports.json`; the DLC rows (`Collections::merge_dlc`) not taken |
| skate-sim physics | ped body A in the prop step (`ped_prop_volumes`, `actor_push_mass`), the trajectory selector reset after placement (b310), `Proxies::clone_from` reusing buffers (b333), the wipeout reasons' ped force, Better Object Mover (generated grab splines; off) | `prop_dynamics.rs`: our grab-scene spline cache and epochs kept, rebuilt when Better Object Mover generates splines (no Vita setting for it yet, upstream's toggle is a PC overlay system) |
| skate-sim park layouts | new `park_layout.rs`: a world row's skate.Park layout (`attach`, `layout_of`), its pieces' posed collision appended to the static world and their rails to the rail provider (`with_pieces`); `skate_world.rs` `posed_collision`, `prop_files`, the sidecar loaders by path | Bevy-free: no `ParkPiece` entities or draw inputs (`load_draws`); files through `skate_data::vfs`, a layout's package may be a `prop_package`; `posed_collision` returns the ranges only (our prop layer is built by `prop_layer_unbaked`); not with a collision window (streamed district). Nothing on the Vita attaches a layout yet and vita-bake does not bake `private/park-layouts`, so the parks stay empty for now |
| skate-sim living world | `peds.rs` (the deferred reaction played in `advance_peds`, contacts during an attempt stored, knocked-down re-hits, a plugin / taunt clip interrupted by a hit (b371), walking out of a prop footprint, slides applied however short (b311 / b331), stuck peds re-path, the render ground probe at 1.6 m with a ceiling-limited retry (b359), seat carry (b219), conversation areas kept until emptied (b348), mood log limiter, intercept destination and the reach check every 10 updates); `ped_body.rs` (body A, b342) | ported into our functions; `ped_body.rs` body A from `peds.index`, sorted by id as upstream |

| Not taken (and why) | Upstream files |
|---|---|
| Instant Replay and its recorder hooks (`replay::retire`, `keep_model`, `world_live`): step 2, compared first with our replay editor | `skate-core/src/replay_buffer*`, `replay_edit*`, `skate-game/src/replay/*`, `replay_menu_host.rs` |
| DLC packs (rows, maps, unlock files) | `collections.rs` `merge_dlc`, `tools/asset_pipeline/dlc.py`, `stfs.py` |
| Extras / cheats (the zombie cheat), offline profile, text entry and viewer, licenses screen | `cheats.rs`, `extras.rs`, `offline_profile.rs`, `text_entry.rs`, `text_viewer.rs`, `*_host.rs` |
| The teleporter prompt (D-pad Up) | `teleporters.rs`, `controllers.rs` `dpad_up_pressed` |
| The simulated NPC tier (not ported) and its logs | `npc_sim.rs`, `npc_skaters.rs` `log_backwards` |
| Ped diagnostics (`PED_BLOCKED` blocker names, `PED_FLOATING`), the despawn distance log | `peds.rs` |

Reference: built from `b110bab` (`reference.sh`; in the scratch copy the `#[link(name = "kernel32" / "user32" / "gdi32")]` attributes removed and the 16 Win32 functions the test binary then lacks defined as no-op stubs, `win32_stubs.rs`): its 20 Course dumps are bit-identical to `fad5aae`'s, so `oracle/ref` is unchanged; the port (mul_add) 20/20, no-fma 20/20 against its baseline. Tests: skate-core 1144 passed, skate-data passed, skate-sim 316 of 317 (`embedded_static_rwcm_hits_distinct_actor_query_ids`, as before). DownTown perf bench: `PERF_HASH 53abc53d9efa40c7` (was `1c5bcc5f282bfa7d`: the ped behaviour changed upstream), the same timings. Vita: DownTown peds checked by the user.

## Resync to PR #52 head `b110bab`, step 2a: the world in instant replays, front-end runtime fixes (2026-10-22)

| Part | What | Edits |
|---|---|---|
| skate-core `replay_buffer.rs` (+ tests) | the instant replay recording of every drawn actor: one key track per actor id, local joint rotations as i16 quaternions, a key only when the quantised pose changed, retail's 5400-frame window, a byte budget | verbatim |
| skate-vita `world_replay.rs` | upstream `replay/world.rs` without Bevy: the sim thread records the skater, NPC skaters, peds, traffic cars (the wheel angle as the one joint's rotation), streamed-in props and released hand props after each tick (outside the shared lock); a replay draws them from the recording at its time, at full opacity and LOD 0 | ours: the byte budget is 24 MB (upstream 128 MB); bones arrive as model-space matrices, so each joint's local is its parent's (affine) inverse times its own; what the poses do not carry (models, tints, paint, mesh ranges) is each actor's latest; a held hand prop shows the latest one held (NOT RETAIL YET); a replay loaded from the card has no world |
| skate-vita `session_replay.rs`, `app.rs`, `lab.rs`; skate-sim `live.rs` | P1 frames carry their session tick (`world_time`); `Session::bone_parents`; `PropPose::id` | ours |
| skate-ui `fe/apt_movie.rs` | registerClass: the constructor runs after the clip's children are placed (b452: a child's construct value no longer overwrites what the parent's constructor set, e.g. a button's type) | verbatim logic; the menu draw hash (`pause_stage_draw_hash`) is now `4e61a07dab07242d` |
| skate-ui `fe/apt_vm.rs` | `UPDATE_BUDGET` 2,000,000 instructions (was 100,000) | verbatim |

Vita (DownTown, traffic, peds and AI skaters): the full 90 s window in 19.5 MB with 28-57 actors (a busier minute, 60 actors: ~0.3 MB/s, about 75 s in 24 MB); recording 0.8-1.4 ms a tick on the sim thread; playback checked by the user. Tests: skate-core `replay_buffer` 7, skate-vita 26 (`world_replay` locals compose back to the globals), skate-ui 38.

**Step 2a, part 1 (2026-10-22).** Released hand props are recorded by their prop body id (`HandPropPose::id`; the DownTown perf hash, which prints the hand prop poses, is now `61cf3defaaa72803`, the simulation unchanged); the looks (models, tints, the held hand prop) are a history of changes, so a replay shows what a ped held at its time; the bones' inverses are affine. The replay cameras take retail's 40 m leash (`replay_camera::leash`, `82682CB0`, b381 / b449); retail's swept-sphere camera collision (`82682D80`) is not ported (a district streams its collision around the live skater, not the replay's). The living world needs no freeze for the replay (upstream's `world_live`): the simulation is paused while a replay is open. Vita DownTown (about 60 actors): recording 1.05-1.44 ms a tick, worst tick 1.9 ms, 18.8 MB for 60 s; checked by the user.

## Resync to PR #52 head `b110bab`, step 2b: the retail replay screen on the menu stage (2026-10-22)

| Part | What | Edits |
|---|---|---|
| skate-ui `fe/replay_menu_host.rs` | the instant replay screen's natives (FE 12 `replay2/replay_editor2`, `FEReplayMenu.*`) from a per-frame feed, the screen states posted on its edges (play / stop, panel, the editor modes b386, effects rows and values, in / out heads in 30 fps frames, the cursor), the length text, the help's page turns; the timeline strip (`CustomTimeline`: bands per camera, key quads, b403) | without the Create pack's screen (`replay_editor3`, channels, tints); ours from the P1 editor (device-tuned on the same movie): the over-marker states 1006 / 1007 / 1009, the zoom text and its refresh (11), the help pages per camera mode, a camera edit returning to the effects menu |
| skate-ui `fe/menu_stage.rs`, `fe/apt_scene.rs`, `fe/crossbar_host.rs`, `fe/prompt_glyphs.rs`, `fe/apt_stage.rs` | FE 12 opened with the replay, shown after its IntroComplete, fed and closed with it; FE 13 (help) over it; the `CustomTimeline` placeholder and its expansion; `FEReplayMenu` natives; the replay prompt names (`_hud`, `_UpDown`, `_Arrows`) | `PAUSE_ROOTS` adds the two replay movies; `Stage::draw_levels` (ours): while the help is shown only its prompts go to the host (the Vita's glyphs are drawn over every movie) |
| skate-vita `session_replay.rs` (`screen_feed`), `fe_menus.rs` (`replay`), `app.rs` | the replay's feed from P1's playback; the retail screen takes the replay when the set has it (P1's own screens otherwise); the help by page turns; P1's Finished popup stays for now | ours |

The DownTown chase: upstream's intercept (b306) sets a destination every think, so a chasing ped plans a path every tick. `NavMesh::find_path` (skate-core `peds/nav.rs`) allocated and filled three arrays the size of the mesh per search (DownTown: 36,443 polygons); they are now kept per thread and stamped with the search number (an unstamped polygon reads as the fresh values): the same search and path (`downtown_path_bench`: `PATH_HASH` unchanged; a search within 25 m 22.4 → 8.1 µs on the desktop), the DownTown perf hash unchanged. Vita (DownTown, chases): peds 1.4-1.8 ms a tick; checked by the user. The replay runs at 36-38 fps (P1's screens: about 30).

## Resync to PR #52 head `b110bab`, step 2c: the replay's Finished menu on the menu stage, menu fixes (2026-10-22)

| Part | What | Edits |
|---|---|---|
| skate-ui `fe/menu_stage.rs` | the game's popups (`push_popup`, `remove_popups`, `popup_shown`, choices in `Frame::popup_choices`), as upstream's engine popup channel for the replay's Finished menu; while a popup is shown only its prompts go to the host; `track_pads` (the press tracking follows the pads without keys, so the press that raised a popup is not taken by it: upstream's fix of 2026-10-20 for the same instant close) | ours: the popup movie's B answers -1 (retail's cancel constant is 255), both read as a cancel |
| skate-ui `fe/crossbar_host.rs` | the crossbar's sub-option column (a picker) asks `Game.OnMenuGetItemEnabled` per row and greyed every row nobody answered: no highlight in Parks, Districts, the Replay Editor list or On-screen help since R2c. The crossbar answers enabled while the column is open | NOT RETAIL YET: the crossbar's own handler is not decoded (every row enabled, as the popup host's) |
| skate-vita `fe_menus.rs`, `app.rs` | the Finished menu (Upload Video, Save Replay, Exit; B closes) as the stage's popup with the pad; the retail replay screen closes in the frame the replay ends (it stayed drawn over the pause menu after a saved replay); the old Vita pause menu draws only when the retail menus are off or failed (it showed over the retail one during the hand-over and in the frozen world) | ours |

Tests: `replay_tests` (the Finished popup: Down + A picks Save, B cancels, only its prompts; Exit then the pause menu opens again), `column_tests::a_columns_highlight_moves_with_down` (fails without the crossbar answer); the pause menu draw hash unchanged (`4e61a07dab07242d`). Checked on the Vita by the user.

## Resync to PR #52 head `b110bab`, step 2d: the editor's speed and shake rules (2026-10-22)

| Part | What | Edits |
|---|---|---|
| skate-vita `session_replay.rs` | retail's effects rules (upstream doc 37 "M2 step 8", research b398, b461-b472): the speed in percent, 10..100 in steps of 10 (P1 had 25 % to 400 %); Left / Right and A step live values loaded when the menu opens; B commits them into the clip under the playhead unless a clip marker is under it, and A leaving a camera edit commits too (`82507438`); the encoded length counts each clip's frames inside the In / Out points at its speed (`8250B590`) | ours (user decision 2026-10-22): with no marker yet the commit lands on the whole replay (retail loses a commit on a lane without keys, b465, medium-high confidence); P1's saved speeds 1..5 load as 30 / 50 / 100 % |
| skate-ui `fe/crossbar_host.rs` | `Game.IsDemo` answers false: the effects menu highlights its advanced cameras only when it is false (`UpdateEffectsSelection`); upstream leaves it unanswered too | ours |

Not taken: the look lanes (brightness, contrast, saturation, tint; upstream "M3"): they belong to the Create pack's editor (`replay_editor3`), not the base game's. Tests: `effects_land_on_commit_and_the_length_counts_slow_motion`, `the_full_game_is_not_the_demo`. Checked on the Vita by the user.

## Resync to PR #52 head `b110bab`, step 2e: the replay cameras stay out of walls (2026-10-22)

| Part | What | Edits |
|---|---|---|
| skate-vita `replay_camera.rs` | upstream `replay/camera_collision.rs` (research b449): `constrain` (the leash, a swept 0.13 m sphere from the last accepted position with a slide along the hit plane, a line of sight from the player; a cut pulls the camera in front of an occluder; a hidden player turns a non-Free camera back) and its tests | without Bevy; the sweep is a closure over the session's world |
| skate-sim `live.rs`, `physics.rs`, `physics/world_handle.rs` | `Session::camera_world`: the static collision world's shared geometry with the gameplay camera's fat line (`CameraWorld::sweep`) | ours |
| skate-vita `lab.rs`, `app.rs`, `session_replay.rs` | the paused sim thread lends the world to the replay (`Shared::camera_world`) and takes it back before any tick (a tick changes it in place, `Arc::get_mut`); the app constrains the shown camera each frame (the clip's, the edited one, the instant orbit; not the recorded camera of play, which collided when played); a seek, a new camera or a jump over 1 m is a cut | ours: the line of sight starts 1 m above the skater's root; in a district only the loaded window collides (user decision 2026-10-22: no streaming for the replay) |

Vita: the replay at 38 fps as before; checked by the user.

## Resync to PR #52 head `b110bab`, step 3: one APT runtime (2026-10-22)

The M9 copy of the APT runtime (skate-ui `apt_attach`, `apt_display`, `apt_movie`, `apt_scene`, `apt_text`, `apt_vm`, `trick_names`) is gone; everything runs on `skate_ui::fe` (skate-game's `apt_*` with the Vita's optimizations).

| Part | What | Edits |
|---|---|---|
| skate-ui `hud_runtime.rs` | the trick display's runtime: skate-game `hud_runtime.rs` at `b110bab` (on the same runtime as the front end; AS2 scale / rotation writes, `next_action`) | `crate::fe` paths |
| skate-ui `menu_runtime.rs` (ours, M9) | the linked HUD screens (the manual meter, the trick analyzer) on `fe`: `registerClass` through the movie's linkage table and `classes`, `attachMovie` through `Movie::attach` with the new subtree's constructors inside the call (as `apt_stage`), the queue through `next_action` | ours |
| skate-ui `fe/apt_display.rs` | the M9 linked screens' clip event fields (`key`, `offset`) read as `key_code`, `actions_offset` | serde aliases |
| removed | P1's old replay screens (skate-ui `replay_editor`, `popup`; skate-vita `replay_ui`), the M9 crossbar (`crossbar`), sim-oracle `ui-crossbar` / `ui-popup` / `ui-replay` / `ui-replay-help`; vita-bake packs only the meters' linked screens; README step 4 links only them | — |

Checks against the old runtime (sim-oracle built from the previous commit): `hud-trace` over the 20 scenarios gives the same text changes in the same order (only the VM's object ids differ by one); `ui-meter` and `ui-analyzer` render pixel-identical PNGs; the pause menu draw hash unchanged (`4e61a07dab07242d`). Vita: the HUD builds in 1.26 s as before; checked by the user.

## Resync to PR #52 head `b110bab`, step 4a: the teleporter prompt (2026-10-22)

Menu set v11 (`tools/prepare_menu_screens.py --reference` at `b110bab`: the action overlay, Extras, the Skate Profile, the terms screen) and the disc's teleporters.

| Part | What | Edits |
|---|---|---|
| skate-vita `teleporters.rs` | skate-game `teleporters.rs` at `b110bab` (research b420 / b421 / b423): the loaded map's teleporters armed, the skater's query cylinder against each volume, D-pad Up asks `ID_PAUSEMENU_CONFIRM` (No / Yes) or lists the exits, Yes moves the skater (another map loads first) | the cylinder stands on the root with fixed head / hips heights (1.63 m / 0.98 m, NOT RETAIL YET while crouching or falling); skate.Park layout teleporters not armed (no layouts on the Vita) |
| skate-ui `menu_stage.rs`, `crossbar_host.rs` | the action overlay (`hud2/actionoverlay2`, SignUpHUD) on the popup layer: state 2 (Teleport) with the title from `SignUpPoster.GetTeleportTitle` / `HUDComponents.SignUp_GetChallengeTitle`, state 0 when hidden | ours: prompts off the 1280×720 stage are not reported (the idle prompt sits at y = 864) |
| vita-bake `ui.rs` | `private/teleporters.json` in ui.pak with every volume inline from `maps/<map>.triggers` | 12 of 16 resolve; the DownTown / Industrial skate park pairs have no volume in the install's triggers (same gap upstream), left out |
| skate-ui `replay_menu_host.rs`, skate-vita `session_replay.rs` | fixes: the movie places In / Out from `GetPlayheadPosition` (its `GetCursorOffset` ignores its argument), so during MOVE_START / MOVE_END the playhead answers the head's fraction, and both are placed when the screen opens; the timeline band ends at the Out point; the LB drag cannot cross the heads (the Vita panicked on the playhead clamp) | ours |

Vita: checked by the user (teleporters, the In / Out markers and band, no crash with the heads together).

## Resync to PR #52 head `b110bab`, step 4b: Extras, cheat codes, the licenses viewer (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-core `cheats.rs`, `extras.rs`, `text_entry.rs`, `text_viewer.rs` | upstream at `b110bab` (doc 31, research b304 / b305 / b320 / b322) | verbatim |
| skate-ui `fe/extras_host.rs` | skate-game `extras_host.rs`: the Extras natives and the text viewer's `tos` object | no Bevy messages (the stage's frame carries the cheats); no on-screen keyboard state |
| skate-ui `fe/menu_stage.rs` | upstream `retail_menu_stage` Extras (FE 18), text entry (FE 46) and text viewer (FE 3): input, open / close, loaded and intro states, row actions, the cheat matcher | ours: FE 46 asks the game for text (`Frame::text_entry`, `MenuStage::text_entered`): the Vita's system keyboard, as retail opened the Xbox one (user 2026-10-23); the dialogs are standard popups (upstream's small popups show no option and take only B on a cancelable popup: they never closed); the Licenses row is enabled (upstream greys it as WIP) and a line break is its own word (the movie ends a line only on a "\n" word) |
| skate-ui `fe/apt_vm.rs` | ours: `eval("a.b")` resolves the first name on the current target (the clip whose frame actions run) when the scope chain has none, then the members (nucleus_tos finds its line fields so; upstream's VM leaves them undefined) | NOT RETAIL (mechanism) |
| tools `gen_licenses.py`, skate-ui `fe/licenses.txt` | upstream's generator for skate-vita on the Vita target, plus the linked C libraries | ours |
| vita-platform `ime.rs`, vita-render `swap(dialog)` | ours: the IME common dialog, drawn by vitaGL's swap while it runs | ours |
| skate-vita `settings.rs`, skate-sim `living_world.rs` | the zombie cheat (the sim's existing zombie path): session-only flag, peds on whatever the setting, `ped_pool` 8 instead of retail's 31 (user's choice: a Vita cap; the sim is at its budget with them) | NOT RETAIL: the cap; the yellow colour matrix (`colour_matrix_zombiemode`) is not drawn yet |

Checks: Extras test on menu set v11 (cheat on / off, the warning, Licenses lines); pause draw hash `d6aff5817a2f6680` (was `516c36b60e3d81e2`: only the Extras item now enabled). Vita: checked by the user (zombie code, Licenses, HUD and pause menu unchanged).

## Resync to PR #52 head `b110bab`, step 4c: the zombie colour grade (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-vita `colour_grade.rs` | skate-game `colour_matrix.rs` at `b110bab` (research b100): the stock `post_fx` record `colour_matrix_zombiemode` from the collections in sim.pak, built with `skate_core::colour_matrix::build` | loaded the first time the cheat is on |
| vita-render `scene.rs` `Grade`, the world shaders | ours: retail applies the grade in its tone pass (b101: near / far rows weighted linearly in view depth between the record's distances); here every world shader applies it last (opaque draws the same; alpha blends of an affine map commute), the weight per vertex from `gl_Position.w`, the sky's clear colour through the far band on the CPU; the HUD and menus stay ungraded | user's choice 2026-10-23 (world shaders, not a post pass) |

Vita: checked by the user (the zombie look on and off, the picture and frame rate unchanged without it).

## Resync to PR #52 head `b110bab`, step 4d: the Skate Profile, the retail pause rows (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-core `offline_profile.rs` | upstream at `b110bab` (doc 31, research b308) | verbatim |
| skate-ui `fe/offline_profile_host.rs` | skate-game `offline_profile_host.rs`: the Progression and Stats objects | upstream's `ProfileMods` layers not taken (no mods): the pages stay empty until a career system fills them |
| skate-ui `fe/menu_stage.rs` | upstream `retail_menu_stage` FE 61: input (tab keys, scroll left to the movie, Back), open / close, loaded / intro, the queued states | the movie in `PAUSE_ROOTS` |
| skate-vita `vita_menus.rs` | ours (user 2026-10-23): the pause SinglePlayer tab lists retail's rows (Challenge Map, Resume Career, Free Play, Call Skater greyed, Skate Profile); Respawn, Parks, Districts, Training and Main menu leave the pause menu (the Challenge Map reaches every world, the session marker stands in for Respawn; the start-up menu keeps its lists); Quit ends Options | ours |

Checks: Skate Profile test on menu set v11 (opens on tab 0, the tab key steps, Back closes); pause draw hash `67632849c692e697`. Vita: checked by the user.

## Resync to PR #52 head `74c124a`, step 1: simulation and living world (2026-10-23)

The PR moved 39 commits after `b110bab` (much of it upstream's comment compaction; skate.Park fusing, the teleporter icon, replay editor and menu changes are later steps or later milestones).

| Part | What | Edits |
|---|---|---|
| skate-core `living_world/{ai_controller, avoid, path_follow, population, peds/wander}` and tests, `physics/{mod, contact_reduction, teleport_ground_fit}` | upstream at `74c124a` (our copies were still `b110bab`'s) | verbatim |
| skate-sim `physics/prop_dynamics.rs` | retail's ground contact reduction (`82779EB0`: at most four coplanar world contacts per prop in the row solver); a skater contact on the prop's mesh gets no overlap nudge (riding up a ramp prop does not shove it) | ours already tested the prop's mesh (skate_vita); upstream's props-only world (skate.Park pieces) and `SKATE_PROP_WATCH` not taken |
| skate-sim `living_world/{npc_avoid, peds, npc_skaters}.rs` | the NPC avoider's right side as retail; a ped's approach route (`set_approach_route`); `sequence_attributes` generic over the name type | ped stall diagnostics not taken (tracing prints nothing on the Vita) |

Reference: built from `74c124a` with `reference.sh` (it links on Linux now, no stubs): its 20 Course dumps are bit-identical to `oracle/ref`; the port 20/20, no-fma 20/20. Tests: skate-core 1185 passed, skate-sim as before (`embedded_static_rwcm_hits_distinct_actor_query_ids`). DownTown perf bench: `PERF_HASH 77fc1129ae1e3070` (was `61cf3defaaa72803`), 0.78 ms a tick as before; path bench unchanged. Vita: DownTown 59 fps, sim 19.8 ms (as before); checked by the user.

## Resync to PR #52 head `74c124a`, step 2: the replay key edit rates (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-vita `replay_camera.rs` `edit` | retail's key edit rates (upstream `replay/camera_key.rs` `CameraRules` at `74c124a`, b402 / b549): orbit stick x 2.5 degrees capped at 3 a frame, pitch to 85 degrees; distance and free moves the stick clamped to 0.2 m; free turn stick x 5 capped at 1.6 degrees, level moves along the heading, eased height (0.015 / 0.2 / x0.6, within 10 m); look height 0.01 m within 1 m of the aim, the Tripod lift moving the look point only; lens 0.5 mm within 24-75 mm | ours: the stick dead zone, LB x3, the Follow / Tripod distance ranges (40 m leash) |

Not taken from the other replay commits after `b110bab`: the film pack's Finished menu (the Create pack screen is not taken), the Game key / B / Save to PC rules (ours already behave so, no PC export), the Tripod key orbit (ours already orbits). Vita: checked by the user.

## Resync to PR #52 head `74c124a`, step 3: teleports and the teleporter icons (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-sim `physics/{skater, player_input/mod, player_input/services, teleport_state, player_state, input_phase, climbing/mod}.rs` | upstream at `74c124a` (`git merge-file` ours / `b110bab` / `74c124a`, all clean): one move per teleport through the actor reply, refused while one is in flight (`teleport_pending`); the arrival fitted onto the ground, props and cars (`teleport_ground_fit`, retail `82598428`); an arrival always enters state 100 (on-foot landings through the ordinary selection) | the cars' fit-up is a parry ray cast on each car collider (upstream sweeps through the mod bridge; no mods on the Vita); `TELEPORT_ARRIVAL` printed; upstream's props-plate test case dropped (skate.Park pieces) |
| skate-sim `session_marker/mod.rs` | the marker return as one move, refused while a teleport is in flight | — |
| skate-vita `teleporter_icons.rs`, `teleporters.rs` | skate-game `visual_indicators.rs`: retail's challenge visual indicator over each armed teleporter (b532 to b539): the ribbon from the `teleport` spline and `smallarrow` style, anchor + Offset, billboard about its up, the fade window on view depth (x10 end on park maps), the nearest 22 within 400 m of the player | one ribbon (the disc's teleporters all name `teleport`) |
| vita-render `scene.rs` `load_icons` / `IconInstance`, shaders `icon.{vert,frag}.cg` | retail's two passes (b535 / b536): background alpha blended (rgb x I.y, alpha x sqrt(I.y x fade)), front added (rgb x I.x x fade); depth test, no depth write, both faces; drawn last | in display space as retail's shaders (no linear conversion) |
| vita-bake `ui.rs` | `private/visual-indicators.json` slimmed to the rows the teleporters name, with the `default` colour's two textures; teleporters keep their `indicator` | ours |

Data: upstream setup's `teleporters.py` and `visual_indicators.py` at `74c124a` (they write `indicator` per teleporter and `visual-indicators.json` with its textures); without them the bake leaves the icons out. Not taken: exits that load a skate.Park world (no layouts on the Vita). Checks: parity 20/20 + 20/20, DownTown perf hash unchanged. Vita: icons, Challenge Map and teleporter arrivals (fitted), 57.6 fps; checked by the user.

## Resync to PR #52 head `74c124a`, step 4: the Challenge Map rows (2026-10-23)

| Part | What | Edits |
|---|---|---|
| skate-core `challenge_map.rs`, `menus.rs`, `menus_tests.rs` | upstream at `74c124a`: a folder row's location count, retail's tab rules (`progression_active` / `progression_completed` hidden in free skate), the debug listings behind `DEBUG_MENUS` | verbatim |
| skate-data `challenge_map.rs` (merged), `menu_tables.rs` | `debug_listings`; folders pointing at a `map_category` take its label | ours: `Baked::debug` carries the debug listings into ui.pak (older bakes read as none) |
| skate-ui `fe/challenge_map_host.rs`, `fe/menu_stage.rs` | a folder's label with its count, "Downtown (14)"; the stage's `map_debug` | — |
| skate-vita `vita_menus.rs` tests | the parks pick moves to the main menu (the pause menu reaches the worlds through the Challenge Map) | ours |

Not taken: menu movie set versions 12 (every DLC pack's text) and 13 (the Credits screen, still greyed upstream): the set stays at 11; the cheat entry's popup style (upstream's on-screen keyboard; ours is the system keyboard). Vita: checked by the user.

## Resync to PR #52 head `36018e19`, step 1: simulation and living world (2026-10-24)

The PR moved 6 commits after `74c124a`: Spawn / Call Skater, Free Play options and the HUD minimap (`06f439e0`, later steps), the map switch's ambience read-ahead (`c871c2f0`), camera slow motion (`351f0366`), the NPC body pool (`18bbb37d`), PC setup and docs (`93f11780`, `36018e19`, not taken).

| Part | What | Edits |
|---|---|---|
| skate-core `living_world/{config, mod, population, skaters}.rs` and tests | upstream at `36018e19` (our copies were `74c124a`'s, comments aside): called skaters (`call_skater` / `dismiss_skater`, `Companion`, 3 slots, the 4 m inner radius while one waits, research b544 / b563) | verbatim; the Vita's slot count is set with Call Skater (step 3) |
| skate-sim `physics/{frame, clock}.rs`, `tests/physics_startup.rs` | the camera graph's slow-motion requests are dropped, not applied (retail does not slow down on a long air) | upstream's `CAMERA_SLOW_MOTION` log lines not taken |

Not taken: the NPC body pool fix (`18bbb37d`: we have no simulated NPC tier, `npc_sim` holds only its helpers); the map switch's ambience read-ahead (`c871c2f0`: our zone beds stream from the card, no bed file is read whole on the game thread); the frame-time overlay move. Reference: built from `36018e19`, its 20 Course dumps bit-identical to `oracle/ref`; the port 20/20, no-fma 20/20. Tests: skate-core 1188 passed, skate-sim as before (`embedded_static_rwcm_hits_distinct_actor_query_ids`; the ignored startup test still fails at the standing kickturn, as on `main`). DownTown perf bench: `PERF_HASH 77fc1129ae1e3070` (unchanged: no skater is called), 0.85 to 0.90 ms a tick against 0.91 for `main` on the same machine the same day.
Vita: DownTown 60 fps median, sim 20.9 ms median (21.1 at `74c124a`); the slow frames in the prop-heavy block are render-side (CPU 30 to 70 ms at up to 921 draws, sim 15 to 25 ms), as before; checked by the user.

## Resync to PR #52 head `36018e19`, step 2: the teleporter Yes (2026-10-24)

Nothing to port: upstream's replay popup handler took every engine popup answer (`06f439e0`); our `fe_menus.rs` already copies only the replay's own answers out of `popup_choices` (`REPLAY_POPUP`) and the teleporter reads its `CONFIRM` answers from the same frame.

## Resync to PR #52 head `36018e19`, step 3a: Call Skater and the Free Play options (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-core `spawn_skater.rs`, `free_skate_options.rs` | upstream at `36018e19` (`06f439e0`): FE 62 SpawnSkater's rows, picks and keys (b543 / b544), FE 34's Traffic / Pedestrians / A.I. Skaters rows (b548 / b564) | verbatim |
| skate-ui `fe/spawn_skater_host.rs`, `fe/free_skate_options_host.rs`, `fe/crossbar_host.rs`, `fe/menu_stage.rs`, `fe/retail_menus.rs` | skate-game `spawn_skater_host.rs`, `free_skate_options_host.rs`, `retail_menu_stage.rs`: the `SkaterSpawner` / `FreeSkateOption` natives, the pause items' handlers and FE 62's mode, FE 62 / FE 34 input, open / close, first states, the limit popup | ours: Call Skater lists the skater profiles' pros with retail's attribute 0xCABC362B1B05CA19 (upstream: living world pool membership), labelled with their `name_id`; Free Play lists only You (no player character swap on the Vita, owner 2026-10-24); the limit popup is a standard popup with its option, and with a cap other than retail's 3 its text is ours (`limit_text`: retail's says "three skaters"); the actions and values are frame output, not Bevy messages; the Vita's cap of 1 caller (`set_callable`) |
| skate-sim `living_world.rs`, `physics/live.rs` | `apply_called_skaters` (skate-game `living_world/mod.rs`): calls and dismisses to the population's companions | ours: `companion_slots` (the Vita's 1, owner 2026-10-24) and the session's `call_skater` / `dismiss_skater` / `called_skaters` |
| skate-vita `settings.rs`, `fe_menus.rs`, `lab.rs`, `app.rs` | — | ours: FE 34 opens on the Traffic / Pedestrians levels' densities and its values go back to the nearest level (a tie to the lower); the calls go to the sim thread |
| skate-ui `fe/retail_menu_movies.rs` `VERSION`, `fe/menu_stage.rs` `PAUSE_ROOTS` | menu set version 14 (upstream `VERSION`): spawnskater and freeskate_options in the lean set | (step 5 brought forward: the screens need the set) |

Data: the menu set re-exported with `tools/prepare_menu_screens.py --reference <36018e19>` (version 14, 46 movies; the version 11 set kept as `menu-movies.v11`); ui.pak rebaked (old ui.pak.pre-36018). Not taken: the greenscreen (no Replay Mode), the preview of the highlighted skater, the called skater's trail (step 3b). Checks: skate-ui test (Call Skater calls, the limit popup at 1, X dismisses; Free Play's X opens FE 34, Right steps Traffic, B writes back); `FE_HASH 3bc34026d85cc590` (was `67632849c692e697`: the version 14 set, and the two rows enabled). The skate-ui test build was broken since `74c124a` step 4 (`map_debug` missing in a test `MenuData`): fixed. Vita: Call Skater calls, the limit popup, X dismisses, Free Play's options; DownTown 60 fps median, sim 22.2 ms median with a called skater part of the run; checked by the user (who asked for the limit text to match the cap).

## Resync to PR #52 head `36018e19`, step 3b: the called skater's trail (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-core `indicator_trail.rs` | upstream at `36018e19` (`06f439e0`): the trail's sampling (every 0.05 s, 0.25 m spacing, 71 points, cleared on a jump) and retail's B-spline (b566 / b567) | verbatim |
| skate-vita `called_trails.rs`, `teleporter_icons.rs` | skate-game `visual_indicators.rs` `companion_trails` / `strips`: one trail per called skater (4 at most) on its `Skateboard_Root` + 0.25 m, the `trail_follow` style's strips, fade and passes | ours: the bone from the NPC's published step poses (relative to the root, interpolated); the mesh uploaded only when a point is added; no trail in a replay |
| vita-render `scene.rs` `set_trail` / `TrailInstance` | — | ours: trail slots drawn in world space with the icons' two passes |
| vita-bake `ui.rs` | the trail style row (`trail_follow`, exported as `Hash_8330C6CBB7402726`) kept in the slim `visual-indicators.json` | — |

Data: ui.pak rebaked (ui.pak.pre-36018 is the pack before step 3a). Checks: skate-vita trail mesh / fade test; skate-core trail tests. Vita: the trail follows the called skater's board (bone 25 of 36), DownTown 60 fps median; checked by the user.

## Resync to PR #52 head `36018e19`, step 4: the HUD minimap (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-core `minimap.rs` | upstream at `36018e19` (`06f439e0`): when the minimap shows (82665278), the smoothed heading (82665388), the icon placement and fade (8268CB40) and the north pointer's turn (b568 to b571) | verbatim |
| skate-ui `minimap.rs` | skate-game `hud_minimap.rs` and its part of `scoring_hud.rs`: the frame movie's Show and needle clip, the heading at the console's 30 HUD updates a second, the called skaters' `mini_skater` icons and the north pointer quad over the frame | ours: the movie as a linked screen on `menu_runtime` (as the manual meter); the heading tracker without Bevy |
| skate-vita `retail_hud.rs` `Minimap`, `app.rs`, `settings.rs`, `vita_menus.rs` | — | ours: loaded with the HUD meters, the icon textures from the menu set's `texture/north_pointer` / `texture/mini_skater`; the setting (on by default, settings version 10) bound to retail's Minimap row (`ID_GAMESETTINGS_MINIMAP_TOGGLE`) |
| vita-bake `ui.rs` | `hudminimap.linked.json` among the linked screens (its strings trimmed) | — |

Data: `hud2/hudminimap` prepared and linked with `tools/prepare_ui_screen.py` / `tools/link_ui_screen.py` into `ui-screens-fad` (upstream exports it with `prepare_hud.py` at `36018e19`; the install's HUD files are unchanged); ui.pak rebaked. Checks: skate-ui minimap tests (the heading, the needle, the linked screen shows 7 draws and hides); skate-vita settings round trip (version 9 files load with the minimap on). Vita: the minimap shows top right, the pointer turns, the called skater's icon moves, the Game Settings row hides and shows it; DownTown 60 fps median, sim 18.1 ms median; checked by the user.

## Resync to PR #52 head `36018e19`, step 5: menu set version 14 (2026-10-24)

The export, `VERSION` 14, the two `PAUSE_ROOTS` and the ui.pak rebake came in with step 3a (the screens need them). Heap on the Vita (device logs of steps 1 and 4): the menu stage loads 42 movies instead of 40, +1,335 KiB for the stage (20,702 KiB, was 19,367 KiB), textures unchanged (336, 7,819 KiB); the run's peak heap 165.0 MB (167.0 MB in step 1's run). Not taken: version 12 (every DLC pack's text) and 13 (the Credits screen) are in the set but unused.

## Resync to PR #52 head `36018e19`, step 6: on to `0947dea5` (2026-10-24)

The PR moved 5 commits during this resync (`4bfa4d7f`, `81ae7419`, `3dd2ee2d`, `05529b4b`, `0947dea5`); the pin moves to `0947dea5` (reference.sh, setup-references.sh).

| Part | What | Edits |
|---|---|---|
| skate-data `challenge_map.rs` | `map_icons` / `map_icon`: the fe_map_icons records (texture, max distance; b565 / b571) | `git merge-file` ours / `36018e19` / `0947dea5`, clean; the texture is our interned string |
| skate-data `collections.rs` | `FieldArray::text_pairs` (the loading screen's hints) | merged clean; sim.pak's binary form does not carry them (`vita-bake` reads the JSON) |

Not taken: the minimap's groups in add order and its hide messages (one group on the Vita, no mods), the render-side hitch split, the map read-ahead and bank prefetch on the map switch, the map upload in slices (desktop Bevy), FE 62's swap fade (no player swap on the Vita), the setup export speed passes, the docs and skills. Data: the install's `tips_loader/default` hints given their `text_pairs` by upstream's `vlt.convert` at `0947dea5` (a driver patches only that array; the old file kept as `skater-collections.json.pre-tips`). Checks: reference built from `0947dea5`, its 20 Course dumps bit-identical to `oracle/ref`; the port 20/20, no-fma 20/20; skate-data `the_retail_map_icons`.

## Resync to PR #52 head `36018e19`, step 7: the retail loading screen (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-core `tips_loader.rs` | upstream at `0947dea5` (`81ae7419`): FE 52's panel pick, line pick, panel cycle (9 s, 0.5 s outro) and the load sequence (black, push, drop the black, black, close, 4 black updates, fade in; b581) | verbatim |
| skate-data `tips_loader.rs` | the `tips_loader/default` record's Coach Frank lines and hints | serialisable (ui.pak's `private/tips-loader.json`) |
| skate-ui `fe/tips_loader_host.rs`, `fe/menu_stage.rs`, `fe/crossbar_host.rs`, `fe/retail_menus.rs` | skate-game `tips_loader_host.rs`, `retail_menu_stage.rs`: the `TipsLoader` natives, FE 52 open / close, the sequence on fader bit 2, a panel each period, no keys while a load runs | ours: the game says when it loads (`set_loading`); `load_covered` for the black under it; tiploader in `PAUSE_ROOTS` |
| skate-vita `fe_menus.rs`, `app.rs` | — | ours: a load that starts while the menus are ready runs the screen (the first world's keeps the picture and the circle: the menus load after it); black under the screen; no HUD over it; play resumes once it is gone |
| vita-bake `ui.rs` | `private/tips-loader.json` from the collections | — |

Data: the menu set re-exported at `0947dea5` (tiploader, still version 14; the `36018e19` set kept as `menu-movies.v14-36018`); ui.pak rebaked. Checks: skate-ui `the_loading_screen_runs_around_a_load` (FE 52 opens, the black drops, 74 draws, a panel cycle, closes and fades back in); skate-data `the_retail_tips` (20 lines, 31 hints); `FE_HASH 3bc34026d85cc590` (unchanged). Vita: DownTown -> University through FE 52 (black, push, up, black, close, fade in), University loaded in 15.2 s (13.1 to 14.5 s in earlier runs); the menu stage +1,143 KiB (21,845 KiB), its textures 8,484 KiB (were 7,819), the run's peak heap 164.8 MB; checked by the user.

## Phase 2, step 2: the skate.Park fuser (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-sim `skate_world.rs` | upstream at `0947dea5`: retail's fuser for the pieces (`append_pieces`, `split_unfused`, `props_only_world`, the welded and fused edge features, the plane and mesh-floor passes, `fused_vertex_ranks` with `eastl_quick_sort`, the edge bytes and vertex bits, `portable_parts_fused`), `FuseTag`, `PropShape::fuse`, `load_collision_shapes` reading the fuse tags | taken whole where ours still equalled `b110bab`; `load_collision_shapes` reads through `skate_data::vfs`; `posed_collision` returns each range with its object's id (not upstream's `PropCollisionInstance`) and the fuse tags; upstream's 12 data-free fuser tests in `fuser_tests` (the old tests module stays off) |
| skate-sim `park_layout.rs` | `Pieces::{fuse, unfused, tags}`, `FuseRules` / `FusePlane` and the sidecar's fuse rules, the `IgnoreFuser` cap | `git merge-file` ours / `b110bab` / `0947dea5`; sidecars read through `skate_data::vfs` |
| skate-data `skate_map.rs` | `Collision` is `Clone` (as upstream) | — |

Not taken yet: the props-only world in prop dynamics (`set_props_only_world`; the Fullparks' only IgnoreFuser pieces are 8 bushes in Downtown). Checks: the fuser tests (12); parity 20/20 + 20/20; DownTown `PERF_HASH 77fc1129ae1e3070` (unchanged), 0.78 ms a tick; the survey test fuses the Fullparks to 44,346 / 83,765 / 148,739 / 58,184 triangles in 89 / 209 / 345 / 151 ms on the desktop (so the Vita reads them fused from the bake).

## Phase 2, steps 3 and 4: the Fullpark layouts baked into the park packs (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-sim `park_bake.rs` (new) | — | ours: a layout baked as the park map's `PKFU` extension: the fused rows (`skate_world::FusedTriangle`) with one range per piece, and each railed piece's id, template and placement with the templates' splines; decoded at load into the same triangles and posed rails (test `a_baked_layout_builds_the_fused_world`: bit-identical triangles, the same rails) |
| skate-sim `skate_world.rs` | — | ours: `portable_parts_fused` split into `fuse_rows` and `parts_from_rows`, `fused_piece_rows` (what `append_pieces` appends), `LayoutPieces` (loaded or baked) in `collision_world_with` / `retail_collision_world`, `PKFU` accepted by `validate_runtime` |
| skate-sim `physics.rs` | — | ours: a map with a baked layout gets its fused rows in the static world and its rails in the grind world |
| vita-bake `park_layout.rs` (new), `map.rs` | upstream draws each piece with its tint and the layout's projected lightmap (`retail_world.wgsl`, b439 / b440 / b444) | ours: every park places its Fullpark layout (owner); the pieces posed into the park's render (vertices shared within a piece), each tint folded into its material colour, the projected lightmap's coordinates (sun from the park's sky) in the lightmap channel with the layout's lightmap texture; the pieces' draws split on a 32 m grid; the sim map takes the `PKFU` extension before the spawn check |
| skate-data `skate_map.rs` | `Material` is `Clone` | — |

Packs (`vita-bake maps`): MegaPark 13.4 MB (279 draws, 59k triangles, 74k vertices, 149k fused triangles), StartPark 6.5 MB, IndustrialSkatePark 10.9 MB, DownTownSkatePark 11.9 MB; the old packs kept as `map_<park>.pak.pre-phase2`. Checks: parity 20/20 + 20/20 (the Course has no layout); skate-sim as before; every park's spawn holds with its pieces. Heap: MegaPark from University ran out of memory building its world (a 21 MB block: 161k triangles of 132 bytes); the baked rows are read in place from the extension and appended straight into the world (`skate_world::append_rows`, no 19.6 MB copy, no 9 MB row copy). Not yet: the pieces drawn with upstream's dynamic-object lighting (ours: the park shader, lightmap squared), the props-only world (Downtown's 8 bushes), the teleporter exits into skate.Park worlds (step 5).

## Phase 2, step 5: the skate.Park folder's parks on the Challenge Map (2026-10-24)

| Part | What | Edits |
|---|---|---|
| skate-data `challenge_map.rs` `bake` | upstream `retail_menus::challenge_map` (b447): each park world row enters its world through the first destination that names it (`teleports.json` `world`) | ours: those teleports baked under the world row's id |
| skate-ui `fe/menu_stage.rs` `register_teleports` | upstream `register_teleports` over (kind, id) pairs | ours: World rows as well as locations |

The skate.Park tab's five rows (Stadium, PCU Training Full and Basic, Team HQ, Downtown Full) were greyed since `74c124a` (left out with no layouts on the Vita). Every park loads its Fullpark layout (owner), so PCU Training - Basic loads the Fullpark too. ui.pak rebaked (74 teleports). Vita (all four parks through the Challenge Map, the Stadium also from University's teleporter): loads 4.3 to 10.2 s; 60 fps median everywhere; draws median 238 in the Stadium (the bowl stays in view, CPU 11 ms), 46 to 97 elsewhere; heap peak 160.5 MB; checked by the user. Owner (2026-10-24): retail does not offer these parks from the start; they stay open on the Vita until the career (Phase 5) brings their unlocks.

## Resync to PR #52 head `8df32c51`, step 1: simulation and living world (2026-10-26)

The PR moved 47 commits after `0947dea5`; about half are PC-only (setup speed, build stamps, the fixed-step executor, the PC overlay, custom models, mods, docs and skills) and are not taken.

| Part | What | Edits |
|---|---|---|
| skate-sim `camera/graph.rs`, `physics/{frame, clock}.rs`, `tests/physics_startup.rs` | upstream `8bd84c24`: retail's subject gate on the SlowMotionController's Update (no subject, no slower request, no time passes), the rate requests applied again | the test `without_its_subject_the_controller_neither_posts_nor_advances`; our step 1 of `36018e19` (requests dropped) undone |
| skate-core `living_world/{air_steer, ground_steer}.rs`, `living_world/peds/{anim, avoid, brain, mod, plugins, tests}.rs` | upstream at `8df32c51` (ours were `0947dea5`'s, comments aside): NPC air steer and lane rejoin (used by the simulated NPC tier, not ported: no effect on the Vita), seated peds' SkaterAvoidance (`avoid.rs`), the bench water rule at 0.8 m | verbatim |
| skate-sim `living_world/peds.rs` | upstream `46e6266b`: a seated ped flinches or jumps up when a skater comes at it (closest approach within 10 m / 0.75 s / 3 m, the escape point on the navmesh) | the patch applied to ours; the observers are our slice |
| skate-sim `physics/prop_dynamics.rs` | upstream `1db9eb41`: skater mesh contacts as rows in the prop solve (retail b617; the volume a body with its velocity and mass, the board side 8 kg), a closing touch wakes a resting prop, the impulse push only with `skater_rows` off | ours always tests the prop's mesh (no box fallback), so `npc_skater_bench_push_is_deterministic` checks the impulse with the rows off and the rows' determinism; `PROP_PUSHED` diagnostics not taken |

Not taken: NPC Skater Physics and Ped Speech on by default (the simulated tier is not ported; speech waits for Phase 4), the ped material (render), the custom model swap fixes (no player swap on the Vita). Checks: reference built from `8df32c51`, its 20 Course dumps bit-identical to `oracle/ref`; the port 20/20, no-fma 20/20; skate-core 1211 passed, skate-sim as before; DownTown `PERF_HASH bd5e031e28835b47` (was `77fc1129ae1e3070`: the prop rows and the seated peds), 0.76 to 0.79 ms a tick (as before).

## Resync to PR #52 head `8df32c51`, steps 2 to 4: replay cameras, career stats, loading screen, menus (2026-10-26)

| Part | What | Edits |
|---|---|---|
| skate-vita `replay_camera.rs` `constrain` | upstream `e1ef4c59` (`replay/camera_collision.rs`): the camera sweep is one-sided, a surface stops a move only into its front face (a cut from the skater's feet is not pulled down, a camera under the ground can come back up) | the filter wraps our sweep; two tests |
| skate-core `career_stats.rs`, `hall_of_meat.rs` | upstream at `8df32c51` (`86c59e5c`, `a34b0bfe`, `2fde61a8`, `2b427cbf`): the 65-row career table, the push latch, the Hall of Meat bail record, injuries and body tweak poses | verbatim; `pub mod` lines in `lib.rs` |
| skate-core `scoring/catalog.rs`, `fe_fade.rs`, `tips_loader.rs` | upstream at `8df32c51`: the categories the stats read; the FE fade at 60 ticks a second (`8817f3a9`); every open clears "shown before" and the release comes 2 updates after the close (`1e377aad`) | verbatim (ours were `0947dea5`'s, comments aside) |
| skate-sim `scoring_runtime.rs` | upstream's `StatEvent` rows (trick ends with their time and distance, body flips) | three-way merge, clean |
| skate-sim `physics/settings.rs` | upstream's Hall of Meat tuning and BodyTweak poses from the collections | three-way merge; `bevy::log::warn!` → `tracing::warn!` |
| skate-sim `career_stats.rs` (new) | upstream `career_stats_host.rs` `track`, `hits` and `event`: time played, distance on and off the board, skitching, pushes, wipeouts and bail distance, the Hall of Meat rows, ped hits by entity key | Bevy-free and without the file: `Session::start_career_stats` / `changed_career_stats`, run after the living world in `Session::step` (off for the oracle); the ped hits are this step's `PedEvent::Hit` by the player (`LivingWorldState::player_ped_hits`); a map change is a new session, so no transition check |
| skate-data `menu_tables.rs` | upstream's `StatRow` and `career_stats` (serde default) | the struct and field only: the extractor stays in the reference checkout (`tools/menu-tables` builds against it) |
| skate-ui `fe/tips_loader_host.rs`, `fe/menu_stage.rs` | upstream `57ed60e9`, `8817f3a9`: the Stats panel rows (`panel_rows` as `stat_rows`), GetStats shuffled on every call, no SD screen edge offset, the autosave layer's corner wheel while the loading screen is up | the totals and the Units setting come from the game (`MenuStage::set_career_stats`); no mods' lines, holds or timing (`LoadingMods`) |
| skate-ui `fe/menu_stage.rs` `show_popup` | upstream `d64617ce`, `4548d316`: the popup shown log line and the small-popup-with-options warning | log lines in the stage log; our cheat and limit popups were already standard popups |
| skate-vita `career.rs` (new), `lab.rs`, `app.rs`, `fe_menus.rs` | upstream's `settings/career-stats.json` format at `ux0:data/SKATEVITA/career-stats.json` | the main thread loads it at boot and writes it every 30 s when changed and on quit; the sim thread copies the session's totals once a second |
| skate-vita `settings.rs`, `vita_menus.rs` | upstream's Units row enabled (removed from `NO_EFFECT_YET`) | settings version 11 adds the units byte (older files read metric); the row uses retail's Metric / Imperial rule |

Not taken: the loading screen for PC overlay loads, mods' `sdk.loading`, the ped material (render), the replay editor's Follow eye frame and keyed-clip camera pick (our editor's keys differ). Checks: parity 20/20 and no-fma 20/20; DownTown `PERF_HASH bd5e031e28835b47` (unchanged: no stats in the bench); `menu-tables.json` written by the reference's `8df32c51` extractor (65 rows, 47 enabled, as upstream's test) and ui.pak rebaked; the loading screen stage test shows Stats rows on the b110 menu set.

## Optimization phase before Phase 5 (2026-10-26)

Ours, measured with the new streaming benchmark (`skate-vita` feature `stream-bench`: the camera flies a loop through each district at 12 and 24 m/s, each leg without and with the change).

| Part | What |
|---|---|
| skate-vita `district_stream.rs` | tiles are wanted and ranked by the nearer of the camera and where it will be in 1.5 s (at most 40 m ahead): far tiles missing in 9-31% of frames before, 0-0.9% after; queued uploads go with a restarted district |
| skate-sim `collision_window.rs` | a background window is built around where the deck will be in 1.5 s (at most 14 m ahead; the desktop oracle's windows are unchanged) |
| skate-vita `packs.rs` | a pack is hashed again only when it changed (`verified.txt`: path, length, time): 67 s of card reads at every start, and each district's 30-100 s at its loads, beside the streaming |
| skate-vita `alloc.rs` | a thread keeps at most 64 KiB of free blocks per size class (classes up to 512 bytes keep their 128) |
| skate-vita `district_stream.rs`, vita-pack `district.rs` | lean reads: a tile's middle and far levels (side by side in the pack) come in one read and stay while it is near, the near level goes beyond 160 m, levels on their way are not read again, and a tile's textures are read in runs (neighbours within 32 KB, at most 512 KB a read). The card's small reads were slow while the tiles, the collision windows and the audio shared it (holes in front of the camera in Industrial); the streaming benchmark's loader reads at 24 m/s in DownTown: 1088 before, 374 after |
| skate-vita `district_stream.rs`, `retail_audio.rs` | the tile loader runs on core 0 or 2 just below the main thread (pinned to core 2 it starved beside the retail audio render); the retail audio plays at most 16 voices at once (owner; 20 took 5.2 ms of each 5.33 ms block on Industrial's roads) |
| vita-render `district.rs`, skate-vita `district_stream.rs` | beyond 160 m a tile's draws of at most 64 triangles are not submitted (owner; about a fifth of DownTown's draws in its dense streets); the streamer plans (wanted tiles, drops, the loader's view) every 4th frame and drops at most about 1 ms of tile levels a frame. Dense DownTown: main thread 15.8 -> 13.7 ms a frame, stutters 5.5 -> 2.5 a second |
| skate-vita `app.rs`, vita-render `scene.rs` | diagnostics: `MAIN` (the main thread's frame split each second) and `SCENE` (the scene draw's passes every 10 s) log lines |
| skate-vita `app.rs` | diagnostics: the RENDER line counts frames shown more than 20 ms after the last and gives the slowest frame's CPU time and the streamer's part of it |
| skate-vita `lab.rs` | the replay recordings are cleared before the next world loads (a district's 7.4 MB index found no free piece with the last world's replay keys still spread through the heap) |
| skate-data `io_gate.rs`, `vfs.rs`, skate-audio `stream.rs` | diagnostics: card reads counted by source (`CARD` log line every 10 s with the district stream line) |
| skate-core `replay_buffer.rs` | edit to the copied file: a key is allocated at its exact size (the moved translations and scales were not counted, so most skeleton keys doubled), and a key's overhead is counted as 64 bytes. The Vita's instant replay held about twice its 24 MB budget; DownTown ran out of heap in the benchmark |

## Object Dropper, step D2a: the catalogue export (2026-10-28)

Survey: `docs/object-dropper-survey.md` (retail read in Ghidra on the owner's TU3 executable, locally; only addresses, constants and behaviour are written down).

| Source | Ours | Kind |
|---|---|---|
| `skate-3-rust-engine/tools/asset_pipeline/park_layout.py` (`Sources`, `piece_template`, `instance_id`, `teleporter_roles`), `dynamic_props.py` (`write_placements`), `environment.py` (`Collections`) at PR #52 `8df32c51` | `tools/prepare_object_catalog.py` | imported from the reference checkout, read-only, not copied: every item of the two skate.Park recipes of `parkassets.big` converted as setup converts the Fullpark pieces, one placement per item; plus our `catalog.json` (the `fe_park_categories` tree, items with sub category and caps, the editor's tuning records) |

Data: `private/object-catalog/` in the b110 install (`terrain` 533 templates / 314 textures, `props` 119 templates / 253 textures with types and collision; 661 items, 9 without a model: the 8 teleporters and the spawner). The user's private data, never committed.

## Object Dropper, step D2b: `catalog.pak` (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| vita-pack `catalog.rs` (new), `lib.rs` | pack kinds 6 / 7: a catalogue item's render (its draws over its own vertices and indices, textures by index in its part's shared table) and one texture of that table | ours |
| vita-bake `catalog.rs` (new), `main.rs` | `vita-bake catalog INSTALL OUT_DIR`: each part (`terrain`, `props`) baked into one render with the props render builder, then cut per template (render, collision package, binary shape, sidecar slice), the textures written once; `catalog.json` with each item's cost (triangles, draws, vertex bytes, textures, bounds) | ours |
| skate-sim `catalog_shapes.rs` (new) | the sidecar's collision shapes in binary, read back into the same `PropShape` | ours |
| skate-sim `skate_world.rs` | edit to the copied file: `load_collision_shapes` split into the file read and `collision_shapes` (the parse of a sidecar value), so the bake encodes the same shapes the loader reads | edit |

Data: `catalog.pak` 41.6 MB, 2,818 files (terrain 533 templates, 109k triangles, 112 textures 4.9 MB; props 119 templates, 27k triangles, 97 textures 3.7 MB; shapes 18.3 MB, which were 61 MB as JSON). An item is 132 triangles and 1-2 draws at the median. Checks: vita-pack item and texture round trip; skate-sim shapes binary vs JSON round trip; each item's render and package read back in the bake. `embedded_static_rwcm_hits_distinct_actor_query_ids` fails before and after this step (not looked at).

## Object Dropper, step D2c: the park pieces stay findable (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `skate_world.rs` | ours: `fuse_rows` split into `fuse_rows_all` (one range per piece, empty ones kept) and the same filter as before; `fused_piece_rows` also returns the ids of the pieces whose rows survive | ours (behaviour of `fuse_rows` unchanged) |
| skate-sim `park_layout.rs` | `Pieces::ids`: each collision range's MOBJ id | edit |
| skate-sim `park_bake.rs` | `PKFU` schema 2: each row range's piece id after the ranges (schema 1 still reads, without ids); the data test checks one distinct id per range, all pieces of the layout | ours |
| vita-pack `map.rs` | map pack v2: `Map::pieces` ([`PieceDraws`]: a piece's spans `[draw, first index, index count]` in the park render); v1 packs still read | ours |
| vita-bake `park_layout.rs`, `map.rs`, `main.rs` | `posed` gives each piece's first vertex and id; a park draw's triangles are sorted by piece (same draws), each piece's runs recorded, then given their draw after the opaque / alpha sort; `vita-bake map-stats PACK…` | ours |

Checks: the four parks rebaked (scratch, not installed): draws, triangles and vertices equal to the installed v1 packs (DownTown 281 / 80,638 / 118,093, Industrial 153 / 70,948, MegaPark 279 / 59,496, StartPark 76 / 31,348); spans cover every layout triangle (238 / 328 / 450 / 256 pieces, 423 / 878 / 1,074 / 603 spans); `a_baked_layout_builds_the_fused_world` (Downtown, MegaPark): the fused world bit for bit as before, ids checked; skate-sim lib as before (the one failure noted in D2b). The Vita build must be updated with the v2 packs (an older eboot rejects map v2 and PKFU schema 2).

## Object Dropper, step D3 part 1: free camera and cursor (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/{mod, tuning, camera}.rs` (new) | the editor's modes, tuning (the vault records of `catalog.json`, resolved through their parents), orbit camera (yaw / pitch rates, pitch limits, zoom target eased at the record's smoothing, 5-40 m) and cursor (stick moves scaled by the mode's curve over the zoom, d-pad elevation with retail's ramp 0.3 + 0.15 up to 3, axis locks, ground following within the cursor record's 7 m step); input = retail `input.cfg` GodHand actions over the native pad slots. Decoded in Ghidra (8288C310, 8288CE40, 82886CC8, 828863A0, 828883D8, 82481E10; layouts from upstream's `vault_layout.py`); what is not decoded yet is marked NOT RETAIL YET | ours |

Checks: 5 unit tests (move relative to the camera, cubed stick, ground following and step limit, elevation ramp, turns / invert / pitch clamp / zoom limit and easing, the mode curves, catalogue freeze, axis locks) and the data test against the disc's records (`free_cam` and `object_spawner` override the speed curve flat; `manipulate` inherits `default`).

## Object Dropper, step D3 part 2: the held item (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/manipulate.rs` (new), `camera.rs`, `mod.rs` | the held item at the cursor and retail's shifts (825CA178 / 8288B4E0: mode 1 move, 2 RT rotate, 3 RB locked axis); rotation in 90 degree steps on `.repeat` or smooth with LT at the mode's rotate rate, the axis the stick pushes further; locked-axis steps of 0.75 m, 2.25 m after two in a row, one axis at a time (8288C310); `Controls`: the editor polls `skate_core::input::pad::Pad` (82966F30) for retail's `.held` and `.repeat` (24 polls, then 12); action numbers 184-210 = the `input.cfg` GodHand order, checked against 8288C310's `0xD2` advanced-modifier test | ours |

Checks: 7 unit tests (quarter turns and their repeat timing, the LT turn of 0.04 an update, RT release, locked-axis steps and their lengthening along the item's turned axis, the step count reset) and the data test.

## Object Dropper, step D3 part 3: place, duplicate, delete, reset, budgets (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/{catalog, budget, scene}.rs` (new), `mod.rs`, `camera.rs`, `manipulate.rs` | the baked catalogue's tree, items and costs; retail's placement rule (8288F1B8, 8288EF58 with 8288E430 / 8288EA18 / 8288EBE8: memory, props 47 dropped / 48 live, terrain cost and 748 pieces; each `used + added <= 1`, a fraction the larger of its parts; the meter warns above 0.75) in Vita units (baked bytes, triangles), the cost and memory limits placeholders until D6; the scene of authored layout pieces and dropped items with retail's reset (82C4B780: back on the layout pose, or removed); the screen's buttons (A take / place, LB + A place a copy, Y delete, L3 reset, X catalogue, B put back / leave) and events for the world | ours |

Checks: 12 tests (the budgets and meter; place, take, put back, delete, leave; copies until the props budget refuses, the catalogue refusing too; reset of an authored piece and of a dropped item) and the data test (661 items, the tree in retail's order). The meter's bars in the survey corrected: `+0x173C / +0x1740` are terrain, `+0x1744 / +0x1748` props.

## Object Dropper, step D4a: a park's own pieces move in the running world (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `physics/park_edit.rs` (new), `physics.rs` | `GamePhysics::park` (a baked park's pieces: their rows in the static world, their template rails and placements) and `pose_park_piece` (moved: the layout's rows posed again in place, edge flags and cosines kept; hidden: at `HELD_PARK`; authored: the layout's rows bit for bit), the rails posed again with the piece; NPC workers get none | ours |
| skate-sim `park_bake.rs` | `Baked::placements` / `templates`: the railed pieces' placements and their templates' rails, kept from the extension | ours |
| skate-sim `grind_world/provider.rs` | edit to the copied file: `StaticProvider::piece_assets` (each park piece's asset, filled by `with_pieces`) and `repose_piece` (its segments replaced, the asset's bounds and octree rebuilt) | edit |

NOT RETAIL: retail runs its fuser again when a layout changes; ours keeps the fused rows (a moved piece keeps its old seam edges). Checks: `a_park_piece_moves_hides_and_comes_back` (DownTown Fullpark loaded as the Vita loads it: a railed piece moved 10 m with its rails, hidden below the world, put back bit for bit, rails too); `compose` test; skate-sim lib as before.

## Object Dropper, step D4b: catalogue items dropped into the running world (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `physics/dropped.rs` (new), `physics.rs` | `load_item` (a catalogue item's binary shape or geometry package, rails and type data from `catalog.pak` through `vfs`); `drop_item` / `move_dropped` / `remove_dropped`: a terrain piece as a fixed instance of the prop collision layer with its rails among the fixed (piece-tagged) rails, a prop as a runtime prop body (`spawn_runtime_prop`) with its type data and rails; `set_car_rails` keeps the dropped terrain's rails after the cars' | ours |
| skate-sim `physics/prop_dynamics.rs` | `PropDynamics::add_grind_rails` (one template's rails, a dropped prop's) | ours |

Checks: `catalogue_items_drop_move_and_leave_the_world` (DownTown park as the Vita loads it, catalog.pak mounted: a medium quarter pipe prop with its type data and a quarter pipe preset terrain piece dropped, the piece's collision and rails where it was dropped and following a move, both removed); skate-sim lib as before.

## Object Dropper, step D4c: the editor in the session (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/world.rs` (new) | `Dropper`: the catalogue and tuning from the baked `catalog.json`, the scene of the park's own pieces (kept after the editor closes), the editor's events applied to the world (a piece in hand is hidden or lifted out; placed: posed or dropped; deleted: hidden or removed; reset: the layout's rows), a cursor ground query, and `DropperFrame` for the renderer (camera, cursor, held item, the park pieces left out of the layout draws, the items drawn from the catalogue, dropped props at their bodies' poses) | ours |
| skate-sim `physics/live.rs` | `Session::open_editor` / `close_editor` / `editor_open` / `editor_choose` / `dropper_catalog` / `dropper_frame`; while open, `step` gives the editor the pad and the skater a neutral one; `StepReport::editor` | ours |
| skate-sim `object_dropper/scene.rs` | a placed item's scale (a mirrored layout piece), `affine` / `split` | ours |
| skate-sim `park_bake.rs`, `physics/park_edit.rs`, `physics/dropped.rs` | the baked extension lists every piece (id, template, placement) for the editor's scene; `GamePhysics::park_layout`, `ground_below` | ours |

Checks: `the_editor_edits_a_park_in_a_session` (DownTown park as the Vita loads it, catalog.pak mounted: the editor opens at the skater, X opens the catalogue, a ramp is chosen and placed as a body, a park piece taken, moved and placed is left out of the layout draws and drawn from the catalogue, B closes with the edits kept); skate-sim lib as before; parity 20/20 (mul_add vs reference, no-fma vs baseline). Data: the park packs must be rebaked for the piece list.

## Object Dropper, step D4d: the editor on the Vita (2026-10-28)

| Files | Change | Kind |
|---|---|---|
| skate-vita `dropper.rs` (new), `lab.rs`, `app.rs`, `packs.rs`, `main.rs`, `autoplay.rs` | `catalog.pak` mounted (optional); LB held + B pressed (the phone's dropper row, retail FE input 0x40) opens the session's editor; the dropper frame published each tick; the main thread uses the editor camera while it is open (NOT RETAIL YET: 60 degree field of view), leaves the moved and deleted park pieces out (the map pack's piece spans) and draws the catalogue items (renders and shared textures read on first use); a stand-in catalogue list (d-pad up / down item, left / right sub category, A take) and a status line with the meter until the retail screens (D5) | ours |
| vita-render `scene.rs`, `spans.rs` (new), `lib.rs` | catalogue items on the GPU (`load_catalog_item`, `unload_catalog`, `CatalogInstance` drawn with the props' programs); `Frame::hidden`: the park draw draws the runs around hidden spans (`spans::visible_runs`, host-tested) | ours |

Checks: the Vita eboot builds (fe-profile); `spans` test; packs rebaked into `target/dropper-packs` (the four parks with the piece list, catalog.pak). Device check pending.

## Object Dropper, step D4e: each world's edits saved (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/save.rs` (new), `world.rs`, `mod.rs`, `physics/live.rs` | `Saved`: what differs from the world's own layout (park pieces moved or deleted, items dropped), replayed through the editor's event paths; `Session::take_dropper_save` (when the world changed), `restore_dropper`, `reset_dropper` (every edit undone: the way back to the Fullpark layout; its phone row comes with D5) | ours |
| skate-vita `lab.rs`, `app.rs`, `dropper.rs` | `ux0:data/SKATEVITA/dropper/<world>.json`: replayed after the world loads, written by the main thread outside the shared lock when the editor closes | ours |

NOT RETAIL: retail saves skate.Parks to slots and keeps open-world drops for the session; ours keeps one file per world (owner: one saved layout per park). Checks: `a_save_holds_the_edits_and_replays_them`; `the_editor_edits_a_park_in_a_session` extended (saved, reloaded into a fresh DownTown park: the same hidden pieces and drawn items, the prop's body again; reset all: the layout, no drops, an empty save); the Vita eboot builds.

## Object Dropper, step D5a / D5b: the retail screen (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/catalog.rs`, `physics/live.rs`, `physics/park_edit.rs` | `Catalog::listing`: a park lists every item, the open world the props of the DMO banks it loads (Global and the map's district, from the name tag: `bank`), the "All objects" setting everything; terrain one entry per family; `next_size` (the Size key); `Session::dropper_listing`, `set_dropper_all` | ours |
| skate-sim `object_dropper/browse.rs` (new), `mod.rs`, `camera.rs`, `world.rs` | The catalogue cursor and the retail screen's keys (park `825CAC18` / `825CBB18` / `825CA178`, open world `825C6C68` / `825C70E0` / `825C66D8`): RT / LT super category, Up / Down, A into the items then the previewed item in hand, B back, X size; Y deletes in the free camera; Back: Properties (park) or the reset question (open world); the open world has no locked axis or fine tune; the screen modes posted (`screen`, `take_posts`); `Variant` (FE 0x35 / 0x37); reset all keeps the editor open | ours |
| skate-ui `fe/object_dropper_host.rs` (new), `menu_stage.rs`, `apt_scene.rs`, `crossbar_host.rs` | The `SkatePark` natives, the screen modes registered as `FEObjectDropperScreenMode_*` (table `0x8302C440`), the screen opened / fed / closed with the editor, the Feng Shui bars over the `FungShui` / `FungShuiDynamic` placeholders; the movie in `PAUSE_ROOTS` | ours |
| skate-vita `dropper.rs`, `lab.rs`, `app.rs`, `fe_menus.rs` | The feed from the editor, the posts, the reset question (Yes / No popup, the editor waits); the stand-in list removed; the Vita-only parts of `dropper.rs` gated (the host tests build again) | ours |
| `tools/prepare_menu_screens.py` | The two dropper movies in the export (51 movies; the others unchanged) | ours |

NOT RETAIL YET: unlocks (all unlocked), the colour swatch and Properties (D6), the spawner, group select (A held), Y held repeat, the size text's distance format, the bar colours past 0.75 / 0.9 (yellow / red inferred). Checks: skate-sim `the_catalogue_walks_previews_and_takes_as_the_screen_does`, `keys_walk_the_tree_as_retail`, `listing_follows_the_world_and_groups_variants`; skate-ui `the_object_dropper_screen_opens_takes_the_editor_modes_and_draws_the_bars` (both variants: every SkatePark native answered, the open world hides the terrain bar), skate-ui 58 / skate-vita 46 host tests; the Vita eboot builds; ui.pak rebaked (46.6 MB, +1.2 MB).

## Object Dropper, step D5c: the phone rows (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-sim `physics/live.rs` | `Session::in_skate_park` | ours |
| skate-vita `lab.rs`, `app.rs`, `dropper.rs` | The phone (LB held, retail `826682B0` and its movie `hudphonelist`): B opens the editor (Edit Park in a skate.Park, Object Dropper in the open world), Y in a skate.Park resets all props (FE input 0x100, gate `826691D0`: every edit undone, the moved props back, saved); the rows shown as text under the marker panel | ours |

NOT RETAIL YET: the rows are plain text (the retail `hudphonelist` movie does not run on the Vita). Checks: the Vita eboot and the host tests build.

## Object Dropper: the "All objects" setting (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-vita `settings.rs`, `vita_menus.rs`, `app.rs`, `lab.rs` | World > "Object Dropper: all objects" (settings version 12, off by default): the catalogue lists every item anywhere, beyond retail's list for the world (`Session::set_dropper_all`, taken when the editor next opens) | ours (owner, 29 Oct) |

NOT RETAIL: retail has no such setting. Checks: `settings_round_trip_and_reject_damage` (version 11 files load with it off); skate-vita host tests; the Vita eboot builds.

## Object Dropper D5: device fixes (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-ui `fe/apt_scene.rs` | The language strings' inline buttons (`<B:A_hud> Place`) drawn as prompt quads in the line (NOT RETAIL YET: a square of the font height) | ours |
| skate-ui `fe/object_dropper_host.rs`, `menu_stage.rs`; skate-vita `fe_menus.rs` | The item picker's `Game.OnMenuGetItemEnabled` answered true (the dropper states' vt+72, `8281DD70`): rows highlight; the stage keeps running after a close until the screen unloads, and a reopen waits for it (the old screen stayed drawn under the pause menu and hid the new one); `Back_hud` / `A_hud` glyph names | ours |
| skate-sim `object_dropper/catalog.rs`, `world.rs`; skate-vita `lab.rs` | Item lookups by index (they were linear, for every park piece in the meter each tick), the frame in one pass over the scene (was quadratic), built outside the shared lock; Start in the editor closes it for the pause menu (retail `825CB440`) | ours |

Checks: skate-ui `the_object_dropper_screen_opens_takes_the_editor_modes_and_draws_the_bars` (unloads after its outro; closed and reopened at once: one screen, shown), `inline_buttons_split_the_language_tokens`; skate-sim dropper tests with the DownTown park session; skate-vita host tests; the Vita eboot builds. Device (owner): item highlight, Back icon, the HUD under the pause menu, park lag and the park catalogue reported in the first D5 run.

## Object Dropper D5: device run 2 fixes (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| skate-ui `fe/apt_movie.rs` | A removed clip leaves the `script_moved` roots: the dropper's picker rows, rebuilt on every list refresh, kept ~800 script objects alive each time until the VM's 16,384-object budget stopped the retail menus (device: opening the park catalogue) | ours (fix) |
| skate-ui `fe/menu_stage.rs` | A collection before a dropper state post when half the budget is in use (a catalogue state builds about 3,000 objects) | ours |
| skate-vita `app.rs` | Select no longer opens the instant replay while the editor is open (it is the editor's Properties; owner) | ours |

Checks: skate-ui `the_object_dropper_screen_opens_takes_the_editor_modes_and_draws_the_bars` (19 catalogue states in one update stay in budget), a probe (removed) showed the live objects flat at 3,835 across catalogue states after the fix (was +800 per state); skate-ui 59 / skate-vita 46 host tests; the Vita eboot builds.

## Object Dropper D6a / D6b: snap sockets and snapping (2026-10-29)

| Files | Change | Kind |
|---|---|---|
| `tools/prepare_object_catalog.py`, `tools/vita-bake/src/catalog.rs` | Each park piece's snap sockets from its model (the part's EB001E points of type 8, frame and group; retail `82865230`) into `catalog.json` (9,177 sockets, every piece has some; catalog.pak 43.2 MB) | ours |
| skate-sim `object_dropper/snap.rs` (new), `catalog.rs`, `mod.rs`, `manipulate.rs` | Snapping as retail (docs/object-dropper-survey.md "Snapping"): points and faces, the facing test (45 deg), score weight 0.025 / 1, 1.5 m, corner and grid (0.75 m) modes by the advanced modifier and `AdvanceSnap`, the snapped pose (onto the target, its nearest quarter), the ground fallback; solved on the updates the held piece moves, drawn and placed snapped, committed on Rotate / Lock Axis / LT; a held item turns and moves about its footprint's middle (owner) | ours |

NOT RETAIL YET: the world probe is vertical only (retail casts along any socket normal and refines sideways), the solve runs in the move's update (retail one later), no placement check on the snapped pose, no snap sound. Checks: skate-sim snap tests (a pad locks flush corner to corner, grid mode keeps the 0.75 step, an AdvanceSnap piece with LT does not snap, a piece just above the ground settles on it), `a_held_item_turns_and_moves_about_its_middle`, data `real_pads_snap_flush` (two real street pads flush; every piece has sockets; 180 AdvanceSnap); the DownTown park session; the Vita eboot builds.

Device check (owner, 2026-10-29, log `target/device-logs/dropper-d6.log`): the D5 screen fixes, the held item's centre and snapping "seem to work"; the park saves.

## Object Dropper: no automatic save (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-vita `lab.rs`, `app.rs`, `dropper.rs`; skate-sim `object_dropper/save.rs` (doc) | The per-world save file (`ux0:data/SKATEVITA/dropper/<world>.json`, D4e) is gone: no restore at load, no write on exit, pause or reset. Edits live in the session: kept while the world stays loaded (a teleport inside it moves the skater in the same session), gone with a world change or at quit (owner, 29 Oct). Parks are to be saved later through the Create menu; `object_dropper::save::Saved` stays for it | ours |

Checks: the Vita eboot and the host tests build. Files written by earlier builds stay on the card, unread.

## Object Dropper D6c1: the Quick Menu (Properties) (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/quick.rs` (new), `mod.rs`, `camera.rs`, `world.rs`, `physics/live.rs` | Back in the park editor (free camera, held item, catalogue items) opens the Quick Menu with or without a selection (`825C9F88`); its main list (`825CF360`: rows enabled by `825D02C0`, Up / Down skip the disabled ones), the Options page (`825CE7E0`: Snapping, Invert Y, Invert X, Cursor speed 0.5-1.5 in 0.1 steps, Collision; retail's row order), Copy (the held or highlighted item), Paste (a copy in hand within the budgets), Undo / Redo (six scene snapshots, pushed before a pick-up, a delete, a new item, a paste and a reset; `82516F10`), B back to the mode it came from; its screen modes | ours |
| skate-ui `fe/object_dropper_host.rs`, `menu_stage.rs` | The `ObjectQuickMenu` movie over the dropper screen while the editor's Quick Menu is open; its natives (options, rows, brands, styles, colour grid) and its 26 screen modes (`0x8302C4B8`); the movie in `PAUSE_ROOTS` | ours |
| skate-vita `dropper.rs`, `lab.rs`, `app.rs`, `fe_menus.rs` | The Quick Menu's feed and posts | ours |

NOT RETAIL YET: the Color, Branding and Style pages open and close but change nothing (D6c2 / D6c3: the style swap, per-piece colour and the park brand; the vault's 64 colours are not exported, the grid shows white), Collision is kept but not used by placement. Checks: skate-sim `the_quick_menu_sets_options_copies_pastes_and_undoes`, quick tests (rows skip, six-step history); skate-ui stage test (the Quick Menu opens over the park screen, shows, answers its natives, closes); skate-ui 59 / skate-vita 46 / skate-sim dropper 26 with data; the Vita eboot builds.

Device check D6c1 (owner, 2026-10-30, log `target/device-logs/dropper-d6c.log`): the Quick Menu opens and closes, Copy / Paste / Undo / Redo work; Color / Branding / Style do nothing (expected, D6c2 / D6c3); the Options page's values did not change: the owner's "D-pad left / right as LB / RB" setting turned Left / Right into bumpers. Fix: in the dropper's catalogue and Quick Menu the d-pad stays a d-pad (skate-vita `lab.rs`).

## Object Dropper D6c2: the Quick Menu's Style page (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/catalog.rs`, `quick.rs`, `mod.rs`, `world.rs`, `physics/live.rs` | `style_of`, `Catalog::style_variant` (same family, size and sub category); the Style page: a snapshot on entry when nothing is held, the movie's highlight swaps the held or highlighted piece for its Downtown / Industrial / University variant live (`825D0288` -> `825D0A98`; a placed piece is replaced at its pose), Select keeps it when the selection has a style (`825D0120` / `825D0BA8`), B reverts (`825CFE88`); Branding's Select returns to the list | ours |
| skate-ui `fe/object_dropper_host.rs`, `menu_stage.rs`; skate-vita `fe_menus.rs`, `app.rs`, `lab.rs`, `dropper.rs` | On the Style and Branding pages the movie's list takes the pad (`mbAllowMenuPickerInput`); its `Game.OnMenuHilight` / `OnMenuSelect` go to the editor; `GetCurrentVisualTypeIndex`, `IsStyleChangeAllowed` from it | ours |

NOT RETAIL YET: X (apply the style to the rest of the park) and the park brand. Checks: skate-sim `the_style_page_swaps_the_selection_live_and_b_reverts`, the catalogue test (style variants); skate-ui / skate-vita host tests; the Vita eboot builds.

## Object Dropper D6c3: the Quick Menu's Colour page (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/tuning.rs`, `scene.rs`, `manipulate.rs`, `quick.rs`, `mod.rs`, `world.rs` | The tint table (`skatepark_presentation` / `tint` / `TintColours`, 64 colours, white first; read from the catalogue's tuning as the export already carries it); a colour per placed and held item (`piece+0xD0`, white by default); the Colour page (`825CEAF8`): Left / Right a swatch, Up / Down a row of eight, previewed live on the held or highlighted piece (`825CF1A0`), A keeps it on a colourisable selection (terrain, not `ao_DRPepperCanBalloon`: `terrain_no_tint_models`, `828689F0`; props never), X colours every colourisable piece, B reverts; a coloured park piece leaves the fused park draws and is drawn from the catalogue | ours |
| vita-render `scene.rs`; skate-vita `dropper.rs`; skate-ui `fe/object_dropper_host.rs` | `CatalogInstance::tint` multiplied on the draws' tint (retail binds it as `i_tint_colour` on the park materials; multiply inferred); the swatch grid (`ColourPicker_GetColours`), the swatch index, `GetColour` (x 255 truncated, `825B62B8`), `IsColorChangeApplyAllowed` | ours |

NOT RETAIL YET: Apply All asks no Yes / No (retail's `ID_SKATEPARK_APPLY_ALL_COLOUR` popup), the tint applies to every draw of the piece (retail: the four park material types), Branding still changes nothing (the crew logo and its material are not traced), the colour is not in `object_dropper::save::Saved`. Research: `~/tools/re-out/notes/od-colour-branding.md`. Checks: skate-sim `the_colour_page_previews_keeps_reverts_and_colours_all`, data (64 swatches white first); skate-ui / skate-vita host tests; the Vita eboot builds.

## Object Dropper D6c: device fixes (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-ui `fe/object_dropper_host.rs`, `apt_scene.rs`, `menu_stage.rs` | The swatch renderer (`Game.SwatchRenderer_ReserveIndex` / `SetColour` / `FreeIndex`): slots with their colours, the `SwatchRenderComponent` clips (named by their slot, as the image renderer's) drawn as solid quads of the slot's colour (the colour grid's swatches were empty); on the Quick Menu's Style and Branding pages the keys go to the movie's `UpdateInput` (the engine-opened screen is not on the FE stack, so the list never moved) | ours |
| skate-sim `object_dropper/mod.rs` | The first row is highlighted as the Quick Menu opens (`EnableColor` posted; inferred: the highlight showed only after Up / Down) | ours |

Checks: skate-ui stage test (Down on the Style page highlights the next style; the grid draws 64 swatches in the table's colours); skate-sim, skate-ui, skate-vita host tests; the Vita eboot builds. Device (owner, 30 Oct, log `dropper-d6c3.log`): Colour applies; the swatches showed no colour, no highlight on open, the Style list did not move (fixed here).

Device check (owner, 2026-10-30, log `dropper-d6c4.log`): the colour swatches, the first-row highlight and the Style list work. Owner, checked in retail: in the open world the dropper keeps Start (no pause menu while it is open); in a park Start closes the editor and then the pause menu opens. skate-vita `app.rs`: Start is ignored while the open-world dropper is open.

## Object Dropper D6d: measuring the budgets (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/budget.rs`, `world.rs`, `physics/live.rs`; skate-vita `lab.rs`, `app.rs` | `DROPPER usage` log line every ten seconds while the editor is open (memory, terrain pieces and triangles, props, catalogue-drawn items, the meter); `Limits::measure` (four times the memory and terrain placeholders) while the Vita's debug overlay is on, so a device run can go past them | ours (measuring only) |

Checks: skate-sim dropper tests; the Vita eboot builds.

Device (owner, 2026-10-30, log `dropper-measure.log`): in a park, Start left the dropper screen drawn under the pause menu (the editor itself closed). skate-vita `fe_menus.rs`: opening the pause menu closes the dropper screen (its outro runs with the menu's updates). Measurement (StartPark, debug overlay): with no props the sim tick is about 11 ms; with 46 placed props about 51 ms (dropped ticks); the props did not settle in 30 s.

Device (owner, 2026-10-30, log `dropper-pause.log`): the dropper screen still showed under the park's pause menu: the pause menu captures the current frame as its background, and that frame still held the editor's screen. skate-vita `app.rs`, `lab.rs`, `fe_menus.rs`: Start in a park editor asks the editor to close first (`Shared::dropper_close`), and the pause menu opens once the editor and its screen are gone (as retail `825CB440`, the editor closed, then the pause).

## Object Dropper D6d: placed props rest asleep (2026-10-30)

| Files | Change | Kind |
|---|---|---|
| skate-sim `physics/dropped.rs`, `physics/prop_dynamics.rs`, `physics/live.rs`, `object_dropper/world.rs` | A prop placed with the static ground within 0.1 m of its base rests asleep where it was put (as the map's own props load, `initially_awake` off) until touched; one placed in the air stays awake and falls; the usage line counts the awake placed props (`awake_runtime`) | ours (NOT RETAIL YET: retail's placed DMO wake state is not read) |

Checks: data `props_placed_on_the_ground_rest_asleep` (40 spread over DownTown's park: 31 start asleep, 1 still awake after five seconds; 1.25 ms/step against 1.02 bare and 1.48 without the rest, host release build); skate-sim dropper tests; the Vita eboot builds. Owner: the device run's 46 props were spread out (not overlapping).

## Object Dropper D6d: group select (2026-10-31)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/mod.rs`, `manipulate.rs`, `camera.rs`, `world.rs`; skate-vita `dropper.rs` | Group select as retail (`825CBB18` / `825C84A8` / `825C9818`, park editor): in the free camera A takes on release, and held 200 ms starts group select with the item under the cursor; there A held adds what the cursor passes over, Y held removes, X takes the group (`8288D418`; LB + X a copy within the budgets, `8288EF58`), B leaves, Back opens Properties; a held group (`Held::others`, each item in the first one's frame, the cursor on the group's middle) moves, turns, places, deletes, resets and goes back as one; the frame draws its other items and the selection tinted | ours |

NOT RETAIL YET: a held group does not snap (retail snaps the union of its sockets), the selection's highlight colour (retail `piece+0xE4`), group select's screen texts beyond the mode post. Checks: skate-sim `group_select_picks_several_and_moves_them_as_one`; dropper tests with data; the Vita eboot builds.

Device (owner, 2026-10-31, log `dropper-group.log`): Colour and Style changed one item of a group. skate-sim `object_dropper/mod.rs`: they act on the whole selection (a held group's every item, or every item group select picked when Properties is opened from there; the Style page's B restores the pick); B on the main list returns to group select. Check: the group test colours both picked items.

Device check (owner, 2026-10-31, log `dropper-group2.log`): group select and the group's Colour / Style work.

## Object Dropper D7: owner's device bugs, part 1 (2026-10-31)

| Files | Change | Kind |
|---|---|---|
| skate-sim `physics/live.rs`; skate-vita `lab.rs` | The phone's row asks for the editor (`Session::request_editor`); it opens once the skater has stopped (retail flow `8270A5F0`: input locked, waits while the skater moves, at most 4 s); meanwhile the skater holds the brake (B) | ours (NOT RETAIL YET: retail's lock message `0x7949dac1` not decoded) |
| skate-sim `object_dropper/camera.rs` | Down takes the cursor below the surface it follows to the next one under it (a piece snapped onto a higher one could not be lowered) | ours |
| skate-sim `object_dropper/snap.rs` | A held socket more than 5 cm behind a target face does not snap to it (a piece under another's top was pulled up onto it) | ours (NOT RETAIL: retail compares abs(z), `8286EA48`) |
| skate-sim `object_dropper/manipulate.rs` | RT turns and tilts about the held item's own axis nearest the vertical / the camera's right (retail `82887FA8` via `8288BF28`, tilt axis kept at +0x1500); the camera's right itself left 90 degree steps skewed | ours (NOT RETAIL YET: the vertical turn's axis is lost in the decompile) |
| skate-sim `object_dropper/world.rs`; skate-vita `app.rs` | The park editor hides the player skater (and board) while it is open; the open world's dropper keeps it | ours (owner's retail check; the retail code not traced) |
| tools `prepare_object_catalog.py`, vita-bake `catalog.rs` | The pieces without a model (park spawner, 8 teleporters) carry their footprint (model locator bounds) and their marker row (vault class `0xD01B99210BA7323C` field `0x4D9046773E165576`, retail `82866AD8`); catalog.pak gets the marker splines and styles (visual indicators export), the blue / green / red marker textures and each stock park's player start (`.park` editor tail) | ours (data from the owner's disc) |
| skate-sim `object_dropper/{catalog,mod,scene,world}.rs`, `physics/park_edit.rs`, `physics.rs` | Park spawner: placed at the layout's start (footprint middle on the start, turned as it: NOT RETAIL YET, relation not traced), moved and turned like a piece, never deleted, copied, grouped or coloured (owner's retail check; `8288DCC8` refuses its colour); Teleports listed (each start / end), held and placed as markers; markers have no collision or body; the frame lists the markers, green under the cursor or in hand (`82866AD8` state 1), else blue | ours |
| vita-render `scene.rs`; skate-vita `dropper.rs`, `teleporter_icons.rs`, `app.rs` | Marker ribbons (the icons' strips and passes) drawn at full intensity (NOT RETAIL YET: retail's style override for the editor not traced) | ours |
| vita-bake `catalog.rs`; skate-sim `object_dropper/world.rs`, `physics/live.rs` | Park starts also by park map name (the Vita's baked park map does not name its layout); each marker's shape moved so its middle is the footprint's (the doors stood on the footprint's corner; NOT RETAIL YET: retail's indicator point, piece +0xB0, not traced) | ours |
| skate-vita `app.rs`, `lab.rs` | While the Object Dropper is open the gameplay HUD (score, trick line, meter, minimap) is not drawn; while the park editor is open the game is muted as under the pause menu (the hidden skater's sounds; NOT RETAIL YET: the park's ambience goes too) | ours (owner's device report) |
| tools `prepare_object_catalog.py`, vita-bake `catalog.rs` | Catalogue items in the recipes' `<mod>` order (was id order; the Teleports page is Start 1, End 1, Start 2, ... as retail); teleporters' role and channel (vault class `0xD01B99210BA7323C`) | ours (owner's retail check) |
| skate-sim `object_dropper/{overlap,world,mod,catalog}.rs` | The Collision option (owner: on, items cannot go through each other; off, they may merge): with it on, a held item that goes into a world item is drawn red and A does not place it (retail draws this state red, `82866AD8` state 5; its check `82889940` passes the option on). NOT RETAIL YET: our check (boxes, then the collision triangles where they meet: crossings deeper than 2 cm, or the middle inside the other's shape; flush and touching pieces are clear), pieces with the recipe cap `AllowCollision` never collide (our reading of the cap; the stock layouts sink their feet into pads and stairs), the red tint for models | ours |
| vita-bake `catalog.rs`; skate-sim `object_dropper/{budget,catalog,scene,mod}.rs` | D6d budgets from the device run (31 Oct: 110 stacked Mega ramps took 35 MiB of heap and a 56 MiB growth failed): terrain cost counts collision triangles (a Mega ramp: 880, drawn 66; limit 300k, MegaPark's Fullpark 198k), memory also counts each placed terrain piece's collision at 360 bytes a triangle (limit 20 MiB: about 57 Mega ramps); retail's prop and piece counts kept | ours (NOT RETAIL: Vita units and limits) |
| skate-sim `object_dropper/world.rs`, `physics/live.rs` | Closing the park editor puts the skater at the park's spawner (retail `825CB440`: the spawner piece, `+0x3B58` set by `828662B8` for the spawner template, its axes orthonormal `825C5710`, to the skater `8286DC78`); a respawn in a park goes there too once the editor has placed it. Ours stands the skater on the spawner's footprint middle (the layout's start by default; NOT RETAIL YET: retail uses the piece's own origin, its relation to the start not traced) | ours |
| vita-bake `map.rs` | A park map's spawn is its Fullpark layout's player start (the `.park` editor tail's first matrix, where the spawner stands; owner: as retail); the start may roll the skater away (MegaPark's is on top of the big ramp), so only an error or a respawn rejects it. StartPark (-115.7, 3.2, 10.5), MegaPark (241.2, 37.1, -91.0), Industrial (-88.2, 6.1, -40.2), DownTown (-3.4, 0.1, -60.7) | ours (retail data) |
| skate-vita `app.rs` | A Challenge Map location in a skate.park starts the skater at the park's spawner, not at its locator (StartPark's "PCU training" locator is the empty park's ground, inside the layout's pieces; owner's retail check) | ours |
| skate-sim `object_dropper/{catalog,world}.rs`, `physics/live.rs`; skate-vita `teleporters.rs`, `lab.rs`, `app.rs`, `dropper.rs` | Placed park teleporters work in play: per channel the first start and end (`8287B918`, as upstream's `layout_teleporters`), entry box of half extents 2 about the start's footprint middle, exit at the end's; armed as the disc's teleporters (prompt `ID_COMMON_TELEPORT`, D-pad Up, Yes / No popup, same-map move); in play only the starts are drawn, faded on view depth with their row's style (hidden up close; far end x10 on a park map) | ours (owner's retail check) |

Checks: skate-sim `down_takes_the_cursor_under_a_higher_surface_to_the_next`, `a_piece_below_another_top_is_not_pulled_up_onto_it`, `rotation_steps_stay_square_whatever_the_camera_angle`, `the_spawner_moves_but_is_never_deleted_copied_or_grouped`, skate-vita `a_placed_park_teleporter_asks_and_takes_its_end`, `a_blocked_item_is_not_placed_unless_collision_is_off`, overlap tests, `the_stock_park_barely_overlaps` (DownTown 0 of 126 pieces, MegaPark 1 of 325, 0.01 ms a piece; the four parks' collision totals), `the_budgets_stop_stacked_mega_ramps` (59 placed, 19.6 of 20 MiB), `closing_the_park_editor_puts_the_skater_at_the_spawner`, dropper tests with data; the Vita eboot builds.

## skate.Park S2: park files and layouts (2026-10-31)

| Files | Change | Kind |
|---|---|---|
| skate-sim `park_file.rs` | Retail's `.park` read and written (big-endian: version, four block lengths, the origin template world's hash; static pieces 36 / 48 bytes with a tint, props 40 bytes, the distinct static and prop recipe ids in first-use order, the editor tail with the player start first); retail's buffer slack after the records is not read or written; the tail after the start kept as read (NOT RETAIL YET: its meaning not traced) | ours (format from the disc's layouts, upstream `park_layout.parse`) |
| skate-sim `object_dropper/world.rs` | A layout file laid over a baked park (`Dropper::apply_park`): the map's pieces the layout has stay (exact pose first, then the nearest of their kind, moved), the rest go, the layout's other pieces and props are dropped while the budgets allow, the spawner goes to its start, the world follows the difference; the park written back as a layout (`Dropper::to_park`: pieces with their tint's colour, dropped props, the spawner as the start, the origin and the lot's stock tail) | ours |
| tools `prepare_object_catalog.py`, vita-bake `catalog.rs`; skate-sim `object_dropper/world.rs`, `physics/live.rs` | Park Setup's lots and templates exported (`park_lots`: the `world` rows under `default_skateparks`, their selectable children, flag `0xFC96AC5110FA08F6`: name, thumbnail, stock layout, origin, map) with the templates' stock layouts in catalog.pak (`parks/`); the dropper keeps the park's template (the map's Fullpark, or the last laid layout's origin) and `Session::park_file` gives the park as `.park` bytes in that template's frame | ours (retail data) |

Checks: skate-sim `a_layout_reads_back_as_written`, `the_stock_layouts_read_and_write_back` (all 12 stock layouts; their id-list blocks are the ones written), `park_files_lay_over_the_baked_park_and_come_back` (DownTown: Fullpark keeps 238, Empty leaves the spawner, an edit saved and loaded comes back), `a_stock_layout_lays_over_another_parks_fullpark` (StartPark progression: 77 kept, 174 dropped, 41 ms on the desktop). Known failing before this work: `embedded_static_rwcm_hits_distinct_actor_query_ids`.

## skate.Park S3: Save Park (2026-10-31)

| Files | Change | Kind |
|---|---|---|
| skate-vita `vita_menus.rs`, `fe_menus.rs`, `app.rs`, `lab.rs`, `parks.rs`; skate-ui `fe/menu_stage.rs`; vita-platform `ime.rs` | In a skate.park the pause menu is retail's FreePlayPark mode, Save Park first in Create; Save Park opens the keyboard over the menu (FE 46, retail flow message `0x78` `8270A278`: title `ID_SKATEPARK_NAME_PARK`, the park's name typed, 16 characters); a taken name asks `ID_COMMON_WARNING_TITLE` / `ID_SKATEPARK_ALREADY_EXISTS` (Yes overwrites, No back to the keyboard, `8270A398`); the simulation gives the park's `.park` bytes and a thread writes them under `ux0:data/SKATEVITA/parks/` with `index.json` (name, file, map, origin, time) | ours (retail flow; NOT RETAIL: files instead of retail's save-data records, names compared without case) |
| skate-vita `vita_menus.rs`, `app.rs` | Save Park selectable: the `park_saveable` fact (retail IsItemEnabled `8261FB18`) set when the menu opens in a park (device: it was greyed); skate.Park (`EnterSkatePark`, sub option kind 0: New Park, My Parks, Community Parks, the tutorial row hidden as retail `8261DB48`) in Create, districts: Replay Editor, skate.Park; parks: Save Park, skate.Park, Replay Editor (owner's retail description); New Park and My Parks log until S5 / S4, Community Parks (online) nothing | ours |
| skate-vita `fe_menus.rs`; skate-ui `fe/menu_stage.rs` | Save Park's keyboard opens over the pause menu from the menus' own keyboard (device: the stage's FE 46 closed the pause menu and its answer came after a world change); `MenuStage::text` for its title (NOT RETAIL YET: retail pushes FE 0x2E) | ours |

## skate.Park S4: My Parks, part 1 (2026-11-01)

| Files | Change | Kind |
|---|---|---|
| skate-vita `parks.rs`, `app.rs` | Each saved park has a picture (retail's browser shows one per park): the frame the pause menu froze, averaged down to 192 x 108, a PNG beside the park file; the parks can be read, their pictures loaded and deleted | ours (NOT RETAIL: retail's picture size and storage) |
| skate-sim `object_dropper/world.rs`, `physics/live.rs` | `Session::load_park`: a saved park laid over the park being skated (`Dropper::load_park`: the map's Fullpark props not dropped again), the skater to its spawner | ours |

Checks: skate-sim `park_files_lay_over_the_baked_park_and_come_back` (a saved edit loaded through the session comes back).


## skate.Park S4: My Parks, parts 2 and 3 (2026-11-01)

| Files | Change | Kind |
|---|---|---|
| skate-ui `fe/browser_host.rs` (new), `fe/menu_stage.rs`, `fe/crossbar_host.rs` | The shared browser (FE `0x3B`, movie `browser/browser`, object `CommonBrowser`) on parks: its C++ keys (`82621778`: the d-pad, Up / Down four, RB / LB the top tabs, RT / LT the bottom ones, B back; A / Y / X to the movie), the park provider's natives (`825B75C0` registrar, `0x823041B0`: title, tabs My Parks / Downloaded / Community and Saved Parks / Shared Parks from table `0x83027AB0`, 21-field thumb data, select and delete), its screen modes (set up tabs, parks ready, space, thumb); shown after its intro, then ready for keys | ours (retail natives and keys; NOT RETAIL: the name shown on the creator line, the key sounds not traced) |
| skate-ui `fe/image_renderer_host.rs` | `Game.ImageRenderer_MemcardLoad(kind, index, slot)` draws the game's texture `memcard/<kind>/<index>` (a saved park's picture, kind 10) | ours (NOT RETAIL: the Vita keeps the pictures as files) |
| skate-ui `fe/apt_movie.rs` | attachMovie looks a linkage name up in the library that defined the calling clip first (the Flash rule): the browser exports an older "Tab" of its own and the tabs control attached it (no `mSelected`, a NaN tab background stopped the stage); each library's exports are copied even when the screen has the same name | ours (NOT RETAIL YET: retail's attachMovie lookup not decoded) |
| skate-ui `fe/menu_stage.rs` | The browser and Park Setup movies in the pause set (`PAUSE_ROOTS`) | ours |
| skate-vita `app.rs`, `fe_menus.rs`, `lab.rs`, `parks.rs`; skate-sim `object_dropper/world.rs`, `physics/live.rs` | skate.Park > My Parks opens the browser over the pause menu with the saved parks (newest first, date, picture); A loads the park (its world first when it was saved on another), asking `ID_SKATEPARK_LOAD_PARK_CONFIRM` (Yes / No) when the park has unsaved edits (retail `8262A570`, the dirty flag `82511168`: cleared by Save Park and by a park laid); Y deletes it (file, picture, index) and the browser shows the rest | ours (NOT RETAIL YET: whether retail asks before a delete) |
| `tools/prepare_menu_screens.py` | The browser and Park Setup screens exported; screens already installed stay (a newer reference lists fewer) | ours |

Checks: skate-ui `the_park_browser_opens_moves_selects_and_closes` (data-gated: opened over the pause menu, every
`CommonBrowser` native answered, d-pad and tab shoulders, A selects, a delete refills, B back), `browser_host` tests;
skate-vita tests; the eboot builds.

## Object Dropper: selection outline, free camera (2026-11-01)

| Files | Change | Kind |
|---|---|---|
| vita-render `scene.rs`, `vgl.rs`; `shaders/outline.*.cg`; skate-vita `dropper.rs` | The item in hand (and a held group) drawn with a white outline (owner's retail description: once taken, not while the cursor passes over): its visible pixels marked in the stencil, then the item drawn flat white moved 2 pixels each way where nothing is marked, over everything (retail marks the selection in the stencil and draws its edge with a post effect, `postfx_edgedetectstencilPS` and the `_highlight` shaders) | ours (NOT RETAIL YET: retail's edge width and colour not read) |
| skate-sim `object_dropper/camera.rs`, `object_dropper/mod.rs` | The editor's camera is the record's free camera (owner: it looks around, it does not turn about the cursor): pitch within the free limits (-80 to 60 degrees), starting 20 degrees down; right turns right; a turn moves the cursor along the ground to where the camera now looks (the screen's reticle), the eye stays | ours (NOT RETAIL YET: retail's eye placement not decoded; ours stands above the cursor by the zoomed distance at the start pitch's angle, the cursor at most 1.5 farthest zooms ahead) |
| skate-vita `parks.rs` | Park pictures the right way up (the screen readback is bottom row first) | ours |

Checks: skate-sim `camera_turns_zooms_and_clamps_as_the_records_say` (turns where it stands, the cursor at the screen's
middle, up to 60 degrees), the dropper's data tests; device-checked by the owner.

## Object Dropper: the open world's camera stands still (2026-11-01)

| Files | Change | Kind |
|---|---|---|
| skate-sim `object_dropper/mod.rs`, `object_dropper/camera.rs`, `object_dropper/world.rs`, `physics/live.rs` | In the open world (the phone's Object Dropper) the camera stands where it opens and only looks around (owner, on retail): the left stick and the zoom move nothing, the d-pad still lifts; the cursor goes where the camera looks (the ground under the screen's middle). The park editor's camera still follows the cursor | ours (NOT RETAIL YET: retail's open path, `825CDF30` / `825CC4F8`, resets the camera's angles and sets flags; where it stands the camera is not decoded, ours where it opens) |
| skate-vita `settings.rs`, `vita_menus.rs`, `lab.rs`, `app.rs` | World > "Object Dropper: free camera" (off by default, settings version 13): the open world's camera follows the cursor as the park editor's does | ours |

Checks: skate-sim `the_open_worlds_camera_stands_still_and_looks_around`; skate-vita settings round trip (a version 12
file loads with it off); device-checked by the owner.

## skate.Park S5: New Park (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| skate-ui `fe/park_setup_host.rs` (new), `fe/menu_stage.rs`, `fe/crossbar_host.rs` | Park Setup (FE `0x3A`, movie `skatepark/parksetup`, screen record 58): the C++ keys (`825D28C0`: Up / Down the row, Left / Right its choice, a lot change resets the template, wrapping; A an unlocked lot's template; B back), the refresh state, the `SkatePark` natives `ParkSetup_GetSelectedName` / `GetSelectedThumbnail` (`fe\source\images\skatepark\<thumb>`) / `GetSelectedBar` / `IsSelectedParkUnlocked`; shown after its intro, then ready for keys | ours (retail keys and natives; NOT RETAIL YET: the key sounds, the locked lots' dialogs) |
| skate-ui `fe/menu_stage.rs` | The browser and Park Setup take only the pad's direction codes (`0xC` - `0xF`, as retail's handlers): a d-pad press also sends its AptD* twin, which moved them two steps (device: Down came straight back, two lots never showed) | ours |
| `tools/prepare_menu_screens.py` | Park Setup's thumbnails exported (`data/fe/source/images/skatepark/`, fedynamic.big) | ours |
| `tools/prepare_object_catalog.py` | The lots in retail's order (`world` field `E69A80EE0520102D`, smallest first, `825D1AD0`) | ours |
| skate-sim `object_dropper/world.rs`, `physics/live.rs` | `Session::load_template`: a template's stock layout laid as a saved park; a bare lot (an Empty without a file) as no pieces with its lot's Full start; `Session::park_lots` | ours |
| skate-vita `app.rs`, `fe_menus.rs`, `lab.rs`, `parks.rs` | skate.Park > New Park opens Park Setup with the catalogue's lots (all open on the Vita); a template taken loads its lot and lays it, asking `ID_SKATEPARK_DIRTY_TITLE` / `ID_SKATEPARK_DIRTY_DESC` (No / Yes) over unsaved edits (retail `825D2588`) | ours (NOT RETAIL YET: whether retail opens the editor after, flow `0x76`) |

Checks: skate-ui `park_setup_opens_moves_takes_a_template_and_closes` (data-gated, both key codes a press), the browser
test with both codes, `park_setup_host` test; skate-sim `park_setup_templates_lay_the_bare_lot_and_the_fullpark`;
device-checked by the owner.

## skate.Park: delete question, save wheel (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| skate-vita `app.rs`, `fe_menus.rs` | My Parks' delete asks first (retail `82523BC0`: `ID_COMMON_WARNING_TITLE` / `ID_MEMCARD_PROMPT_DELETE_SKATEPARK`, No / Yes; Yes deletes) | ours (retail strings and order) |
| skate-ui `fe/menu_stage.rs`; skate-vita `app.rs`, `fe_menus.rs` | The autosave layer's save wheel (`Save_EnableTag` / `Save_HideTag`) while a park is written or deleted, over the menus or the game (owner, on retail), up at least 1.5 s | ours (NOT RETAIL YET: the style retail passes; NOT RETAIL: the minimum time) |
| skate-vita `app.rs` | New Park: the skater starts on the board, no editor (owner, on retail) | ours |

Checks: the browser stage test turns the wheel on and off; device-checked by the owner.

## vita-bake sim: the collections check without the hint pairs (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| `tools/vita-bake/src/sim.rs` | The bake's check that sim.pak's collections load as the JSON compares without the loading screen's hint pairs (`FieldArray::text_pairs`, from the 36018e19 resync), which sim.pak's form leaves out on purpose (the ui bake reads them from the JSON). Every bake since that resync stopped there with "binary collections differ from the JSON" and wrote no sim.pak or anim.pak (a user's report). A mismatch now names the first differing entry | ours |

Checks: `vita-bake sim` on the prepared install verifies 6849 collections and writes sim.pak and anim.pak.

## CAC step 0a: the unlock store and the team brand (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| skate-core `unlocks.rs` (new) | Retail's `UnlockablesBackEnd` (`[0x83067074]`): the 13 kinds, the FNV-1 name hash, the granted and content tables (500 each), grant `82503C30` / `82503BD8`, has `82503AE0` (unlock-all byte, `both`), new `82503B60`, the CAC exit's clear `82603358`, the fresh profile `825046B0` (7 characters, 37 gestures), the `.unlock` content files `82505220`, load `82505000` | ours (retail behaviour; NOT RETAIL: a full table refuses a grant, retail writes past the end) |
| skate-core `team_brand.rs` (new) | Retail's `Progression::TeamBrandManagerData`: the four board-sales counters and their sum, cash and cash earned, earn `827CED48` (stats row 62 takes the running total), spend `827CEE00` (never below 0; row 63 takes the price) | ours (NOT RETAIL YET: the stats gate `8250EB08` and the manager's vt+8 check are not modelled) |
| skate-core `extras.rs`, skate-ui `fe/menu_stage.rs` | The Extras grants go out in `Frame::unlocks` (kinds 8, 6, 0); its challenge grants are logged, not stored (retail gives them to the progression manager) | ours |
| skate-vita `progression.rs` (new), `app.rs`, `fe_menus.rs`, `lab.rs` | `ux0:data/SKATEVITA/progression.json` (our format: the granted table and the team brand), loaded at boot over a fresh profile, written by the main thread when changed and on quit; the Extras codes now unlock into it | ours |

Checks: skate-core `unlocks` and `team_brand` tests, skate-vita `progression` tests, the Vita build.

## CAC step 0b: the skater record (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| skate-core `skater_record.rs` (new) | Retail's CAC character (0x5D60 bytes, `CACBackEnd::Data` save `825199B8` / load `82519878`, writer `82DE0738`): the 26 component slots in retail's order (table `0x82FCA0A0`), worn items as (model, material) asset ids, the closet per slot, Edit Skater values (trucks, wheels, stance, style, posture, gestures; labels `825FFE08`), gender, body shape, the 13 colour layers and their keys, the 5 graphics and their adjustments, the 19 morphs; the cleared record (`82DDEBF8` / `82DDE700` / `824FA730`); wear `82DDEEF8`, take `82DDF150`, put away `82DDEF68`, wear new `82DDEDB0`, owns `82DDF060` | ours (retail behaviour; not kept yet: the thumbnail +0x2080, the composed block +0x0000, the per-gender snapshots +0x5CE0) |
| skate-vita `skaters.rs` (new), `app.rs`, `lab.rs` | `ux0:data/SKATEVITA/skaters.json` (our format, 5 records as retail), loaded at boot, written by the main thread when changed; in use = a head worn | ours |

Checks: skate-core `skater_record` tests, skate-vita `skaters` tests, the Vita build.

## CAC step 1: cas.pak (2026-11-02)

| Files | Change | Kind |
|---|---|---|
| vita-pack `cas.rs` (new), `lib.rs` | `cas.pak` layout: kinds `CasPart` (a part's skinned mesh, second UV set, sparse morph targets) and `CasTexture` | ours |
| vita-bake `cas.rs` (new), `main.rs` | `vita-bake cas INSTALL OUT`: from upstream's customiser setup output (`private/customisation`, `tools/asset_pipeline/customiser_setup.py` at `8df32c51`, run on the install): each library model's GLB as a part (480, the skater bake's reader; morph deltas kept only where they move), each base colour and hair opacity image at most 256 x 256 (DXT1, DXT5 for cut-out materials), the 170 tattoos, `cas/library.json` (models, materials with their retail flags, defaults, colours, morph names); every entry read back before writing | ours (NOT RETAIL YET: textures resampled from upstream's full-size PNG decodes, not the retail mips; the 270 logo stamps of `logo_object` not baked; upstream's male default outfit is its own, retail's comes from the `IsDefault` records, `82DDBBB8`) |

Checks: vita-pack `part_and_texture_round_trip`; `vita-bake cas` on the b110 install: 480 parts, 348,896 vertices, 396,201 morph deltas, 2,138 textures (84 MB of texels), cas.pak 112 MB; every LOD0 material of the retail catalog is in it except the 270 logos.

## CAC step 2a: the look without a screen (2026-11-03)

| Files | Change | Kind |
|---|---|---|
| skate-core `skater_record.rs` | `from_retail`: a saved character in the console's layout (`82DE0408`; the disc's `data\cacrecipes`); `Item::NONE` is retail's empty value `0x01678C4862139059` (not (0, 0): `0x830CAB18` is set at run time); colour layers name the item they tint | ours (from the code, checked on all 18 disc recipes) |
| vita-pack `cas.rs` | `merge`: an outfit as one skater mesh (parts in one buffer, morphs applied, one draw per part) | ours |
| vita-bake `cas.rs` | The disc's recipes in `cas/recipes/`, each read before writing; `morph_order` (the vault's target order from upstream's `native.json`) | ours |
| skate-vita `cas_look.rs` (new), `app.rs` | The player's mesh from `cas.pak` at boot: the first saved skater in use, else retail's `SavedRecipeFallbackMale`; `skater.pak` when the pack is absent. `cas.pak` is mounted without the boot hash pass, each entry checked when read | ours (NOT RETAIL YET: the second colour, skin / face / cloth stamps, the hair opacity image, the skin lighting; NPC skaters share the mesh; the neck bind of `9cbfd58c26aeef32` Dynamite Windbreaker differs from the other 479 parts, the first part's binds are kept) |

Checks: skate-core `a_retail_record_reads_field_by_field`, vita-pack `merge_offsets_the_parts_and_applies_morphs`, skate-vita `cas_look` tests; `the_fallback_characters_assemble_from_the_real_pack` (11 parts, about 9,500 vertices, 408 KiB of textures); the Vita build.

## CAC step 2b: retail's composition (2026-11-03)

| Files | Change | Kind |
|---|---|---|
| skate-core `cas_rules.rs` (new) | `Catalog` (the rows' fields, retail's sort and search `82DDB710`, colour tags) and `compose` (`8253F648`): hair by hat state `82540538` / `82DDC250`, the head's material `825406E0` / `82DDCA28`, torso, inner layer and arm skin `82540828` / `82540AE0` / `82540BF8` / `82DDCBA0` / `82DDBE88`, necklace `82540430`, wrist item, leg skin `82DDCCB8`, socks `82540D28` / `82DDCF10`, clean or worn-in shoes, deck and wheels `82DDC350` / `82DDBAD0` / `82540E20`, `RequiresRemovalOfComponents` `8253FD40` | ours (from the code; NOT RETAIL YET: `default_of` without `82DDBBB8`'s filter over several defaults; `82DDCA28`'s stack flag is not read, the rows decide; a blank `SupportsWristItem` is treated as yes from the data; the colour side effects `82DDFBB0` and stamp moves are left to the look's next step) |
| vita-bake `cas.rs`; skate-vita `cas_look.rs` | `cas/rules.bin` (LOD 0 rows and colour tags); the player's mesh draws the composition with the worn-in materials, not the worn slots (device: the inner torso showed under the tank top) | ours |

Checks: skate-core `cas_rules` tests; `the_composition_matches_every_recipe_on_the_disc`: all 18 recipes against retail's own composed blocks, every slot, the 5 demo recipes' decks excepted (clean under worn-in shoes and wheels).

## CAC step 2c: hair's coverage (2026-11-03)

| Files | Change | Kind |
|---|---|---|
| `shaders/skin_hair.vert.cg`, `shaders/skin_hair.frag.cg` (new), vita-render `scene.rs` | `Scene::load_look`: hair drawn with its opacity map's red on the second UV set, cut at 0.5, double-sided, after the masked draws (`cac_hair_defaultPS`, from upstream `customiser_material.rs`); the base colour's alpha is specular data and cut nearly all the hair away (99-100% of its texels are below 0.5) | ours (NOT RETAIL YET: the retail hair shader's lighting; an NPC fading shows no hair) |
| vita-pack `cas.rs` (`Look`), vita-bake `cas.rs`, skate-vita `cas_look.rs`, `app.rs` | The second UV set and opacity maps reach the renderer; hair's base colour baked DXT1 | ours (glasses: retail's `cac_alpha` blends; cut at 0.5 here, which hides them, until the Accessories menu) |

Checks: vita-pack `merge_offsets_the_parts_and_applies_morphs`; `the_fallback_characters_assemble_from_the_real_pack` (hair has its opacity map); the Vita build.

## CAC step 3, slice 1: the customisation screen, Edit Skater and Edit Style (2026-11-03)

| Files | Change | Kind |
|---|---|---|
| skate-core `cac.rs` (new) | FE 15's logic: retail's 115 items (constructor `825F4B98`) and 37 menus (`0x8302FA10`, lists `0x83026778`), the menu stack and cursors, the natives' answers, Left / Right / Back (`825FC7E8`), select (`825FE3C0`), leave (`825FC768`, `826008C0`: Edit Style's gestures reach the record there; its A accepts on any row, it has no B); sliders step 0.1 in 0 to 1, bands at 0.35 and 0.75, selectors wrap, gestures cycle the unlocked ones | ours, from the code (NOT RETAIL YET: the shops' rows do nothing; the gesture preview and camera moves; the fade around the screen; row sounds are stand-ins) |
| skate-ui `fe/cac_host.rs` (new), `fe/menu_stage.rs`, `fe/crossbar_host.rs` | The `CAC_*` natives, FE 15 (`e0e6f052f6724f7d`, movie `cas/createskater`) opened, keyed and closed; `MenuStage::open_cac` / `take_cac` | ours |
| `tools/prepare_menu_screens.py` | The movie exported with the Vita's roots | ours |
| skate-vita `vita_menus.rs`, `fe_menus.rs`, `app.rs` | `My Career Team` in Free Play's Single Player tab opens FE 15 on the player's record (owner, 3 Nov; retail reaches it through the career's team screens, FE 67) | ours (NOT RETAIL: the row in this mode, no team screen) |
| skate-vita `skaters.rs`, `lab.rs`, `app.rs`; skate-sim `physics/live.rs` | The record's Edit Skater values reach the simulation as the customiser's profile (`sim_profile`, `Session::set_profile`), from boot and when the screen closes; the record is saved in `skaters.json`. So a new skater now rides retail's defaults: goofy, style 3 (Aggressive), posture Default, trucks and wheels 0.7 | ours (changes the Vita's skating from the stock skater's regular and Standard, as retail; the oracle is unaffected, it sets no profile) |

Checks: skate-core `cac` tests; skate-ui `the_customisation_opens_edits_a_skater_and_closes` (the real movie: every `CAC_*` native answered, rows, sliders, selectors, Edit Style, exit); skate-vita `the_sim_reads_the_records_style_values`, `the_vita_layout_and_settings_round_trip`; the Vita build. Data: menu set re-exported at `8df32c51` (58 movies), ui.pak 50 MB (`ui.pak.pre-cac` kept).

## CAC step 3, slice 2: Back Alley Pete's (2026-11-03)

| Files | Change | Kind |
|---|---|---|
| skate-core `cac.rs` | Menus 17 to 29: page groups (`+0x177C`: info panel and banner, `SetState(51)`, the undo point `82538E78`), Pete's rows (facial hair for a male skater only), each row's camera (`825F4B98` +0x60) and morph (+0x58); the hair, facial hair and brow lists (`82603480` with the filters `825F3CD0`, `825F3F38`, `825F3DA8`, brows sorted `82630DF8`, the row without hair first for a male skater, `82604188`) stepped by Left / Right and worn at once (`825375C0`, `825377E0`), their labels (`825FFE08`); colour rows (`82603E98` zones, `82600530` no wrap, `82538060`: hair also on layers 7 and 8, skin on layers 2 to 5, eyes wear the eyes of the colour's tag `82DDC078`), `CAC_GetColours` (`825A77D8`); morph sliders held (`825FBAE8`: dead zone 0.1, 0.01 a tick), shown 0 to 122 (`825FFB18`), body size as fat and thin (`825FB490`, `825FB5B8`), weights through the row's limits (`8253CD18`, `82536B10`); presets (`825FC7E8` item 0x5F, `82604208`, custom is the group's undo point, picking a skin or eye colour leaves the preset); undo rows (`825FE3C0` 0x60, 0x61); A accepts any page (`825FE3C0`'s last switch); the gender row asks (`82604698`) and switches; the keys wait for the mesh (`+0x1800`) | ours, from the code (NOT RETAIL YET: a gender switch takes the disc's fallback character instead of building one from the defaults (`8253D470`), and each gender's character is kept only while the screen is open; the step is per 1/30 s of real time; the preview poses) |
| skate-core `cas_rules.rs` | `EyeColour` field; the page lists, `full_hair_of`, `eyes_of_colour`, `row_text`; `Vault` (zones, colours, morph limits, presets, cameras) | ours |
| vita-bake `cas.rs` | `cas/vault.json` from the install's `native.json`: zones with their colours in order (`cac_colour_zone`, `cac_colour`), `cac_morph_params` (record index +8), `cac_presets`, `cac_camera` | ours, data |
| skate-vita `cas_look.rs`, `app.rs`, `fe_menus.rs`; skate-ui `fe/menu_stage.rs`, `fe/cac_host.rs`, `fe/crossbar_host.rs`; vita-render `scene.rs` | `Builder` keeps the parts and textures it read; the screen's skater is rebuilt at each change (clean materials) and once more in the game's when it closes; the old mesh is freed; the preview draws the skater alone through the row's `cac_camera` (eye, target, field of view) placed on the skater; the stick or d-pad holds a slider; the gender popup | ours (NOT RETAIL YET: plain backdrop, the paused game's pose, the camera turned to face the skater from the game camera's side) |

Checks: skate-core `cac` tests (lists, colours, sliders, presets, undo, gender); skate-vita `the_screen_data_reads_from_the_real_pack` (data-gated: 10 zones, 19 morphs, 20 presets, the head camera); the existing customisation tests; the Vita build. Data: `cas.pak` rebaked (114 MB, with `cas/vault.json`).

## Small fixes: phone rows, park editor camera, Challenge Map layouts, volume boxes (2026-11-06)

| Files | Change | Kind |
|---|---|---|
| skate-data `retail_collision.rs`, tests | `locate_clusters` skips surfaceless volume meshes as `visit_clusters` does. District collision was built with them: DownTown had two solid invisible boxes, one around the Kube Tower landing (University and Industrial have none). The DownTown pack must be baked again. | Fix |
| skate-vita `retail_hud.rs`, `app.rs`, `fe_menus.rs`; skate-ui `apt_scene.rs` (`label`), `apt_text.rs`, `menu_stage.rs`, `retail_menu_movies.rs` | The phone's Object Dropper row is lit when the catalogue is installed (retail `hudphonelist` greys it only when it cannot open). In a skate.Park the panel says Edit Park and has a Reset All Props row on Y, laid from the menus' font and retail strings to match the panel's own rows; the plain text line is gone. NOT RETAIL YET: rows laid on the panel, not the phone movie; the Y row's icon is the Vita's Triangle. | Ours, retail strings and font |
| skate-sim `object_dropper/mod.rs`, `camera.rs`, `world.rs`, `camera/world_query.rs`, `physics/park_edit.rs` | The park editor's camera against the map: each move of the eye is swept at retail's radius (`82886500`, 0.4 m at 0x82181B90); a clear move goes; stopped with an item in hand it comes in along the line to the cursor, with none it slides, else it stays (`82886CC8`; `**(+0x1670)` is the cursor's held item). The rows of the static world before the layout's are the map's, so placed items and layout pieces let it through (owner, on retail; retail's collision layers are not decoded). NOT RETAIL: a floor or roof in the way, or anything in the way of a mostly vertical move, does not hold the eye; it starts on the cursor's side of a wall; the spot it wants is kept out of the ground. | Retail in part, owner |
| skate-sim `object_dropper/camera.rs`, `mod.rs` | The cursor follows any drop down (it stayed up off a tall edge), keeps its height below a surface it pressed through when that surface changes, and D-pad Down goes through placed items to the first of the map's surfaces. With nothing held, Down with the cursor as low as it goes lowers the camera straight down to 0.8 m over it and Up takes it back first. NOT RETAIL: retail's free camera has distance 0 (`82886CC8`, 0x82165A10), standing at the cursor; ours keeps a cursor ahead of it and gives the same result. | Owner, retail read in part |
| skate-sim `object_dropper/world.rs`; skate-vita `app.rs`, `parks.rs`; vita-bake `catalog.rs` | A Challenge Map skate.Park row lays its layout when taken on the map it is on (Basic and Full of PCU Training only respawned), asking first over unsaved edits as New Park does. The bake adds `park_worlds` and their stock layouts to catalog.pak (`startpark_progression`); without them those rows respawn as before. | Ours |

Checks: dropper tests pass (44), with data tests on all four parks: `the_camera_comes_down_off_what_it_opened_on` (1,269 starts: cursor and camera not left up, not underground; 14 underground on the first park before the fix), `the_camera_stops_at_the_map_and_passes_what_is_placed`, `the_challenge_maps_basic_row_lays_its_layout`, `label_matches_the_marker_panels_row`. Device-checked by the owner 2026-11-06. `embedded_static_rwcm_hits_distinct_actor_query_ids` still fails, as recorded before this work (mesh metadata; not re-run on main here because the data files it needs are not in a clean checkout).

## CAC step 3, slice 2b: the preview's set, stand and turn; the colour swatches (2026-11-07)

| Files | Change | Kind |
|---|---|---|
| `tools/cas_set.py` (new) | Exports retail's customisation set `DIST_CreateSakter` (`miscload.big`: concrete floor and wall, floor at y 200) with the reference checkout's `scene_clips.export_set`, decal and alpha-tested meshes kept, as `private/customisation/CreateSakter.skate` | ours, run on the user's disc |
| vita-bake `cas.rs`, `map.rs` | `cas/set.map` (the set as a map pack, `map::set_pack` shared with the Trick Guide's), `cas/anim/cac_edit_<gender>.abin` (the stands), the vault's `cac_body` and `cac_posture` rows | ours, data |
| skate-data `scene_clip.rs` | A bank's clip by name (`parse_named`): the stands share one bank | ours |
| skate-core `cac.rs`, `cas_rules.rs` | `Preview`: the page's camera row, the skater's spot and heading (`cac_body` standing: (-1, 0, -7.05), 260 degrees, 82532800), the posture's stand (82539688, `cac_posture`); the triggers turn it (825FBAE8 dead zone 0.02, 8253B618: 0.1 rad a tick per unit), the turn starts over at each page group (82536818); `Camera::STAGE` (the set's floor, y 200) | ours, from the code and data (NOT RETAIL YET: cameras cut between rows; no blend between stands; no gesture demos) |
| skate-vita `cac_preview.rs` (new), `app.rs`, `fe_menus.rs`, `trick_demo.rs`; skate-ui `fe/menu_stage.rs` | The set in the demo slot while the screen is open, the stand playing (its TRAJECTORY bone's quarter turn taken out: the character's own transform places it), drawn through the camera row; the pause capture held while the preview draws; a held slider rebuilds the skater at most every 150 ms | ours (NOT RETAIL YET: the set's sky, sun and fog) |
| skate-ui `fe/object_dropper_host.rs` | `Game.SwatchRenderer_*` (825A5FE8, 825A6038, 825A6178) answered on every screen, colours 0 to 1 as given (825A6038 reads integers or numbers): the customisation's colour rows had no swatches | ours |
| skate-vita `audio.rs` | `start_audio` is Vita-only again (the host tests did not build) | ours |

Checks: skate-core `the_preview_stands_on_the_body_row_and_the_triggers_turn_it`; skate-vita `the_skater_stands_on_the_set_in_front_of_the_camera` (data-gated: on the floor, standing, 2.8 m ahead of the standing camera, facing it); all crate tests; the Vita build. Data: `cas.pak` rebaked (120 MB, with the set and the stands).

## CAC step 3, slice 2c: the team screen (2026-11-07)

| Files | Change | Kind |
|---|---|---|
| skate-core `team.rs` (new) | FE 67's logic: the career team's cards (82651E50: the selection wraps over the members), a member's options (825C39E8, labels 0x83025ECC: Edit Skater, Change Name, Import Skater, none on a locked card or the logos), B / Y / X (82651EE0: back or close, the logos, the team's name), select (82651C70), the empty-name warning when shown (82651A48, popup 0x12E), names to 16 characters (826397D8) | ours, from the code (NOT RETAIL YET: no logos listed, their textures not baked; no member photos; Import Skater does nothing) |
| skate-ui `fe/team_host.rs` (new), `fe/menu_stage.rs`, `fe/crossbar_host.rs`, `fe/mod.rs` | The `TeamManagement` natives (registrar 825C3498: GetTeamData, GetSelectedTeammateData, GetEditSkaterOptions, the logo calls) and `Game.OnMenu*`; FE 67 (`3823e2a9a554d38a`, movie `TeamSkater_Selection/team_management`) opened, keyed (AptOption 4 = Y, AptMisc 5 = X), closed; the warning as the game's popup; `MenuStage::open_team` / `team_named` | ours |
| `tools/prepare_menu_screens.py` | The team movie exported with the Vita's roots | ours |
| skate-vita `vita_menus.rs`, `app.rs`, `fe_menus.rs`, `progression.rs` | My Career Team opens the team screen (retail's route; the 3 Nov stand-in opened the customisation directly); its Edit Skater opens the customisation over it; X and Change Name open the system keyboard; the team's and the player's names saved in `progression.json` | ours (NOT RETAIL: the player's name starts as "Player", retail's is the profile's) |

Checks: skate-core `team` tests; skate-ui `the_team_screen_opens_shows_the_team_and_closes` (the real movie, data-gated: every TeamManagement native answered, the warning, its OK asks for the name, Y and B); FE_HASH unchanged `3bc34026d85cc590`; the Vita build. Data: menu set re-exported (59 movies), ui.pak 51 MB (`ui.pak.pre-team` kept; baked with `../game_data/ui-screens-fad`).

## CAC: retail's character shading on the created skater (2026-11-07)

| Files | Change | Kind |
|---|---|---|
| vita-bake `cas.rs` | The library keeps each material's shader family and the family's nine `m_params` rows once (`shaders`; upstream `customiser_lighting.py`, from the vault), and the characters' ambient light (`default_sh`, upstream `character-lighting.json`) | ours, data |
| vita-pack `cas.rs`; skate-vita `cas_look.rs`, `app.rs` | `Lighting` per material of a look; the ambient light set on the scene | ours |
| `shaders/skin*.cg`; vita-render `scene.rs` | Retail's character shading on a created look's materials (upstream `retail_character_common.wgsl` `shade_character`): the light's colour x N.L, the SH ambient light by its weight, the rim; hair with its own response; the gain and the scene's exposure (2.5), the colour linear (texture and tint squared, the tint from sRGB) through the parks' retail tone curve. Per vertex, as the old N.L; other skins (stock skater, cars) keep the old lighting | ours, port of the reference's (NOT RETAIL YET: no specular; one light direction, the scene's, not each place's; the ambient light is the default, not the place's probes) |

Checks: skate-vita `the_fallback_characters_assemble_from_the_real_pack` (every part shaded, hair as hair, the ambient light present); the Vita build. Data: `cas.pak` rebaked (121 MB, library.json 994 KiB).

## CAC step 3, slice 3a: Slappy's (2026-11-07)

Research of 7 Nov 2026 in the TU3 code (docs/customization-survey.md, "Slappy's"). TU3's shop has no cash: the cart, the
Receipt screen (FE 16) and the wallet are unused leftovers (owner checked retail), so items are gated by the locks only.

| Files | Change | Kind |
|---|---|---|
| skate-core `cac.rs` | Slappy's menus 1 to 3 (page group 0) and the thumbnails page (menu 10, movie state 1): each category's class (825F4B98 +0x14: hats 0x12, T-shirts by `TopType` tshirt / ls_tshirt 825F3AC8, button shirts / hoodies / jackets / sweaters 825F3A58, pants 0xF, shoes 5, socks 0x11 without `tiny` 825F3D78, glasses, wrist, boards, trucks, wheels, necklaces, rings), camera (+0x28) and pose (+0x30: wrist, wheels, rings); the title (825A7190, +0x1788); the list (82603480): the packs' inventories and the vault's hidden unlocks left out until granted (825F33A0, 825F35A8, 825F3960), the worn row first and the remove tile on the slots that can be empty (82600AF8, 82541008); the tiles' natives: state and icon (825FF5E8, 825FF4C8: owned, locked 825F46C8, dlc, none), the name (825FF160 with 82605528), the unlock text (825FF3E0), new (825F4160), the thumbnail (825FF7D0); a highlight tries the tile on after 500 ms (825FEDB8, 825FBAE8, 825FEEA0) without touching the record, leaving the page shows the record again (826008C0); picking (825FD9F0): locked sounds `core_error`, else worn and kept in the closet (825375C0) unless a variant is worn, state 53, back to Slappy's; the remove tile takes the item off (825377E0: the outer torso shows the arms' bare top, 82DDBE88); B on Edit Skater asks `ID_CAC_EXIT_CAC_CONFIRMATION` first (825FC768, 82603290, 82604748); the key handler returns whether it took the key (825FC7E8), the movie gets the rest | ours, from the code (NOT RETAIL YET: Wear Styles (menu 30), the filters (31, 32) and the brand logos (825FFA38) come in slice 3b, an item that would open Wear Styles is worn as it is; the first-visit tips (825FAA48); the DLC packs: none installed, so DLC rows are hidden) |
| skate-core `cas_rules.rs` | The shop's fields (`IsColourizable`, `IsDefaultWearStyle`, `IsLogoable`, `DlcID`, `ManufacturerID`, `SponsorUnlock`, `StyleSubcategory`, `TopType`, `Unlock`); `shop_rows` (825368A8), one row per style (82539188), the brand order (826035F0: colourisable or logoable first, by brand, then `skate`, then `no_brand`), `variants` (82538D38 with 822FE954), `same_style` (82DDB908), `part_names` (82605528), `thumbnail` (82604958), `removable` (82541008's table), `bare_top`; `Vault` hidden unlocks | ours, from the code |
| skate-core `eastl_sort.rs` (new) | The executable's sort (EASTL introsort: 82630CF0, 82631A60, 82631C38, 82632810, 82632EE8): not stable, so equal brands come out in retail's order only through the same procedure | ours, from the code |
| `tools/cas_thumbs.py` (new); vita-bake `cas.rs` | The shop's thumbnails from `fedynamic.big` (`data/fe/cas/`, the part folders and `general`): retail's DXT5 128 x 128 blocks, untiled and byte-swapped with the reference checkout's RX2 parser, not compressed again; packed as `cas/thumbs/<name>.tex` (1,652, 26 MB); `cas/vault.json` gets `cac_hidden_unlocks` (the two promo inventories) | ours, run on the user's disc |
| skate-ui `fe/cac_host.rs`, `fe/crossbar_host.rs`, `fe/menu_stage.rs` | `CAC_GetThumbnailFileName`, `CAC_IsPartNew`, `CAC_GetItemUnlockHALID`, `CAC_OnThumbnailSelect`, `OnMenuHilight`, `CAC_GetInfoPanelType` by row, `CAC_GetDescriptionText` naming parts through the string table, `CAC_GetReceiptBalance` empty (825A7BF0); the try-on wait ticks per frame; the exit question as the game's popup; the screen's look is the record with the try-on | ours (NOT RETAIL YET: `CAC_GetSponsorLogoFileName` answers `no_image`) |
| vita-render `apt.rs`; skate-vita `fe_menus.rs` | A tile's picture is read from cas.pak when drawn (at most three a frame) and uploaded compressed, then freed as soon as no tile draws it | ours |
| skate-vita `settings.rs` (version 14), `vita_menus.rs`, `app.rs` | World > Customisation: unlock all (retail's unlock-all byte +0x24, owner decision 2 Nov); closing the customisation clears the clothing unlocks' new marks (82603358) and saves the progression | ours |

Checks: skate-core `cac` tests (brand order, locks and new marks, hidden promo, try-on, wearing, the bare top, socks
and shoes, the wrist pose) and `eastl_sort` tests; skate-ui `slappys_lists_thumbnails_tries_on_and_wears` (the real
movie, data-gated: the list, the tiles' pictures requested, the try-on after half a second, A wears, the exit question)
and the updated customisation and team tests; skate-vita `slappys_pages_list_rows_whose_thumbnails_are_in_the_pack`
(the real cas.pak, both genders, with and without unlock-all: every page lists rows, each tile's picture is in the pack);
FE_HASH unchanged `3bc34026d85cc590`; the Vita build. Data: `cas.pak` rebaked (147 MB with the thumbnails;
`cas.pak.pre-slappys` kept).

Device run 1 (8 Nov): the tiles were empty, the stage dropped named images the menu set lacks; fixed (`CAS_THUMB_PREFIX`
kept, the real-movie test checks the tiles are drawn). Run 2: a jacket named "Stripes" without picture and drawn wrong:
vita-bake made a row of every material group of a model, and a later group is a fixed material of another part of the
mesh (`defaultShadingGroup1`, and `lambert1` on a female head). Retail's (model, material) table in the disc's `.recipe`
holds all 4,593 first-group variants and neither of those two [data]: `rules.bin` now has the first group's rows only.

## CAC step 3, slice 3b: Slappy's Wear Styles, retail's clothes colour (2026-11-08)

Research of 8 Nov 2026 in the TU3 code and the disc's shaders (docs/customization-survey.md; notes "Slappy's 3b survey").
TU3 never opens Slappy's filters (menus 31, 32: no row or call enters them, the chosen filter +0x1794 is only stored,
`CAC_GetFilterText` is "#") and never fills the brand list +0x17F0, so a sponsor logo is always `no_image`
(825FFA38 > 82604070): neither is ported, the logo answer was already retail's.

| Files | Change | Kind |
|---|---|---|
| skate-core `cac.rs` | Wear Styles (menu 0x1E): a pick of an item with colours, a logo or several variants opens it (825FD9F0) and wears the item there (nothing when a variant is worn; a deck of the worn deck's style keeps the worn one); its rows (82600AF8 0x1E): colour (`IsColourizable`), style (more than one variant, not decks: the variants by `ModelName`, 82603CB0, on the worn one 82604188), Add Graphic (the top's 0x64, else 0x67) and Remove Graphic (logoable); the deck's title `ID_CUSTOM_EDITDECK` (825A7190); the style row's text `ID_CAC_WEAR_STYLE_OPTION_%d` (825FFE08) and its Left / Right wrapping and wearing (825FC7E8 item 0x63); the colour row's zone by the item's slot (82603E98, 825416A8) with Pete's colour stepping; any row accepts back to Slappy's (825FE3C0 case 0x1E); colour layers of the clothes' zones name the worn item (82538060: hat 0, outer torso 9, socks 10, pants 12) and a deck colour wears the deck of that colour (zone 11, 82DDC160) | ours, from the code (NOT RETAIL YET: Add Graphic does nothing until the Graphics menus; Remove Graphic has nothing to remove) |
| skate-core `cas_rules.rs` | `DeckColour` field; `variants_by_model`, `colour_zone` (825416A8's table), `deck_of_colour` | ours, from the code |
| skate-vita `cas_look.rs`; vita-pack `cas.rs`; vita-render `scene.rs` | A clothes colour layer's colour goes to the skin shader as a linear factor (`Lighting::linear_tint`): retail's cloth pixel shaders (`cacstamp_shift_defaultPS`, `cac_cloth_defaultPS`, `cacstamp_cloth_defaultPS` in `shaders_final.big`, read with a research-only Xenos disassembler) multiply the squared diffuse by `i_modulateColor1`, then lay the decals over it; the colour is the vault colour's first vector (values above 1 on the disc, zero second vectors) | ours, from the disc's shaders (NOT RETAIL YET: the decals, the logos' stamps, come with the Graphics menus) |

Checks: skate-core Wear Styles tests (colour row tints the worn tee, the style row wraps and wears, a deck is Edit Deck,
its colour wears the deck of that colour, Add Graphic waits); skate-ui `wear_styles_opens_on_a_colourisable_item_and_its_colour_row_tints_it`
(the real movie, data-gated); skate-vita `wear_styles_colours_tint_the_item_and_every_deck_colour_has_a_deck` (the real
cas.pak: all 10 deck colours have a deck, a colourisable top opens Wear Styles with the zone's swatches); all crate
tests; FE_HASH unchanged `3bc34026d85cc590`; the Vita build. Data: `cas.pak` rebaked with `DeckColour` (147 MB).

## CAC tattoos, slice 4a: the pages and the placement (2026-11-09)

Research of 8-9 Nov 2026 in the TU3 code (notes "Tattoos survey", "Placement maths", "Placement flow", "Adjust pages"). 4b
(the decal drawn on the skin) follows.

| Files | Change | Kind |
|---|---|---|
| skate-core `stamp.rs` (new) | Retail's placement maths: the matrix of a placement (82C2E3A8: offset, centring, turn, scale `(s, 2 s)`, centring back; the shader's two rows are its columns 0 and 1, 82784B88), the fit test (82C2EBD8: the picture's four corners taken back through the inverse must lie in the part's rectangle), the step (82C2E698: add to one number, scale up to 15; if it does not fit, the first corner out moves the across offset and then the up offset by its overflow and 0.001; then the scale is multiplied by 1.8751249 until it fits), the start table (0x830442B8, male and female per location 0 to 11), the locations by region (0x83044438 - 0x830444F8), the rates (rotate 0.01, scale -0.1, across -0.005, up 0.005; dead zone 0.01, 825FBAE8) | ours, from the code (ours: the shrink loop stops after 40 turns; retail loops until it fits and its rectangles always allow it) |
| skate-core `cas_rules.rs` | Fields `TattooCategory` (+0xE8), `StampUVConstraintQ1..Q4` (the target's rectangles, the step function's w4..w7), `StampBorderConstraint` (a stamp's bounds), `IsTattooViewingChoice`; `tattoo_rows` (8253E4D8 tattoo mode with 8253EC90: Misc rows in catalog order, none containing `logoEmpty` or starting `logo_`, `team_logo_`, `team_brand_logo_`, in the category's text, rows without one only in the category that takes them), `stamp_name/label/thumbnail/bounds/rect`, `tattoo_pants`; the vault's `tattoo_categories` (`cac_tattoo_category_order` `default`, each `cac_tattoo_categories` row's text and untagged flag) and `stamp_zones` (the zones' cameras, 8253E018) | ours, from the code and data (inferred: the pants worn while the lower body is placed are the rows flagged `IsTattooViewingChoice` of the skater's gender; retail's filter objects 82304668 / 82304680 are not decoded) |
| skate-core `cac.rs` | Pete's rows 19 and 20 open the region pages (4, 5); a region of a body that has a tattoo asks first (825FE3C0, popups 82604618 / 82604658); the region sets the adjust word (+0x10, +0x14), clears the placement, picks the region's camera and pose (0x83044548 - 0x83044608 resolved to vault keys), takes the top off (825FB718) or wears the viewing pants (825FB8C8), then the categories (6, no Back); a category opens the stamps (0xB: the remove tile first, the stamp zone's camera); the remove tile clears the tattoo and goes back to Pete's with the clothes on, a stamp starts at its location's table row and opens the placement page (7, 8); there A goes back to Pete's with the clothes on, X starts over, Y puts the top or pants on and off, B goes back a page; the turn, scale and offsets move a little a frame (825FBAE8); a cleared record has no region (-1) and the placement (0, 1, -1, -1) in each slot (825315E8) | ours, from the code (NOT RETAIL YET: the record's graphic entry for a tattoo (name, three 64-bit values, flags) is ours, retail's layout of the stamp task's result is not traced; nothing is drawn on the skin until 4b; the stamp task's wait on the mesh is our rebuild wait) |
| skate-ui `menu_stage.rs` | The new keys (A, X, Y on the customisation), the pad's bumpers and sticks into the placement page (`TopLeftShoulderHeld`, `ManualLStickY`, `ManualRStickX`, `ManualRStickY` of config/input.cfg), the two change questions (`ID_CAC_UPPER_TATTOO_CHANGE_CONFIRMATION`, `ID_CAC_LOWER_...`) | ours, from the code |
| `tools/cas_thumbs.py`, `tools/vita-bake` `cas.rs` | The stamps' pictures (`fe/cas/logos/logo_object_tattoo_*`, 182) with the thumbnails; the vault's tattoo categories and stamp zones | ours |

Checks: skate-core stamp tests (matrix, inverse, fit, step, caps, start table) and the tattoo tests of the screen; skate-ui
`the_tattoo_pages_open_on_the_real_movie_and_place_a_stamp` (the real movie, data-gated: regions, categories, stamps, the
placement page, sticks, X, A); skate-vita `the_tattoo_categories_list_stamps_whose_pictures_and_decals_are_in_the_pack` (the
real cas.pak: 75 + 44 + 60 stamps, every picture in the pack). Data: `cas.pak` rebaked (150 MB; 1,834 thumbnails).

## CAC tattoos, slice 4b: the tattoo drawn on the skin (2026-11-09)

| Files | Change | Kind |
|---|---|---|
| `shaders/skin_decal.frag.cg`; vita-render `scene.rs` | A skin program with the second UV set and a decal on unit 1: the base colour times `1 + (decal.rgb - 1) * decal.a` (the upstream note on `cacstamp_skin_defaultPS`), the decal's coordinates the second UV set taken through the two rows of `Placement::custom_graphic` (retail's vertex shader dots `(u2, v2, 1)` with `i_customGraphic`, 82784B88); outside the picture no decal. The rows are set each frame (`Scene::set_decal_rows`), so moving the tattoo rebuilds nothing; a pick or a removal rebuilds the mesh once | ours, from the code and the shaders' disassembly (NOT RETAIL YET: lit with the skin's own shading, retail stamps into the skin texture first) |
| vita-pack `cas.rs`; skate-vita `cas_look.rs`, `app.rs`, `fe_menus.rs`; skate-ui `menu_stage.rs`; skate-core `cac.rs` | The look carries each material's tattoo slot and the slots' pictures (the library's `tattoos`, baked since 4a); the upper tattoo lies on the bare top while the top is off and the lower on the legs; `Cac::decal_rows` | ours (NOT RETAIL YET: with the top on, retail's stamp target is not traced, so the upper tattoo is not shown on the arms under a shirt) |

Follow-up (2026-11-09, after the first device check of 4b): the nine uncategorised `tattoo_diffuse_N` stamps that the first
category lists (8253E4D8) have a `decal` texture the reference customiser setup does not decode; `tools/cas_stamps.py`
decodes them (the reference's RX2 reader) into `extra-tattoos.json`, which `vita-bake cas` adds to the library's tattoos
(179 stamps drawable). With the top on again the upper tattoo lies on the arms' skin with the same placement (NOT RETAIL
YET: retail's target for a worn top is not traced); the decal rows come from the record at every look load, so the
in-game skater keeps them after the screen closes. They are saved with the skater in `skaters.json` (our format; the
tattoo's graphic entry layout is ours, not retail's).

## CAC graphics and the glasses blend, slice 5 (2026-11-09)

Research of 9 Nov 2026 in the TU3 code (825FE3C0 items 0x64 to 0x72 and menu 0x21, 825FD9F0 on menus 0xD / 0xE, 825FAAF0
completions 8, 0xB, 0xC, 825FC7E8 keys on menus 0x22 to 0x24, 825FBAE8 sticks, 82600AF8 menus 0xD and 0xE, 8253E228 the
zones, 8253E4D8 flags).

| Files | Change | Kind |
|---|---|---|
| skate-core `cac.rs` | Wear Styles' Add Graphic: a top asks its location first (menu 0x21: front, back, left arm, right arm; the adjust word +0xC, the start from 0x830442B8 at the location, the pose and camera of 0x830445C8 / 0x83044528 resolved to vault keys `front`... and `custom_shirt_*`), then the categories (0xC: Brand, Team; no Back); a deck or a hat goes straight to them; Brand lists the Misc rows not starting `team_logo_`, `tattoo_` or `team_brand_logo_`, Team the ones not starting `logo_`, `tattoo_` or `team_brand_logo_`, none holding `logoEmpty` (8253E4D8 with 8253EC90); a logo becomes the item's graphic at its start (a board's and a hat's only location 2 and 3) and opens the item's placement page (0x22 shirt, 0x23 board, 0x24 hat); there A goes back to Slappy's, X starts over, B back a page, the sticks and bumpers move it on the worn item's rectangle; Remove Graphic clears the item's placement and graphic; the shirt's graphic is kept while the top is off for a tattoo (825FB718); a graphic entry's slot byte is the adjust index + 1 (shirt 1, upper tattoo 2, lower tattoo 3, board 4, hat 5; 825FB718 tests for 1) | ours, from the code (NOT RETAIL YET: the entry's name and three 64-bit values are ours; the first-visit tips (825FAA48) are not ported; Team skips the user-content logos) |
| `tools/cas_stamps.py`, `tools/cas_thumbs.py`, `tools/vita-bake` `cas.rs` | The 233 logos' pictures (the `diffuse` channel of each logo material: the picture with its alpha; the `decal` channel is a darker copy) are decoded and baked as DXT5 into the library's `logos`; all 430 logo pictures of `fe/cas/logos/` are exported as thumbnails (2,082 in all) | ours |
| `shaders/skin_decal.frag.cg`; vita-render `scene.rs` | The decal program takes five placement slots and a mode: a tattoo multiplies the skin, a logo lies over the base colour by its alpha (the cloth shaders lay their decals over the same way; NOT RETAIL YET: the squared linear diffuse and the colour modulation of the cloth shaders are not applied to the logo) | ours, from the disassembly |
| `shaders/skin_blend.frag.cg`; vita-render `scene.rs`; skate-vita `cas_look.rs` | The glasses' lenses (retail's `cac_alpha`) blend by the base colour's alpha instead of being cut at 0.5: a created look's blended materials are drawn last with blending and no depth write, double sided | ours, from the code |

Checks: skate-core tests of the graphics flow (a deck's and a shirt's pages, Remove Graphic); skate-ui
`a_decks_graphic_pages_open_on_the_real_movie` (the real movie, data-gated); skate-vita `the_tattoo_categories_list_...`
(the real cas.pak: 182 brand and 42 team logos with pictures and decals, a deck, a hat and a shirt build with their decal).
Data: `cas.pak` rebaked (157 MB).

Follow-up (first device check of slice 5): 176 logos (`logo_*_colour_mat`, `_bw_mat`) share a 128 x 128 placeholder arrow as
their `diffuse` texture; their picture is the material's `decal` channel, which `tools/cas_stamps.py` now takes for them
(`cas.pak` 164 MB). The coloured variants' decal is white with the logo's alpha and the black-and-white ones black: retail
probably tints them (NOT RETAIL YET: not traced), so they draw as the decal says.

## Park save wheel and input freeze (8.3, 10 Nov 2026)

| Files | Change | Kind |
|---|---|---|
| skate-vita `lab.rs`, `app.rs` | Save Park from the pause menu is answered by the sim thread while paused (the paused world does not tick, so the park's bytes can be taken at once); before, the request waited for the pause to end, so the save wheel appeared only after the menu closed. While a park is written or deleted (the wheel is up) the pad reads neutral for the game (`input_frozen`) and for the menus and the teleporter prompt, so nothing can be done while it spins | ours (the owner's report on retail: the wheel shows while it saves and deletes; the wheel's minimum time stays ours) |

## Resync to PR #52 head `3d14a7bb` (Phase 8.1, 10 Nov 2026)

Upstream PR #52 moved 81 commits past `8df32c51` (it includes `c9c121c5`). Method: files equal to upstream's old version (comments aside) copied whole; the ones we changed three-way merged; the Bevy-side ones ported by hand.

| Files | Upstream work | Kind |
|---|---|---|
| skate-core `living_world/**` (peds `object_flee`, `scatter`, `anim`, `avoid`, `brain`, `chase`, `flee`, `obstacles`; `ai_signals`, `path_follow`, `replay`, `skaters`), `player/wipeout/{air, common, mod}.rs`, `player/ghost.rs`, `replay_buffer.rs`, `menus.rs`, `trick_guide.rs` | peds' motion graph, dodging, steering, object / vehicle flee, scatter alarm; NPC line ends and take-offs; wipeout closing limits; new menu facts | verbatim; `common.rs` keeps `madd` |
| skate-core `living_world/dmo.rs` | live objects score and cull at their current position (`live_at`), live score s1 = 2^31 | merged into our memoised census |
| skate-core `living_world/peds/nav.rs` | `find_path_elements`, `reach_snap`, `raw_start_offset` | merged into our scratch-array A* |
| skate-core `physics/board_world.rs` | `set_static_edges` | merged |
| skate-audio `world/{props, moveable}.rs`, `bus/dynamic.rs`, `grain/bed.rs`, `mixer.rs`, `player/collision.rs` | retail prop sounds data side, the rolling chain's FlangeSub send | verbatim / merged; game-audio reads the `alt` records |
| skate-sim `physics/prop_dynamics.rs` | skater rows with actor shoves, audio contacts, water not solid to props, grab geometry cache, held prop meets actors by its box | hand-merged with our streaming / rail / census work; props-in-water code kept dormant (no Better Water on the Vita), `SKATE_PROP_WATCH` and `skater_push_box` not taken |
| skate-sim `living_world/{peds, ped_body, ped_hand_props, vehicles}.rs`, `living_world.rs` | standing dodge, strafe, gesture, object and vehicle flee (opt-in, off), scatter, contact slide, ped body A follows prop shoves, cars as on-foot ground (`modding::bridge::MovingQueries`, `dynamics::sweep_sphere`) | hand-ported |
| skate-sim `living_world/npc_skaters.rs` | branches take only lines valid for the character; the puppet takes the stock graph's scored trees for grabs, grinds and manuals (`NpcScoreClips`, `stock_tree_leaf_at`, `grab_tree`, tweak attributes, pose scratch buffers) | three-way merged; our per-NPC clip cache (`ClipCache`) now wraps the new resolver, the pose step reuses one `NpcPoseScratch`, and the score clips are built when the living world starts (`Session::start_living_world`) |
| game-audio `prop_sounds.rs` (new), `native.rs`, `player_audio.rs`, skate-vita `retail_audio.rs`, skate-sim `Session::take_prop_audio` | retail prop sounds host: impacts into the collision manager, rolling / sliding loops, the pushed prop's start / main loops and one-shots (`game_audio/prop_sounds.rs`, 648 lines) | ported without Bevy: the simulation thread publishes the props' entries through the audio mailbox; the host runs around the MixMap ticks; loops start only when their banks are in memory or delivered by the prefetch worker (no card read on the host thread); mods' per-type patches not ported |
| skate-sim `skate_world.rs`, `collision_window.rs`, `physics.rs` | map rails are the off-board query edges (also in every streamed window), prop audio types, layout pieces not census streamed | ported |
| skate-vita `vita_menus.rs` | menu facts `world_is_skate_park`, `party_pack_owned` (0), `skate_park_locked` (0) | ours |

Not taken: one file per sound bank (`8c3bc66a`, setup side), replay editor changes (our editor has no colour lanes or Free keys), video screens, ped tint cache, FPS overlay, Bevy transform / pbr changes, mods, docs, `tools/dev-bench`.
Checks: reference built from `3d14a7bb`, its 20 Course dumps bit-identical to `oracle/ref`; port 20/20, no-fma 20/20. skate-core 1336 passed, skate-sim 394 passed (`embedded_static_rwcm_hits_distinct_actor_query_ids` as before). DownTown `PERF_HASH 1e8ab886f55b2733` with the NPC puppet trees (`8d99be42c8057b58` before them; was `bd5e031e28835b47`); the NPC trees cost about 0.006 ms a tick more (`z_npc_pose` 0.025 to 0.029 ms); on the same machine and data `main` measures 1.58 ms a tick (living world 0.23 ms) and this resync 1.02 ms (0.10 ms), so no slower. Streamed windows: DownTown `200,60` 20/20 identical to the whole world with the rail edges; the district-pack run is 0/20 on `main` too (stale check against the current pack, not from this resync). skate-ui 70, skate-vita 65, game-audio 5, vita-pack 12 passed.
Data: the prop sound banks (`DMO_Starts`, `Dynamics_Objects_Roll`, `Dynamics_Objects_Slide_A / B`) and the collision records' `alt` entries come from the audio export of upstream's setup at this pin; the audio export on this machine is older, so the prop sounds stay silent until it is rerun and the sound pack rebaked. Their memory and the 16-voice cap are to be checked on the Vita.

## Phase 5 pin: PR #68 `06f27a5c` (C0, 13 Nov 2026)

Phase 5 (the career, `docs/phase5-plan.md`) follows upstream pull request #68 ("Retail startup, career mode and challenges", draft, branch `world/challenges`) at its head `06f27a5c`, which contains PR #52 head `587dcadb` (2 commits after `3d14a7bb`). Refetched 13 Nov 2026 before C0: both heads unchanged. `scripts/setup-references.sh` fetches it from `pull/68/head`; `tools/sim-oracle/reference.sh` expects it. Until chunk C1 lands, the copied code is still at `3d14a7bb` (the table at the top). Nothing from the pin is copied in C0; C0 only prepares data and the reference build (`docs/phase5-results/C0.md`).

## Phase 5 C1: base resync to PR #68 `06f27a5c` (13 Nov 2026)

The shared code moves from `3d14a7bb` to the pin, without career behaviour (`docs/phase5-results/C1.md`). Method as in
the earlier resyncs: `git merge-file` of ours against upstream's old and new versions (`.mul_add(` read as `.madd(`);
files whose code was already equal kept ours where only comments conflicted.

| Files | Upstream work | Kind |
|---|---|---|
| skate-core `living_world/{population, skaters, replay, npc_tricks, ai_push, ai_record, census, mod, tests}.rs`, `peds/{brain, choice, mod, tests}.rs` + tests | scripted spawns (`spawn_scripted`, `scripted_count`), ambient skaters wait while scripted ones ride, save-slot stand-ins (`filled_slots`, `eligible`), `FilteredLines` / `choose_line_from` and the `choose_branch` change, `LandingSkill`, ped spectating (`SkaterFeed`), recognizers, the look-at stack (`Vec<LookTarget>`) | merged clean |
| skate-core `peds/head_look.rs` (new) | the ped head look-at (`82E27F90`, b1019) | copied; `spill` walks the bone order by index instead of collecting a `Vec` per call (same results) |
| skate-core `career_stats.rs`, `menu_values.rs`, `offline_profile.rs`, `trick_guide.rs` | `distance_text`, new-profile Units = Imperial, Skate Profile row types, tutorial slots | merged clean |
| skate-data `living_world.rs`, `ped_anim.rs`, `scoring.rs`, `challenge_map.rs`, `trick_guide.rs` | profiles' landing skills and save slots, head-look records, the AI landing difficulty, `record_key` | merged; ours keeps `to_json` / `from_json`, now with the `tutorial` slots |
| skate-sim `scoring_runtime.rs` | `BankedSequence`, `take_banked` (cap 16), `take_announced` / `take_done` (cap 64), `manual()`, `half_turns`, `spectator_feed` | merged |
| skate-sim `physics.rs`, `physics/{skater, frame, animation_input, player_input/services}.rs`, `grind_world/provider.rs`, `camera/runtime.rs`, `difficulty.rs` | `set_pinned`, `rail_guids`, `physical_state_id`, `fit_next_arrival`, `presentation_rate_requests`, difficulty default Normal | merged; the autopilot's context swap and `SKATE_PLAYER_ON_FOOT` left out |
| skate-sim `camera/runtime.rs` | new-profile camera Low (`7e281b9c`; checked: reset `824FFAB0` writes 0 at settings +0xBC, `8260D968` reads 0 as `ID_GAMESETTINGS_CAMERA_LOW`) | the session starts on Low like the reference; the game takes retail's Game Settings > Camera Angle row (settings v16: new files Low, older files High); the desktop living-world tests set High |
| skate-sim `living_world/peds.rs`, `living_world.rs` | recognizer list, spectator feed, gesture busy, head look stepped by the brain and added in `ped_globals` | hand-ported; the head look adds no heap use per tick (fixed 6-bone arrays) |
| skate-vita `app.rs`, skate-ui `menu_stage.rs` | PR #52 `587dcadb`: Back refused while the FE fader shows (`825EB998` checked: alpha above 0 refuses) | ported to our Select tap |
| vita-bake `living.rs` | ped tables gain `livingworld_entity_animation_postadjust` and `livingworld_entity_headtracking`; `skater_profiles.json` loses `ai_characters` (challenge racers, 164 KiB, unread in free skate) | ours |
| About 110 files of skate-core, skate-audio, skate-data, skate-sim | comment-only (US spelling) | taken where they merged clean |

Not taken: `living_world/autopilot_brain.rs` and every autopilot hook (unattended races use `dev-start` with an idle
player, plan C4), music (`skate-audio` `music/`, `game_audio` music zones: C12), the career and challenge modules (C2),
`npc_outfits.rs` and `SaveSlotLooks` (C11), the race clock and line filter of `npc_skaters.rs` (C9), `npc_sim`
velocity in `npc_avoid.rs` (no `npc_sim` on the Vita), mod hooks (`vehicles.rs` bases, horn patches), the pin's
input tester (`SKATE_TEST_PRESS`) and Bevy host code; PR #52 `fd6a6960` (session timer overlay).

Checks: the reference rebuilt at `06f27a5c` (`oracle/ref`; the `3d14a7bb` dumps kept as `oracle/ref-3d14a7bb`, its no-fma baseline as `oracle/nofma-base-3d14a7bb`); port 20/20 against it, no-fma 20/20 against the new baseline. Proof that only the camera default moved the corpus: with the camera set to High, the no-fma run is 20/20 identical to the `3d14a7bb` baseline. Workspace tests 2458 passed, 7 failed, the same 7 as `main` (`embedded_static_rwcm…` and six fused-arithmetic tests that fail when the workspace build turns on no-fma). DownTown `PERF_HASH ad7ce33722464f9c` (was `1e8ab886f55b2733`), the same player states as `main`; 1.021 to 1.023 ms a tick against `main`'s 1.021 to 1.026 (same machine, alternated), peds about 0.0004 ms more (head look). Streamed windows: DownTown `200,60` 20/20. Vita build ok.

## Phase 5 C2: the PR's challenge and career core (20 Nov 2026)

Copied from PR #68 `06f27a5c` (`docs/phase5-results/C2.md`), not yet called by the game:

| Source | Destination | Edits |
|---|---|---|
| `crates/skate-core/src/challenges/` (22 files), `career/` (9 files), `presentation.rs`, `presentation_fade.rs`, `music_player.rs` | same paths in `crates/skate-core/src/` | Performance edits marked `skate_vita (performance, Phase 5 C2)`: `predicate.rs` locals and call arguments in stack buffers; `api.rs` a `Func` enum with `Func::of`, `ObjectiveApi::call_func` and the `Resolved` API (the PR's `call` resolves the name then calls `call_func`); `objectives.rs` `Group::handle_into`, a kept completed buffer, one index walk for armed objectives, `make_active` borrows `inside`, `Records::clear` instead of `Records::default()`. Results proven identical on every exported group (`crates/skate-data/tests/objective_bench.rs`, hash `3afe6b3b2b5def97`) |
| `crates/skate-data/src/progression.rs`, `objective_program.rs`, `career_save.rs`, `career_summary.rs`, `teammate_presets.rs` | same paths in `crates/skate-data/src/` | 7 lines: `.to_string()` where our interned `Collections` fields replace the PR's `String`s |

Not taken: `cac_save.rs`, `modding/`. Our `crates/skate-vita/src/career.rs` (career stats file) renamed `career_stats_file.rs`.

## Phase 5 C3: `career.pak` (20 Nov 2026)

Ours (`docs/phase5-results/C3.md`): `crates/skate-data/src/career_pack.rs` (progression, index and tables codecs, the DLC graph names repair), `crates/skate-data/src/career_rows.rs` (one challenge's row per family, the fields PR #68's hosts read at `06f27a5c`, programs compiled at bake time), `tools/vita-bake/src/career.rs` (`vita-bake career`), `tools/career_dlc_names.py` (imports upstream setup's `asset_pipeline` read-only from the reference checkout, as `tools/prepare_ui_screen.py` does). New dependency: `postcard` 1.1.3 (MIT OR Apache-2.0; `default-features = false`, `alloc`). The tables reuse the PR's readers (`career_summary`, `teammate_presets`, `objective_program::trick_groups`, `challenge_map::map_icons`).
Upstream bug worked around: setup's `progression.py` `graphs()` reads a state's / handler's `Name` field, which the DLC banks key by its hash (`Hash_942AB8AEE4B414ED` = `hash64("Name")`), so every DLC graph state kept its record key as name.

## Phase 5 C4: the challenge slot, scripted racers, the harness (21 Nov 2026)

Ours (`docs/phase5-results/C4.md`): `crates/skate-sim/src/challenges/mod.rs` (the slot, a player-only trigger tracker equal to `skate_core::triggers::Tracker`, the per-tick facts), `crates/skate-sim/src/trigger_volumes.rs` (upstream `skate-game/src/trigger_volumes.rs` `player_points` at `06f27a5c`, copied), `Session` hooks (pin, sim rate, `teleport_ex`, scripted skaters), `LivingWorldState` scripted spawns (upstream `PopulationState::pending`, `spawn_scripted`, `challenge_lines` / `merge_npc_lines` ported without Bevy; `scripted_skaters` from the live count as upstream), `scoring_runtime` `drain_challenge_lists`, `tools/sim-oracle/src/challenge.rs`, `crates/skate-vita/src/dev_start.rs` (replaces upstream's `SKATE_RACE` / `SKATE_CONTEST` / `SKATE_FTL` start variables). Upstream's `tests/trigger_points.rs` runs again under `physics`.

## Phase 5 C5: the career foundation (21 Nov 2026)

Ours (`docs/phase5-results/C5.md`): `crates/skate-ui/src/career_host.rs` ports upstream `skate-game/src/career.rs` (PR #68 `06f27a5c`: settle, presentation answered at once, run_presentation without a presenter, present, drop_unknown, adopt / capture, skip_start, grant_reward) without Bevy, onto our unlock store and team brand; the starting-action order (vault key hash, 827CEA60 / 828DA0D8), the saved runner and the packed progression (`skate-data/src/career_pack.rs` `Packed<T>`) are ours. `skate-core/src/career` gains a `GraphSource` trait (upstream's map implements it). `skate-ui/src/fe/offline_profile_host.rs` takes upstream's GetMilestoneDotData / GetSummaryGroupData / overall arms. `tools/sim-oracle/tests/career_parity.rs` reimplements upstream's driving loop as the reference. Challenge Map run-time locks, settings v17, `progression.json` v2 and the Vita wiring are ours.

## Phase 5 C6: the challenge HUD and the stage screens (21 Nov 2026)

Ours (`docs/phase5-results/C6.md`): `crates/skate-ui/src/hud_challenge.rs`, `hud_central.rs`, `hud_imports.rs` are upstream `skate-game/src/hud_challenge.rs`, `hud_central.rs`, `hud_imports.rs` (PR #68 `06f27a5c`) without Bevy (the tutorial callout's `take_callout` waits for C8); the change-detecting `Read` that replaces the per-frame formatted `String`, `Runtime::load_shared` and `Family` are ours. `crates/skate-ui/src/fe/end_dialog_host.rs`, `poster_host.rs`, `reward_summary_host.rs` are upstream's, and the apt_* / fe_language changes are the PR's diffs merged three ways onto our files. `MenuStage`'s challenge screens follow upstream `retail_menu_stage.rs` (open / close, show after load or intro, A / B / X / Y); loading them on demand (`RetailMenuMovies::extend_lean`), `SharedText::extend_fonts` / `with_language`, the recycled VM function slots, the non-finite clip skip, `crates/skate-vita/src/challenge_hud.rs` and the bake's removal of the components' language table are ours. `huddistance.json` and the three end dialog movies were exported with upstream's own `prepare_hud.py` / `prepare_menu_movies.py` (the latter with a lowercase alias for the Linux case bug).

## Phase 5 C7: own the spot, sign-up, discovery, records (21 Nov 2026)

Ours (`docs/phase5-results/C7.md`): `crates/skate-sim/src/challenges/ots.rs`, `objectives.rs` follow upstream `skate-game/src/challenges.rs` and `challenge_objectives.rs` (PR #68 `06f27a5c`) without Bevy (`Listing`, `catalog`, `in_sign_up`, `OtsRun`, `DataObjectives` are the PR's logic as plain structs; `Objectives` is its native check). `director.rs` (discovery, the sign-up spheres, the run's lifecycle, records, events) replaces the PR's systems and is ours, as are `crates/skate-vita/src/challenge_flow.rs` and `challenge_host.rs` (`update_hud`, the pick popup's text and the prompt constants come from the PR), `Session::set_director`, `tools/sim-oracle/src/ots.rs`, `CareerMessage::{HighScore, IntroSeen}` and the per-challenge discovery status in the save. The highlight reel of PR head `71c636ab` is not taken.

## Phase 5 C8: tutorials and the presentation manager's handlers (21 Nov 2026)

Ours (`docs/phase5-results/C8.md`): `crates/skate-sim/src/challenges/presenter.rs` is upstream `skate-game/src/presentation_run.rs` (PR #68 `06f27a5c`) without Bevy and the mod overrides, with speech from an index that carries the seconds (upstream reads WAV headers); `tutorial.rs` is upstream `tutorial_run.rs` stepped once per sim tick over the director's facts; `director.rs` carries both. `Conditions::observe` (live statuses between passes), `DataObjectives::activate_start` (ActivationMode 1, from a Ghidra read of `82C61158`) and the tutorial chain rule are ours; `MenuStage::callout_gestures` wraps the PR's `TrickGuide::callout_gestures`. `career.pak` gains `private/career/trick_groups.bin` (the PR's `trick_groups`). No speech pack yet.

## Phase 5 C9: races (22 Nov 2026)

Ours (`docs/phase5-results/C9.md`): `crates/skate-sim/src/challenges/race.rs` and the race parts of `director.rs` follow upstream `skate-game/src/race_host.rs` and `race_ai_host.rs` (PR #68 `06f27a5c`) without Bevy; the run itself is upstream's core `race_run.rs`. Racers are line puppets in the living world (`NpcRaceClock`, line filter, `place_racers`, `spawn_scripted`: the PR's first tier). Not in upstream or retail (ours): the racer jump at a line's end (`RACER_JUMP_MAX` 150 m), the gate ribbons' centring on the box, the leaderboard's 1 Hz publish and the HUD caching, the challenge screens' worker thread, the thread priorities and the render thread's core (Vita scheduling, measured on the device). Retail facts used: the player is pinned from the race's start to GO (upstream's rule, `AI.PinAI`).

## Phase 5 pin moved: PR #68 `91e1d53e` (C9r, 22 Nov 2026)

Owner decision 22 Nov: the pin moves from `06f27a5c` to the PR head `91e1d53e` (69 commits) before C10 (`docs/phase5-results/C9r.md`). Step 1 takes upstream's `skate-core` and `skate-data` diff between the two pins as is (Hall of Meat `hall_of_meat.rs`, `challenges/hom_run.rs`, `challenges/highlights.rs`, the film run, `pause_man.rs`, the career boot flow / welcome / first team member / import skater, the living world's population and mod traffic roads, `scene_table.rs`, `subtitles.rs`, the scene clip layers, `ice_camera.rs`, the scoring and menu value comments), with ours kept where they meet: the objective API's new calls (ResetAllObjectives, Wipeout.IsWipeoutOver, the ObjectiveHOM getters) go through our `Func` dispatch (Phase 5 C2). Not taken: `menu_tables.rs`'s CAS option rows and `movie_rows.rs` (the customisation screen and the movie player; our menu tables are the Vita's binary form and our attribute collections intern their data), `skate-data`'s examples and its menu table test. The challenge data comes from upstream's setup at `91e1d53e` (`../game_data/prepared-pr68-91e1`, with DLC).
Steps 2 and 3 (same chunk): `crates/skate-sim/src/challenges/presenter.rs` takes upstream `presentation_run.rs`'s sim controller, player host, trick display, SFX and teleport handlers as written; their game side (upstream `apply_sim_control`, the tutorial's teleport in `challenges.rs`) is ours in `director.rs`, `tutorial.rs` and `physics/live.rs` (the world pause skips the tick but the challenge slot; ours). `skate-ui` `hud_challenge.rs` takes the objective title argument and the activity line, `fe_language.rs` `retail_typed`; the timer cadence is upstream's rule applied in our flow. NIS and Replay are not ported.

## Phase 5 pin moved again: PR #68 `f850698f` (C10, 23 Nov 2026)

Owner decision 23 Nov: the pin moves from `91e1d53e` to the PR head `f850698f` (2 commits: photo shoots, Challenge Map sign-up, objective calls, DLC career graphs) before C10's ports from `ftl_host.rs` and `contest_host.rs`. Taken as in the first move (`skate-core` and `skate-data` as upstream; ours kept where they meet): the objective API's 14 new calls (spin, fakie, bumpers, sticks, raw right stick X, speed, manual distance, line scores, AwardSequencePointsImmediately, print) through our `Func` dispatch, the records they read (`air_spin_degrees`, `sequence_points`), `one_up_run.rs` and the film run changes (core only, no host), the Challenge Map's folder rules (`skate-data/challenge_map.rs`, not used by our menus yet), the career's `lost_start_graphs` repair. The live skater facts they read are gathered in `challenges/mod.rs` (ours, upstream's `live_facts`) and fed in `tutorial.rs`. The challenge data comes from upstream's setup at `f850698f` (`../game_data/prepared-pr68-f850`, with DLC): tutorials 02 and 07 are no longer refused for unported calls.

## Phase 5 C10: contests and follow the leader (23 Nov 2026)

Ours (`docs/phase5-results/C10.md`): `crates/skate-sim/src/challenges/contest.rs` follows upstream `skate-game/src/contest_host.rs` and `contest_ai_host.rs` (PR #68 `f850698f`) without Bevy: the gates, the trick-type gates and the leaderboard / dialog layouts as upstream (`setup_round`, `results_screen`, `end_options` of `contest_shared`, research b877 / b1009); the riders are line puppets placed through the races' world actions (`RaceActions`). The AI scores are upstream's stand-in (`AiScoreStandIn`, 0.7 to 1.3 times the player's round score), NOT RETAIL (D3: `npc_sim` is not ported). `ftl.rs` follows `ftl_host.rs`'s follow the leader path over the core film run (the photo, film and Hall of Meat paths, the highlight reel and the autopilot's test aids are not taken); the follower band, the distance meter and the follow trail's state are upstream's rules (research b969, b1006). Ours: the leaders wait up to a second for the session to place them (CheckAi), the leader's facing from its last two positions (the world gives positions only), the HUD sets and the events of the Vita's flow.


## Phase 5 C11a: the Challenge Map's challenge tabs and Sign Up (25 Nov 2026)

`docs/phase5-results/C11.md`. `skate-data/src/challenge_map.rs` `challenge_tree` is upstream `skate-game/src/retail_menus.rs` `ChallengeLeaves::nodes` (PR #68 `f850698f`) as a plain function; `map_items` comes from upstream's setup export. The Sign Up's rule (teleport to the sign-up spot on foot, another world first, the anywhere types in place) is upstream `challenge_map.rs` `plan_sign_up` / `start_sign_ups` / `finish_travel`; `MenuStage::set_challenges`, the bake's `CAREER_CHALLENGES` and the Vita's wiring are ours. Ours, not upstream: only challenges the Vita can run and the career has open take Sign Up, and none while one runs.

## Phase 5 C11: tutorial volumes, teleporter slots, quit and restart (25 Nov 2026)

Ours (`docs/phase5-results/C11.md`): `tools/tutorial_volumes.py` and `tools/teleporter_slots.py` call upstream setup's readers (`map_volumes.arena_volumes` / `stream_arenas`, `teleports.locator_slots`) on data upstream's export leaves out; the tutorial rows' `volumes`, the gate ribbons, `Director::restart` and the pause items are ours (the item names and texts are retail's menu tables).

## Phase 5 pin moved: PR #68 `a9acadf6` (7 Dec 2026)

Owner request 7 Dec: the pin moves from `f850698f` to the PR head `a9acadf6` (18 commits). Taken as in the earlier moves (`skate-core` and `skate-data` as upstream; ours kept where they meet): `camera_track.rs` and `ice_camera.rs` whole (retail's segment layout `bounds` / `records`, research b404, replaces our CN2 `spans`; our `audio_research` test kept), `challenges/photo_effects.rs`, `tests/ice_camera.rs`, the team tier's `challenge` field (`career_pack.rs` tables kind `CTB2`, ours), the scene origin, `triangle_capacity`, the Challenge Map, skate map and peds changes. The objective API's calls in this range were already taken in CF. Not taken: `skate-data/examples`, the `skate-game` host code (photo picker, magazine, team brand, map tutorial, DOF and fisheye, NPC skater physics). The data comes from upstream's setup at `a9acadf6` (`../game_data/prepared-pr68-a9ac`, with DLC). Details: `docs/phase5-results/PIN-a9ac.md`.

## Phase 5 pin moved: PR #68 `ae08cee9` (14 Dec 2026)

Owner request 14 Dec. `skate-core`, `skate-data` and `skate-audio` as upstream, ours kept where they meet; from the `skate-game` host code (`challenge_objectives.rs`, `ftl_host.rs`, `hom_host.rs`, `race_host.rs`, `physics/settings.rs`): the objective flow passes, the points requirement and wipeout points, the Hall of Meat entity points loaders and the position DPO's slot, in `skate-sim` and `skate-vita`. The data comes from upstream's setup at `ae08cee9` (`../game_data/prepared-pr68-ae08`, with DLC). Details: `docs/phase5-results/PIN-ae08.md`.

## Phase 5 C11f, C11g: the new career, the movies and the scenes (28 Nov to 14 Dec 2026)

`skate-core/src/career/{boot, boot_flow, first_team_member, import_skater, welcome}.rs` are upstream's. `skate-ui/src/fe/welcome_host.rs` and `skate-vita/src/boot_flow.rs` follow upstream `run_boot_flow`; the movie file (`.skm2`, `skate-data/src/movie_pack.rs`), its bake (`vita-bake movies`) and its player (`skate-vita/src/{boot_movie, camera_preview}.rs`, `vita-render/src/video.rs`, the console's H.264 decoder) are ours. `skate-vita/src/{nis_scene, nis_host}.rs` follow upstream `nis_player.rs` without Bevy; `nis.pak`, the compact clips (`skate-data/src/scene_clip_compact.rs`) and the streamed reading are ours. `tools/post_audio.py` reads the scene lines upstream's setup leaves out.

## Phase 5 C12: music (29 Nov 2026)

`skate-audio/src/music/` is upstream's (PathFinder graphs, music zones, race music); `skate-vita/src/soundtrack.rs` follows upstream `game_audio/music.rs` and `music_zones.rs`, `skate-ui/src/fe/music_player_host.rs` upstream `music_player_host.rs`. `music.pak` and `music_live.pak` (`vita-bake music`, `music-live`) and streaming them from the card are ours. `docs/phase5-results/C12.md`.

## Phase 5 CD: DLC (4 to 7 Dec 2026)

Upstream's setup reads the player's own packages and prepares their maps, challenges and texts. `tools/cas_dlc.py` (the packages' clothes and boards), `tools/career_dlc_names.py` and the DLC maps in `vita-bake maps` / `district` are ours. `docs/phase5-results/CD.md`.

## Phase 5 CF, CH, CU, CL, CM, CN, CS: the other challenge families (1 to 21 Dec 2026)

The rules are upstream's `skate-core/src/challenges/` (`film_run`, `hom_run`, `one_up_run`, `lots`, `photo_select`, `results`, `teams` and the rest). The hosts in `skate-sim/src/challenges/` follow upstream `skate-game/src/{challenge_objectives, hom_host, one_up_host, ftl_host, race_host, contest_host}.rs`. Read from the player's own game files with upstream's readers, because upstream's setup leaves them out: `tools/{career_start_rows, otl_activities, signup_cameras, unlock_pictures, prepare_homscoring, prepare_cast_speech}.py`. Not retail: `rider_lines.rs` (an AI rider's lines come from the tricks its puppet starts) and `skate-vita/src/npc_camera.rs`. `docs/phase5-results/{CF, CH, CU, CS-survey, CM4}.md`.

## Phase 5 CP2: the photo challenges' screens (23 Dec 2026)

`skate-ui/src/fe/photo_host.rs` follows upstream `photo_picker.rs`, `skate-vita/src/photo_nis.rs` upstream `replay::ReelShot`, `vita-bake billboards` upstream `team_brand.rs` on the `.teambrand` files its setup writes. The picker's depth of field (`vita-render/src/focus.rs`) and the halved magazine pictures are ours.

## Phase 5 pin moved: PR #68 `3a099ce9` (23 Dec 2026)

`skate-core` and `skate-data` as upstream, ours kept where they meet. Team contests and races, the contests' commentary and out of bounds rules follow upstream `contest_host.rs` and `race_host.rs`. Ours, from retail's code and data: the missions' objects (`tools/mission_objects.py`), Flat Blaster's objects under the player (`contextual.rs`), the highlight reels (`reel.rs`), Free Play (`skate-vita/src/free_play.rs`), the water (`vita-bake water`, `vita-render/src/ripple.rs`), the scenes set on the ground (`vita-bake/src/scene_ground.rs`) and the 24 Dec fixes. `docs/phase5-results/PIN-3a09.md`.

`tools/player_inputs.py` (ours) finds the DLC folder and the sound decoder for these tools, with upstream's package reader and the release upstream pins. Upstream's checkout is only read, never changed.

## The player's own songs (24 Dec 2026)

`crates/vita-music` is ours. It decodes with [minimp3](https://github.com/lieff/minimp3) (CC0), through the crate `minimp3-sys` 0.6.0 (MIT).

## The career's scenes between challenges (24 December 2026)

Ours (`docs/phase5-results/CS2.md`): `skate-vita/src/career_shows.rs`, the queue in `skate-ui/src/career_host.rs`, the `teleports` of `tools/career_start_rows.py`. The order comes from retail's code (`827D1480`, `827D16F0`, `827D1970`, `82DBACA0`); upstream logs these events and does not play them.
