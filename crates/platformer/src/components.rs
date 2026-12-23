//! The platformer's components: those scene files hold ([`Runner`],
//! [`Platforms`], [`Follow`], [`Look`]) and those its brushes put on what
//! they make ([`Coin`], [`Hazard`], [`Goal`]).

use okami_ecs::Component;
use okami_sim::voxel::{ChunkPolicy, ChunkSettings};
use serde::{Deserialize, Serialize};

/// The player: a `KinematicBody` the keys run (A/D or ←/→) and jump (Space,
/// W or ↑), beside a `Collider2D` (so it never moves along z). A jump goes higher the longer it's
/// held (let go early: it falls `cut` times as hard while rising); a jump
/// pressed a little before landing, or a little after running off an edge
/// (`grace` seconds), still counts.
///
/// ```toml
/// [entity.Runner]
/// speed = 7.0          # running, units per second
/// acceleration = 70.0  # towards it (in the air: half)
/// jump_speed = 12.0    # up, when it jumps
/// gravity = 34.0       # down, units per second per second
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Runner {
    pub speed: f32,
    pub acceleration: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    /// Gravity's multiple while rising with the jump let go.
    pub cut: f32,
    /// Coyote time and the jump buffer, in seconds.
    pub grace: f32,
}

impl Default for Runner {
    fn default() -> Self {
        Self { speed: 7.0, acceleration: 70.0, jump_speed: 12.0, gravity: 34.0, cut: 2.5, grace: 0.1 }
    }
}

impl Component for Runner {}

/// The sprite showing its parent [`Runner`]: standing or jumping, facing
/// the way it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {}

impl Component for Look {}

/// The platformer's chunk generator's settings, on its `PixelGrid`'s
/// entity: the solid tiles (ground, dirt, brick) merged into rectangles,
/// `Collider2D`s ([`crate::level::platforms`]).
///
/// ```toml
/// [entity.Platforms]
/// rebuild_after = 1
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Platforms {
    #[serde(flatten)]
    pub policy: ChunkPolicy,
}

impl Component for Platforms {}

impl ChunkSettings for Platforms {
    fn policy(&self) -> ChunkPolicy {
        self.policy
    }
}

/// Keeps its entity (the camera) on the [`Runner`], smoothly: `ease` is
/// how much of the gap it closes in a second (the gap left after a second
/// is `1 − ease` of it). Its z stays.
///
/// ```toml
/// [entity.Follow]
/// ease = 0.99
/// offset = [0, 2]   # where the runner is kept, from the middle
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Follow {
    pub ease: f32,
    pub offset: [f32; 2],
}

impl Default for Follow {
    fn default() -> Self {
        Self { ease: 0.99, offset: [0.0, 2.0] }
    }
}

impl Component for Follow {}

/// A coin a brush made: a runner touching it takes it (its cell erased).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coin {}

impl Component for Coin {}

/// Spikes a brush made: a runner touching them starts again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hazard {}

impl Component for Hazard {}

/// The flag a brush made: a runner reaching it wins the level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Goal {}

impl Component for Goal {}
