//! Off-board game adapters over the shared physical and scene owners.
//!
//! These modules are the source-backed implementation units for the off-board
//! owner. The coordinator calls them through the selected physical state.
#![allow(dead_code)]
pub(crate) mod air_feet;

/// The on-foot query world: the map plus the DMO prop world as pool bit 2 (82764AB0; b218 / b221).
#[derive(Clone, Copy)]
pub(crate) struct BipedWorld<'a> {
    pub map: &'a skate_core::physics::board_world::BoardWorld,
    pub props: Option<&'a skate_core::physics::board_world::BoardWorld>,
    /// The traffic cars as moving solids (Ground pool, after the map's own; b648).
    pub vehicles: Option<&'a crate::modding::bridge::MovingQueries>,
    /// The shared rail query (`82C1EAD8`): a park's, the placed pieces', the props' and the cars' rails, which the edge
    /// searches ask after the map's own (without them a park's quarter pipe has no coping to drop in from).
    pub rails: Option<crate::grind_world::RailView<'a>>,
}

impl<'a> From<&'a skate_core::physics::board_world::BoardWorld> for BipedWorld<'a> {
    fn from(map: &'a skate_core::physics::board_world::BoardWorld) -> Self {
        Self { map, props: None, vehicles: None, rails: None }
    }
}

impl std::ops::Deref for BipedWorld<'_> {
    type Target = skate_core::physics::board_world::BoardWorld;
    fn deref(&self) -> &Self::Target {
        self.map
    }
}
pub(crate) mod air_selector;
pub(crate) mod board_manager;
pub(crate) mod board_possession;
pub(crate) mod contact_toolkit;
pub(crate) mod grab_scene;
pub(crate) mod ground_geometry;
pub(crate) mod ground_query;
pub(crate) mod ground_sync;
pub(crate) mod mod_solid_ground;
pub(crate) mod landing_deck;
pub(crate) mod pose_adjust;
pub(crate) mod post_physics;
pub(crate) mod settings;
pub(crate) mod skeleton_air;
pub(crate) mod skeleton_ground;

pub(crate) mod contact_queries;
