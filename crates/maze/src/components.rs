//! The maze's components: those scene files hold ([`Maze`], [`Walker`],
//! [`Facing`]) and those [`crate::build::BuildMaze`] puts on what it makes
//! ([`Falls`], [`Shuttle`], [`Goal`]).

use okami_ecs::Component;
use okami_visual::glam::{Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// A maze laid out as text, a row per line: built as blocks under its
/// entity when the game starts, one cell a unit, the first row at z 0
/// running along +x, later rows towards +z. Cell (column, row) is at
/// (column, row) in the entity's space. Its entity should be placed by a
/// translation only (the elevators move in its space).
///
/// | | |
/// |---|---|
/// | `#` | wall, `wall_height` high (above a jump and the plateau) |
/// | ` ` `.` `S` | floor (`S`: where the scene puts the player; only a note) |
/// | `-` | curb, `curb_height`: low enough to step over |
/// | `=` | ledge, `ledge_height`: jump onto it |
/// | `H` | plateau, `plateau_height`: too high to jump; an elevator goes up |
/// | `G` | plateau with the goal on it |
/// | `E` | elevator: a platform going from the floor to `plateau_height` and back |
/// | `c` | crate: pushed around (mass `crate_mass`), falls |
///
/// Runs of the same block are merged into the largest boxes covering them,
/// so a wall is a few boxes, with no seams to catch on.
///
/// ```toml
/// [entity.Maze]
/// rows = [
///   "#####",
///   "#S  #",
///   "#####",
/// ]
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Maze {
    pub rows: Vec<String>,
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
            rows: Vec::new(),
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

impl Component for Maze {}

/// A character the player walks: WASD or the arrows, Space to jump, on an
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
