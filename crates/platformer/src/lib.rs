//! A 2D demo (okami's docs/design/2d.md): a platformer. A/D or ←/→ run,
//! Space, W or ↑ jump (higher the longer it's held). Take the coins, keep
//! off the spikes, reach the flag.
//!
//! - the level is a `PixelGrid` (okami's pixel brushes): each tile type a
//!   brush making a sprite of its part of `content/icons/platformer.png`
//!   (also its icon in the scene editor's Brush Palette); the coins,
//!   spikes and flag marked for the rules ([`components::Coin`],
//!   [`components::Hazard`], [`components::Goal`]); its chunk generator
//!   ([`level::platforms`], settings [`components::Platforms`]) merges the
//!   solid tiles into box colliders;
//! - [`run::Run`] turns the keys into the [`components::Runner`]'s velocity
//!   on okami's kinematic bodies (gravity the game's) and shows it;
//!   [`run::FollowRunner`] keeps the camera on it;
//! - [`level::Rules`]: a coin touched is taken (its cell erased at run
//!   time, `SetPixels`), spikes or falling off start again, the flag wins
//!   (then the level starts again, the coins back).
//!
//! Scene: `content/scenes/platformer.scene.toml` (an orthographic camera,
//! `Scene2D`, the grid, the runner). ▶ in the scene editor, or
//! `OKAMI_SCENE=scenes/platformer.scene.toml cargo run -p app`; paint the
//! level with B.

pub mod components;
pub mod level;
pub mod run;

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_sim::voxel::{BrushIcon, MadeEntity, PixelEvent};

use components::{Coin, Goal, Hazard};
use okami_visual::glam::{Vec2, Vec4};
use okami_visual::okami_asset::{Asset, ContentPort, Material, Resource, registry};
use okami_visual::Transform;
use okami_visual::sprite::SpriteDraw;

/// The brush set the tiles are in: a platformer's grid is painted with them.
pub const SET: &str = "platformer";

/// The tile types, in the atlas's order (4 × 2 cells, left to right, then
/// down).
pub const TILES: [&str; 6] = ["ground", "dirt", "brick", "coin", "spike", "flag"];

/// The atlas's columns and rows.
const ATLAS: (u32, u32) = (4, 2);

/// What the sim runs for the platformer: its components, tile brushes,
/// chunk generator and blocks.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    register_components()?;
    let material = load::<Material>(game, "platformer.gen.toml#tile.material")?;
    for (at, kind) in TILES.into_iter().enumerate() {
        let material = material.clone();
        game.pixel_brush_fn(kind, 0, move |event| {
            let made = tile(event, &material, at as u32);
            // What the rules look for.
            match kind {
                "coin" => made.into_iter().map(|m| m.with(Coin {})).collect(),
                "spike" => made.into_iter().map(|m| m.with(Hazard {})).collect(),
                "flag" => made.into_iter().map(|m| m.with(Goal {})).collect(),
                _ => made,
            }
        })
            .icon(BrushIcon::image("icons/platformer.png").cell(at as u32 % ATLAS.0, at as u32 / ATLAS.0, ATLAS.0, ATLAS.1))
            .set(SET);
    }
    game.pixel_chunk_generator::<components::Platforms>(level::platforms);
    game.add("run", run::Run::default);
    game.add("follow runner", run::FollowRunner::default);
    game.add("rules", level::Rules::default);
    Ok(())
}

/// The components scene files can hold.
fn register_components() -> Result<(), ModuleError> {
    use components::*;
    let mut registry = okami_ecs::ComponentRegistry::global().write().unwrap_or_else(|p| p.into_inner());
    let err = |e: okami_ecs::ComponentError| -> ModuleError { e.to_string().into() };
    registry.add_with_defaults::<Runner>("Runner").map_err(err)?;
    registry.add_with_defaults::<Look>("Look").map_err(err)?;
    registry.add_with_defaults::<Platforms>("Platforms").map_err(err)?;
    registry.add_with_defaults::<Follow>("Follow").map_err(err)?;
    Ok(())
}

/// A tile's sprite: the size of its cell, at its centre, facing the camera
/// (+Z), showing the atlas's cell `at`.
fn tile(event: &PixelEvent, material: &Resource<Material>, at: u32) -> Vec<MadeEntity> {
    let size = event.now.cell_size();
    let sprite = SpriteDraw::new(material.clone())
        .with_size(size)
        .with_anchor(Vec2::splat(0.5))
        .with_uv_rect(uv_rect(at))
        .with_color(Vec4::ONE);
    vec![MadeEntity::new("tile").with(Transform::from_translation(event.now.centre(event.cell))).with(sprite)]
}

/// The atlas's cell `at` as `[u0, v0, u1, v1]`, (u0, v0) its top left;
/// half a texel in from its edges, so filtering never reaches a neighbour.
pub fn uv_rect(at: u32) -> [f32; 4] {
    const TEXEL: f32 = 0.5 / 256.0;
    let (w, h) = (1.0 / ATLAS.0 as f32, 1.0 / ATLAS.1 as f32);
    let (u, v) = ((at % ATLAS.0) as f32 * w, (at / ATLAS.0) as f32 * h);
    [u + TEXEL, v + TEXEL, u + w - TEXEL, v + h - TEXEL]
}

/// The asset at `path`, through content (which comes before the sim).
fn load<T: Asset>(game: &Game<'_>, path: &str) -> Result<Resource<T>, ModuleError> {
    let port = ContentPort::<T>::from_engine(&game.context().engine())
        .map_err(|err| -> ModuleError { format!("{path}: nothing loads a {} ({err})", T::KIND).into() })?;
    Ok(registry().load(&port, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use okami_sim::voxel::PixelGrid;
    use okami_visual::glam::{IVec2, UVec2};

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
    fn level() -> PixelGrid {
        let mut grid = PixelGrid::new(Vec2::ONE, UVec2::splat(16));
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
            println!("palette = {}\ncells = \"{}\"", level.palette_text(), level.cells_text());
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/scenes/platformer.scene.toml");
        let scene: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let entities = scene["entity"].as_array().unwrap();
        let grid = entities.iter().find_map(|e| e.get("PixelGrid")).expect("the scene's grid");
        let grid: PixelGrid = grid.clone().try_into().unwrap();
        assert_eq!(grid.palette, level.palette);
        assert_eq!(grid.cells, level.cells);
        assert_eq!(grid.sets, [SET]);
    }

    /// Each tile's part of the atlas is inside its own cell.
    #[test]
    fn tiles_show_their_own_cell() {

        let [u0, v0, u1, v1] = uv_rect(5);
        assert!(u0 > 0.25 && u1 < 0.5 && v0 > 0.5 && v1 < 1.0, "the flag, the second row's second");
        assert!(uv_rect(3)[2] < 1.0 && uv_rect(3)[0] > 0.75);
    }
}
