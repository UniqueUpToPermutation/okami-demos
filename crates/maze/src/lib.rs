//! A demo: a character walked around a block maze, on okami's kinematic
//! bodies. WASD or the arrows walk, Space jumps, F digs out the wall
//! faced and G builds one (the maze changed as it's played). Low curbs are stepped
//! over, ledges jumped onto, crates pushed (they're kinematic bodies too,
//! lighter than the player), and an elevator (a body of infinite mass)
//! carries the player up to the plateau with the goal.
//!
//! - the maze is a `VoxelGrid` (okami's voxel brushes): its chunk
//!   generator ([`build::chunk`], settings [`components::Maze`]) makes the
//!   floor and the static cells merged into boxes, its brush types
//!   ([`build::MazeBrush`]) the crates, elevators and goal;
//! - [`walk::Walk`] turns the keys into the [`components::Walker`]'s
//!   velocity, adds gravity (the game's, not okami's) and turns its body;
//! - [`players`]: the camera on one's own walker, each in its player's colour;
//! - [`props::Shuttles`] runs the elevators, [`props::Exit`] watches the goal;
//! - [`dig::Dig`] digs and builds cells as it's played, by signals to the grid: the
//!   chunk generator builds the maze again around them;
//! - [`lamp`]: the `lamp` face brush of CSG objects (`content/scenes/csg.scene.toml`).
//!
//! Scene: `content/scenes/maze.scene.toml`. Run it with
//! `OKAMI_SCENE=scenes/maze.scene.toml cargo run -p app`, or ▶ in the scene
//! editor, which shows the maze as the game makes it. `cargo run -p maze
//! --example rows -- <file>` turns a maze drawn as text into its grid.

pub mod build;
pub mod components;
pub mod controller;
pub mod dig;
pub mod lamp;
pub mod players;
pub mod props;
pub mod walk;

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_visual::okami_asset::{Asset, ContentPort, Material, Mesh, Resource, registry};

/// What the sim runs for the maze: its components and its blocks.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    register_components()?;
    game.signals::<controller::Signal>();
    let cube = load::<Mesh>(game, "maze/block.mesh.toml")?;
    let solid = load::<Material>(game, "maze/block.material.toml")?;
    let glow = load::<Material>(game, "maze/glow.material.toml")?;
    let assets = build::MazeAssets { cube, solid, glow: glow.clone() };
    for kind in build::THINGS {
        let assets = assets.clone();
        let brush = game.voxel_brush(kind, 0, move || build::MazeBrush::new(kind, assets.clone())).set(SET);
        if let Some(icon) = icon(kind) {
            brush.icon(icon);
        }
    }
    // The static types are the chunk generator's: nothing made per cell.
    for kind in build::STATIC.into_iter().filter(|k| !build::THINGS.contains(k)) {
        let brush = game.voxel_brush_fn(kind, 0, |_| Vec::new()).set(SET);
        if let Some(icon) = icon(kind) {
            brush.icon(icon);
        }
    }
    game.chunk_generator::<components::Maze>(move |maze, chunk| build::chunk(maze, chunk, &assets));
    let lamp_glow = glow.clone();
    game.face_brush_type::<lamp::Lamp>("lamp", move |p, face| lamp::make(p, face, &lamp_glow)).set("lamps");
    game.add("walk", walk::Walk::default);
    game.add("chase walker", players::ChaseWalker::default);
    game.add("wear colors", players::WearColors::default);
    game.add("shuttles", props::Shuttles::default);
    game.add("exit", props::Exit::default);
    game.add("dig", dig::Dig::default);
    Ok(())
}

/// The maze's controller, for the program to run beside the window.
pub fn controllers(registry: &mut okami_engine::Registry) {
    registry.controller("maze", controller::Controller::default);
}

/// The brush set the maze's types are in: its grid is painted with them.
pub const SET: &str = "maze";

/// A brush type's icon in the scene editor's palette: its cell of
/// `content/icons/maze.png` (4 × 2 icons of 64 pixels).
fn icon(kind: &str) -> Option<okami_sim::voxel::BrushIcon> {
    const ORDER: [&str; 7] = ["wall", "curb", "ledge", "plateau", "goal", "elevator", "crate"];
    let at = ORDER.iter().position(|k| *k == kind)? as u32;
    Some(okami_sim::voxel::BrushIcon::image("icons/maze.png").cell(at % 4, at / 4, 4, 2))
}

/// The components scene files can hold.
fn register_components() -> Result<(), ModuleError> {
    use components::*;
    let mut registry = okami_ecs::ComponentRegistry::global().write().unwrap_or_else(|p| p.into_inner());
    let err = |e: okami_ecs::ComponentError| -> ModuleError { e.to_string().into() };
    registry.add_with_defaults::<Maze>("Maze").map_err(err)?;
    registry.add_with_defaults::<Walker>("Walker").map_err(err)?;
    registry.add_with_defaults::<Facing>("Facing").map_err(err)?;
    registry.add_with_defaults::<PlayerColor>("PlayerColor").map_err(err)?;
    registry.add_with_defaults::<Chase>("Chase").map_err(err)?;
    registry.add_with_defaults::<Falls>("Falls").map_err(err)?;
    registry.add_with_defaults::<Shuttle>("Shuttle").map_err(err)?;
    registry.add_with_defaults::<Goal>("Goal").map_err(err)?;
    registry.add::<GoalRun>("GoalRun").map_err(err)?;
    registry.add_state::<walk::Walking>("Walking").map_err(err)?;
    registry.add_state::<props::ShuttleRun>("ShuttleRun").map_err(err)?;
    Ok(())
}

/// The asset at `path`, through content (which comes before the sim).
fn load<T: Asset>(game: &Game<'_>, path: &str) -> Result<Resource<T>, ModuleError> {
    let port = ContentPort::<T>::from_engine(&game.context().engine())
        .map_err(|err| -> ModuleError { format!("{path}: nothing loads a {} ({err})", T::KIND).into() })?;
    Ok(registry().load(&port, path))
}
