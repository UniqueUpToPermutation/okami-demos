//! The maze's components: those scene files hold ([`Maze`], [`Walker`],
//! [`Digger`], [`Facing`], [`PlayerColor`], [`Chase`]) and those its brushes put on what they
//! make ([`Falls`], [`Shuttle`], [`Goal`], [`GoalRing`]). All but `Maze` and `Facing` are behaviours,
//! and are with what they do.

use okami_ecs::Component;
use okami_visual::glam::Vec4;
use serde::{Deserialize, Serialize};

pub use crate::{
    dig::Digger,
    players::{Chase, PlayerColor},
    props::{Goal, GoalRing, Shuttle},
    walk::{Falls, Walker},
};

/// A maze's look and its chunk generator's settings, on the entity of the
/// maze's `VoxelGrid` (a layer of cells, one unit each; its `BrushSets`'
/// palette the types below). Its chunk generator ([`crate::build::chunk`]) makes the
/// floor and the static cells, runs of the same type merged into the
/// largest boxes (no seams to catch on); its brush types
/// ([`crate::build::MazeBrush`]) make the crates, elevators and goal.
///
/// | type | |
/// |---|---|
/// | `wall` | `wall_height` high (above a jump and the plateau) |
/// | `curb` | `curb_height`: low enough to step over |
/// | `ledge` | `ledge_height`: jump onto it |
/// | `plateau` | `plateau_height`: too high to jump; an elevator goes up |
/// | `goal` | plateau with the goal on it |
/// | `elevator` | a platform going from the floor to `plateau_height` and back |
/// | `crate` | pushed around (mass `crate_mass`), falls |
///
/// The grid's entity should be placed by a translation only (the
/// elevators move in its space).
///
/// ```toml
/// [entity.VoxelGrid]
/// cells = "…"
/// [entity.BrushSets]
/// sets = ["maze"]
/// palette = { 1 = "wall", 2 = "crate" }
/// [entity.Maze]
/// wall_height = 1.4
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Maze {
    /// Edits a chunk waits for before it's built again (1: every edit).
    pub rebuild_after: u32,
    pub wall_height: f32,
    pub curb_height: f32,
    pub ledge_height: f32,
    pub plateau_height: f32,
    pub crate_mass: f32,
    pub wall_color: Vec4,
    pub floor_color: Vec4,
    pub crate_color: Vec4,
    pub platform_color: Vec4,
}

impl Default for Maze {
    fn default() -> Self {
        Self {
            rebuild_after: 1,
            wall_height: 1.4,
            curb_height: 0.25,
            ledge_height: 0.6,
            plateau_height: 1.0,
            crate_mass: 20.0,
            wall_color: Vec4::new(0.12, 0.16, 0.32, 1.0),
            floor_color: Vec4::new(0.3, 0.27, 0.24, 1.0),
            crate_color: Vec4::new(0.45, 0.22, 0.07, 1.0),
            platform_color: Vec4::new(0.8, 0.4, 0.04, 1.0),
        }
    }
}

/// The maze's chunks are built after `rebuild_after` edits.
impl okami_sim::brush::ChunkSettings for Maze {
    fn policy(&self) -> okami_sim::brush::ChunkPolicy {
        okami_sim::brush::ChunkPolicy { rebuild_after: self.rebuild_after }
    }
}

impl Component for Maze {}

/// Turns to face where its parent [`Walker`] is walking (its `Transform`'s
/// rotation): the character's visible body, which faces −z unturned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facing {}

impl Component for Facing {}
