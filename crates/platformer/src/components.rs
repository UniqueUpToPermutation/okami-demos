//! The platformer's components: those scene files hold ([`Runner`],
//! [`Follow`], [`Level`]: behaviours, with what they do; [`Look`]) and those its brush types put on what they make
//! ([`Coin`], [`Hazard`], [`Goal`]).

use okami_ecs::Component;
use serde::{Deserialize, Serialize};

pub use crate::{
    level::Level,
    run::{Follow, Runner},
};

/// The sprite showing its parent [`Runner`]: standing or jumping, facing
/// the way it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {}

impl Component for Look {}

/// A coin a `pickup` brush made: a runner touching it takes it (its cell
/// erased). `value`: its brush's property, what it's worth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coin {
    pub value: u32,
}

impl Component for Coin {}

/// Spikes a brush made: a runner touching them starts again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hazard {}

impl Component for Hazard {}

/// The flag a brush made: a runner reaching it wins the level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Goal {}

impl Component for Goal {}
