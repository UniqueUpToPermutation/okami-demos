//! The game: a cube rolling over a floating collection of blocks, painting
//! their faces (no gravity: walls and ceilings too).
//!
//! - [`level::BlockBrush`] makes each block of the level's voxel grid and a
//!   tile on every reachable face; [`level::Tiles`] draws tiles in their
//!   paint and their goals (pulsing rings, the `goal` material; in the
//!   scene editor too); [`level::Level`]
//!   says when every goal is met;
//! - [`navigation::Navigation`] makes the graph of every way to roll;
//! - [`player::PlayerPaint`] paints what the player lands on (or takes its
//!   colour);
//! - [`ways`] keeps the cubes out of each other's cells;
//! - [`controller::DrawHints`] draws the way to the place under the mouse;
//! - [`signals::Signal`] are the signals its behaviours send;
//! - [`behaviours`] are the game's own blocks for the scenes' behaviours,
//!   which do the rest: the controller's sends the player to the face
//!   clicked and shows the way to the one under the mouse, the player's finds the way and rolls it there, the camera's
//!   turns it when a key is pressed.
//!
//! Scenes (content/scenes): `level.scene.toml` (blocks,
//! lights, and an instance of each of the next three), `player.prefab.toml`,
//! `controller.prefab.toml`, `camera.prefab.toml`. Which cells are solid comes
//! from the blocks' `Collider`s, through the sim's collision world.

pub mod behaviours;
pub mod components;
pub mod controller;
pub mod grid;
pub mod level;
pub mod navigation;
pub mod player;
pub mod roller;
pub mod signals;
pub mod ways;

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_visual::okami_asset::{Asset, ContentPort, Material, Mesh, Resource, registry};

/// The collision layer the level's blocks are on (`Collider.layers`): the
/// project's `level` (`[modules.sim.collision_layers]`; every layer if it
/// has none).
pub fn level_layer() -> okami_sim::CollisionLayers {
    okami_sim::CollisionLayers::named(["level"]).unwrap_or_else(|err| {
        eprintln!("blocks: {err}: the level's blocks are on every layer");
        okami_sim::CollisionLayers::ALL
    })
}

/// What the sim runs: the game's components, and its blocks.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    register_components()?;
    // The level's blocks are a voxel grid's cells (okami's voxel brushes):
    // each painted `block` makes a block and a tile on each open face; the
    // scene's overrides of tiles give them paint and goals.
    let assets = std::sync::Arc::new(level::LevelAssets {
        block_mesh: load::<Mesh>(game, "blocks.gen.toml#block.mesh")?,
        block_material: load::<Material>(game, "blocks.gen.toml#block.material")?,
        tile_mesh: load::<Mesh>(game, "blocks.gen.toml#tile.mesh")?,
        tile_material: load::<Material>(game, "blocks.gen.toml#tile.material")?,
        goal_mesh: load::<Mesh>(game, "blocks.gen.toml#goal.mesh")?,
        goal_material: load::<Material>(game, "blocks.gen.toml#goal.material")?,
    });
    let tiles = assets.clone();
    // In the `blocks` brush set: the level's grid is painted with it alone.
    game.voxel_brush(level::BLOCK, 1, move || level::BlockBrush::new(assets.clone())).set("blocks");
    game.add("tiles", move || level::Tiles::new(tiles.clone()));
    game.add("level", level::Level::default);
    game.add("navigation", navigation::Navigation::default);
    behaviours::register(game)?;
    game.behaviour::<roller::Roller>("Roller")?;
    game.add("right of way", ways::RightOfWay::default);
    game.add("player paint", player::PlayerPaint::default);
    game.add("draw hints", controller::DrawHints::default);
    Ok(())
}

/// The components scene files can hold.
fn register_components() -> Result<(), ModuleError> {
    use components::*;
    let mut registry = okami_ecs::ComponentRegistry::global().write().unwrap_or_else(|p| p.into_inner());
    let err = |e: okami_ecs::ComponentError| -> ModuleError { e.to_string().into() };
    registry.add_with_defaults::<Block>("Block").map_err(err)?;
    registry.add_with_defaults::<Tile>("Tile").map_err(err)?;
    registry.add::<TileFace>("TileFace").map_err(err)?;
    registry.add::<RollCells>("RollCells").map_err(err)?;
    registry.add::<LevelProgress>("LevelProgress").map_err(err)?;
    registry.add_with_defaults::<GoalPulse>("GoalPulse").map_err(err)?;
    registry.add_with_defaults::<Player>("Player").map_err(err)?;
    registry.add_with_defaults::<PlayerBody>("PlayerBody").map_err(err)?;
    registry.add_with_defaults::<RollGraph>("RollGraph").map_err(err)?;
    registry.add_with_defaults::<CharacterController>("CharacterController").map_err(err)?;
    registry.add_state::<components::Standing>("Standing").map_err(err)?;
    registry.add_state::<components::Way>("Way").map_err(err)?;
    registry.add_state::<components::PlayerState>("PlayerState").map_err(err)?;
    Ok(())
}

/// The asset at `path`, through content (which comes before the sim).
fn load<T: Asset>(game: &Game<'_>, path: &str) -> Result<Resource<T>, ModuleError> {
    let port = ContentPort::<T>::from_engine(&game.context().engine())
        .map_err(|err| -> ModuleError { format!("{path}: nothing loads a {} ({err})", T::KIND).into() })?;
    Ok(registry().load(&port, path))
}
