//! A 2D demo (okami's docs/design/2d.md): a platformer. A/D or ←/→ run,
//! Space, W or ↑ jump (higher the longer it's held). Take the coins, keep
//! off the spikes, reach the flag.
//!
//! - the level is a `PixelGrid` painted with content brushes (okami's
//!   docs/design/content-brushes.md): `content/platformer/tiles.brushes.toml`'s
//!   tileset cuts `content/icons/platformer.png` into tiles, each a brush
//!   of a type (also its icon in the scene editor's Brush Palette): ground,
//!   dirt and brick the engine's `collider` (ground drawn in subtiles,
//!   its corners and edges chosen by its neighbours); the coins, spikes and flag
//!   this crate's `pickup`, `hazard` and `goal`, marked for the rules
//!   ([`components::Coin`], [`components::Hazard`], [`components::Goal`]);
//! - [`run::Run`] turns the keys into the [`components::Runner`]'s velocity
//!   on okami's kinematic bodies (gravity the game's) and shows it;
//!   [`run::FollowRunner`] keeps the camera on it;
//! - [`level::Rules`]: a coin touched is taken (its cell erased at run
//!   time, `SignalMail::paint`), spikes or falling off start again, the flag wins
//!   (then the level starts again, the coins back).
//!
//! Scene: `content/scenes/platformer.scene.toml` (an orthographic camera,
//! `Scene2D`, the grid, a runner for each of four players,
//! `content/prefabs/runner.prefab.toml`; the second to the fourth are off until
//! somebody joins). ▶ in the scene editor, or
//! `OKAMI_SCENE=scenes/platformer.scene.toml cargo run -p app`; paint the
//! level with B.

pub mod components;
pub mod controller;
pub mod level;
pub mod run;
pub mod signals;

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_sim::brush::{MadeEntity, PixelEvent, Tile};
use okami_visual::okami_asset::{Asset, ContentPort, Material, Resource, registry};

use components::{Coin, Goal, Hazard};

/// The level's brush set: `platformer/tiles.brushes.toml`'s tileset, its tiles the
/// brushes (okami's docs/design/content-brushes.md). The level's grid
/// names it.
pub const BRUSHES: &str = "platformer/tiles.brushes.toml";

/// A `pickup` brush's properties: what its coin is worth.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pickup {
    pub value: u32,
}

impl Default for Pickup {
    fn default() -> Self {
        Self { value: 1 }
    }
}

/// A brush type that takes no properties.
#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct NoProperties {}

/// What the sim runs for the platformer: its components, the brush types
/// its tiles are (`pickup`, `hazard`, `goal`; ground, dirt and brick are
/// the engine's `collider`), and its blocks.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    register_components()?;
    signals::register(game)?;
    game.pixel_brush_type::<Pickup>("pickup", |p, tile, event| marked(tile, event, Coin { value: p.value }));
    game.pixel_brush_type::<NoProperties>("hazard", |_, tile, event| marked(tile, event, Hazard {}));
    game.pixel_brush_type::<NoProperties>("goal", |_, tile, event| marked(tile, event, Goal {}));
    game.add("run", run::Run::default);
    game.add("follow runner", run::FollowRunner::default);
    let rings = load::<Material>(game, "platformer/rings.material.toml")?;
    game.add("rules", move || level::Rules::new(rings.clone()));
    Ok(())
}

/// The platformer's controller, for the program to run beside the window.
pub fn controllers(registry: &mut okami_engine::Registry) {
    registry.controller("platformer", controller::Controller::default);
}

/// The tile's sprite, marked with `mark` for the rules.
fn marked<C: okami_ecs::Component>(tile: &Tile<'_>, event: &PixelEvent, mark: C) -> Vec<MadeEntity> {
    tile.sprite(event).with(mark).into()
}

/// The asset at `path`, through content (which comes before the sim).
fn load<T: Asset>(game: &Game<'_>, path: &str) -> Result<Resource<T>, ModuleError> {
    let port = ContentPort::<T>::from_engine(&game.context().engine())
        .map_err(|err| -> ModuleError { format!("{path}: nothing loads a {} ({err})", T::KIND).into() })?;
    Ok(registry().load(&port, path))
}

/// The components scene files can hold, and those made while playing.
fn register_components() -> Result<(), ModuleError> {
    use components::*;
    let mut registry = okami_ecs::ComponentRegistry::global().write().unwrap_or_else(|p| p.into_inner());
    let err = |e: okami_ecs::ComponentError| -> ModuleError { e.to_string().into() };
    registry.add_with_defaults::<Runner>("Runner").map_err(err)?;
    registry.add_with_defaults::<Look>("Look").map_err(err)?;
    registry.add_with_defaults::<Level>("Level").map_err(err)?;
    registry.add_with_defaults::<Follow>("Follow").map_err(err)?;
    registry.add_state::<run::Running>("Running").map_err(err)?;
    registry.add_state::<run::Controls>("Controls").map_err(err)?;
    registry.add_state::<run::Restart>("Restart").map_err(err)?;
    registry.add_state::<level::LevelState>("LevelState").map_err(err)?;
    registry.add_state::<level::Rings>("Rings").map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use okami_sim::brush::{BrushSets, PaintedPixels, PixelGrid};
    use okami_visual::glam::{IVec2, UVec2, Vec2};

    /// The tiles, in the atlas's order: the palette's 1 to 6.
    const TILES: [&str; 6] = ["ground", "dirt", "brick", "coin", "spike", "flag"];

    /// The scene's starter level, top row first: `G` ground, `d` dirt, `B`
    /// brick, `c` coin, `^` spike, `F` flag.
    const LEVEL: &str = "
                          F
              c c c      BB
           BBBBBBBBB     BB
     c                  BBB
    BBB       ^^    BBBBBBB
GGGGGGGGGGG  GGGGGGGGGGGGGGGG
ddddddddddd  dddddddddddddddd
";

    /// [`LEVEL`] as a grid: its bottom row at y = 0.
    fn level() -> PaintedPixels {
        let mut grid = PaintedPixels::from(PixelGrid::new(Vec2::ONE, UVec2::splat(16)));
        for (id, kind) in TILES.iter().enumerate() {
            grid = grid.with_kind(id as u32 + 1, kind);
        }
        let rows: Vec<&str> = LEVEL.trim_matches('\n').lines().collect();
        for (y, row) in rows.iter().rev().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                let kind = match ch {
                    'G' => 1,
                    'd' => 2,
                    'B' => 3,
                    'c' => 4,
                    '^' => 5,
                    'F' => 6,
                    _ => continue,
                };
                grid.paint(IVec2::new(x as i32, y as i32), kind);
            }
        }
        grid
    }

    /// The scene file's grid is the level (`PRINT_LEVEL=1`: its cells and
    /// palette, to paste into the file after changing [`LEVEL`]).
    #[test]
    fn the_scene_holds_the_level() {
        let level = level();
        if std::env::var("PRINT_LEVEL").is_ok() {
            println!("palette = {}\ncells = \"{}\"", level.brushes.palette_text(), level.cells_text());
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/scenes/platformer.scene.toml");
        let scene: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let entities = scene["entity"].as_array().unwrap();
        let entity = entities.iter().find(|e| e.get("PixelGrid").is_some()).expect("the scene's grid");
        let grid: PixelGrid = entity["PixelGrid"].clone().try_into().unwrap();
        let brushes: BrushSets = entity["BrushSets"].clone().try_into().unwrap();
        assert_eq!(brushes.palette, level.brushes.palette);
        assert_eq!(grid.cells, level.cells);
        assert_eq!(brushes.sets, [BRUSHES]);
    }

    /// The tileset gives the tiles, in the atlas's order, the brush types
    /// this crate (and the engine) has.
    #[test]
    fn the_tileset_names_each_tile_and_its_type() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/platformer/tiles.brushes.toml");
        let file: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let tiles = &file["generators"]["tiles"]["nodes"]["sheet"]["tiles"];
        let found: Vec<(&str, &str)> = [0, 2, 3, 6, 7, 10]
            .iter()
            .map(|i| {
                let tile = &tiles[i.to_string().as_str()];
                (tile["name"].as_str().unwrap(), tile["type"].as_str().unwrap())
            })
            .collect();
        let types = ["collider", "collider", "collider", "pickup", "hazard", "goal"];
        assert_eq!(found, TILES.into_iter().zip(types).collect::<Vec<_>>());
        assert_eq!(tiles["0"]["look"].as_str(), Some("subtiles"), "ground in subtiles");
    }
}
