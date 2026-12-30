//! The maze's components: those scene files hold ([`Maze`], [`Walker`],
//! [`Facing`]) and those its brushes put on what they make ([`Falls`],
//! [`Shuttle`], [`Goal`]).

use okami_ecs::Component;
use okami_visual::glam::{Vec3, Vec4};
use serde::{Deserialize, Serialize};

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
impl okami_sim::voxel::ChunkSettings for Maze {
    fn policy(&self) -> okami_sim::voxel::ChunkPolicy {
        okami_sim::voxel::ChunkPolicy { rebuild_after: self.rebuild_after }
    }
}

impl Component for Maze {}

/// A character its player walks, by the signals of the maze's controller, on an
/// entity with a `KinematicBody` and a `Collider`. Gravity is the game's
/// (okami leaves it to games): this one's `gravity`.
///
/// ```toml
/// [entity.Walker]
/// speed = 4.0          # units per second
/// acceleration = 40.0  # how fast it gets there (on the ground; a third of it in the air)
/// jump_speed = 6.0     # straight up, when it jumps (6² / (2 · 22): 0.82 high)
/// gravity = 22.0       # down, units per second per second
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Walker {
    pub speed: f32,
    pub acceleration: f32,
    pub jump_speed: f32,
    pub gravity: f32,
}

impl Default for Walker {
    fn default() -> Self {
        Self { speed: 4.0, acceleration: 40.0, jump_speed: 6.0, gravity: 22.0 }
    }
}

impl Component for Walker {}

/// Turns to face where its parent [`Walker`] is walking (its `Transform`'s
/// rotation): the character's visible body, which faces −z unturned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facing {}

impl Component for Facing {}

/// Its mesh wears the colour of the player whose walker it's part of ([`PlayedBy`](okami_ecs::PlayedBy)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerColor {}

impl Component for PlayerColor {}

/// Keeps its entity (the camera) `offset` from its player's [`Walker`]: `ease` is how much
/// of the gap it closes in a second. Its rotation stays.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Chase {
    pub offset: Vec3,
    pub ease: f32,
}

impl Default for Chase {
    fn default() -> Self {
        Self { offset: Vec3::new(0.0, 9.0, 5.5), ease: 0.99999 }
    }
}

impl Component for Chase {}

/// Gravity for a `KinematicBody` nothing walks (a crate).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Falls {
    pub gravity: f32,
}

impl Default for Falls {
    fn default() -> Self {
        Self { gravity: 22.0 }
    }
}

impl Component for Falls {}

/// Moves a `KinematicBody` (of infinite mass: an elevator) from where it
/// starts to `to` further and back, at `speed`, waiting `wait` seconds at
/// each end.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Shuttle {
    pub to: Vec3,
    pub speed: f32,
    pub wait: f32,
}

impl Default for Shuttle {
    fn default() -> Self {
        Self { to: Vec3::Y, speed: 1.0, wait: 1.5 }
    }
}

impl Component for Shuttle {}

/// The maze's goal: a pad a [`Walker`] stands on to get out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {}

impl Component for Goal {}

/// How a [`Goal`]'s run goes, on the goal ([`Exit`](crate::props::Exit)):
/// when its maze started (scene time), and whether a walker got out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalRun {
    pub started: f64,
    pub reached: bool,
}

impl Component for GoalRun {}
