//! What the project is made of: every game's part of the sim, and the players'
//! controllers. The binary runs them (`main.rs`), and so do the tests, so they
//! play the same.

use okami_engine::{ModuleError, Registry};
use okami_sim::Game;

/// The sim's: the blocks puzzle (crates/blocks), the maze demo (crates/maze), the
/// main menu's behaviours (crates/menu), the 2D demo (crates/platformer), the third person demo's
/// (crates/ruins) and okami's first and third person characters (okami-character). Each acts
/// only on its own components, so the scene decides which one plays.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    blocks::game(game)?;
    maze::game(game)?;
    menu::game(game)?;
    platformer::game(game)?;
    ruins::game(game)?;
    okami_character::game(game)
}

/// What turns the window's keys into the games' signals. They all run, each with
/// signals of its own: those nothing in the scene uses are ignored.
pub fn controllers(registry: &mut Registry) {
    maze::controllers(registry);
    platformer::controllers(registry);
    okami_character::controllers(registry);
}
