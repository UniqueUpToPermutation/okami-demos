//! A 2D demo, being built (okami's docs/design/2d.md): for now a pixel
//! grid painted with tiles. Each tile is a brush type of a `PixelGrid`
//! (okami's pixel brushes) making a sprite of its part of
//! `content/icons/platformer.png`, which is also its icon in the scene
//! editor's Brush Palette.
//!
//! Scene: `content/scenes/platformer.scene.toml` (an orthographic camera,
//! `Scene2D`, the grid). Open it in the scene editor and paint with B.

use okami_engine::ModuleError;
use okami_sim::Game;
use okami_sim::voxel::{BrushIcon, MadeEntity, PixelEvent};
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

/// What the sim runs for the platformer: its tile brushes.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    let material = load::<Material>(game, "platformer.gen.toml#tile.material")?;
    for (at, kind) in TILES.into_iter().enumerate() {
        let material = material.clone();
        game.pixel_brush_fn(kind, 0, move |event| tile(event, &material, at as u32))
            .icon(BrushIcon::image("icons/platformer.png").cell(at as u32 % ATLAS.0, at as u32 / ATLAS.0, ATLAS.0, ATLAS.1))
            .set(SET);
    }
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
