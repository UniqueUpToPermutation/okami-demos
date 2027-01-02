//! The third person demo (`content/scenes/third_person.scene.toml`): ruins to run and climb
//! about in, with okami's third person character (okami's docs/design/third-person.md).
//!
//! - [`Crystal`]: touched by a player it flies to the beacon and circles it;
//! - [`Beacon`]: brighter with every crystal, and once it has them all it burns for a while, then
//!   sends them home;
//! - [`Ferry`]: a slab going to and fro, carrying who stands on it.
//!
//! Each is a behaviour in Rust on an entity of the scene. With others playing, the host says how
//! they all go (`Server` on their entities).

mod beacon;
mod crystal;
mod ferry;

pub use beacon::Beacon;
pub use crystal::Crystal;
pub use ferry::Ferry;

use okami_engine::ModuleError;
use okami_sim::{BehaviourEnum, Game};

/// What the beacon says to a crystal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// Back to where you were, to be found again.
    CrystalHome,
}

pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    game.signals::<Signal>();
    game.behaviour::<Crystal>("Crystal")?;
    game.behaviour::<Beacon>("Beacon")?;
    game.behaviour::<Ferry>("Ferry")?;
    Ok(())
}
