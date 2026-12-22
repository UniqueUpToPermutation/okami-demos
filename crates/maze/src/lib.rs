//! A demo: a character walked around a block maze, on okami's kinematic
//! bodies. WASD or the arrows walk, Space jumps. Low curbs are stepped
//! over, ledges jumped onto, crates pushed (they're kinematic bodies too,
//! lighter than the player), and an elevator (a body of infinite mass)
//! carries the player up to the plateau with the goal.
//!
//! - [`build::BuildMaze`] builds each [`components::Maze`] from its text;
//! - [`walk::Walk`] turns the keys into the [`components::Walker`]'s
//!   velocity, adds gravity (the game's, not okami's) and turns its body;
//! - [`props::Shuttles`] runs the elevators, [`props::Exit`] watches the goal.
//!
//! Scene: `content/scenes/maze.scene.toml`. Run it with
//! `OKAMI_SCENE=scenes/maze.scene.toml cargo run -p app`, or ▶ in the scene
//! editor. The maze is built when the game starts, so the scene editor
//! shows only the character until then.

pub mod build;
pub mod components;
pub mod props;
pub mod walk;

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_visual::okami_asset::{Asset, ContentPort, Material, Mesh, Resource, registry};

/// What the sim runs for the maze: its components and its blocks.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    register_components()?;
    let cube = load::<Mesh>(game, "maze.gen.toml#block.mesh")?;
    let solid = load::<Material>(game, "maze.gen.toml#block.material")?;
    let glow = load::<Material>(game, "maze.gen.toml#glow.material")?;
    game.add("build maze", build::BuildMaze::new(cube, solid, glow));
    game.add("walk", walk::Walk::default());
    game.add("shuttles", props::Shuttles::default());
    game.add("exit", props::Exit::default());
    Ok(())
}

/// The components scene files can hold.
fn register_components() -> Result<(), ModuleError> {
    use components::*;
    let mut registry = okami_ecs::ComponentRegistry::global().write().unwrap_or_else(|p| p.into_inner());
    let err = |e: okami_ecs::ComponentError| -> ModuleError { e.to_string().into() };
    registry.add_with_defaults::<Maze>("Maze").map_err(err)?;
    // Its walls are entities of the world: a dump writes them, not it.
    registry.set_generates("Maze").map_err(err)?;
    registry.add_with_defaults::<Walker>("Walker").map_err(err)?;
    registry.add_with_defaults::<Facing>("Facing").map_err(err)?;
    registry.add_with_defaults::<Falls>("Falls").map_err(err)?;
    registry.add_with_defaults::<Shuttle>("Shuttle").map_err(err)?;
    registry.add_with_defaults::<Goal>("Goal").map_err(err)?;
    Ok(())
}

/// The asset at `path`, through content (which comes before the sim).
fn load<T: Asset>(game: &Game<'_>, path: &str) -> Result<Resource<T>, ModuleError> {
    let port = ContentPort::<T>::from_engine(&game.context().engine())
        .map_err(|err| -> ModuleError { format!("{path}: nothing loads a {} ({err})", T::KIND).into() })?;
    Ok(registry().load(&port, path))
}
