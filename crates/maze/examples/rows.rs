//! A maze drawn as text, as its `VoxelGrid` and `BrushSets` (TOML to paste under a scene's
//! entity), until the scene editor paints grids: a row per line, the first
//! row at z 0 running along +x, later rows towards +z; the characters as
//! `maze::build::legend` reads them (`#` wall, `-` curb, `=` ledge, `H`
//! plateau, `G` goal, `E` elevator, `c` crate; anything else floor).
//!
//! ```sh
//! cargo run -p maze --example rows -- maze.txt
//! ```

use okami_sim::voxel::{PaintedVoxels, VoxelGrid};
use okami_visual::glam::{IVec3, UVec3, Vec3};

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: rows <file>");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| {
        eprintln!("{path}: {err}");
        std::process::exit(1);
    });
    print!("{}", grid_toml(&text));
}

/// The palette: every type the maze knows, numbered in the legend's order.
const PALETTE: [&str; 7] = ["wall", "curb", "ledge", "plateau", "goal", "elevator", "crate"];

fn grid_toml(text: &str) -> String {
    let mut grid = PaintedVoxels::from(VoxelGrid::new(Vec3::ONE, UVec3::new(32, 4, 32)));
    for (i, kind) in PALETTE.iter().enumerate() {
        grid = grid.with_kind(i as u32 + 1, kind);
    }
    for (z, row) in text.lines().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if let Some(kind) = maze::build::legend(c) {
                let id = grid.brushes.palette.id_of(kind).expect("in the palette");
                grid.paint(IVec3::new(x as i32, 0, z as i32), id);
            }
        }
    }
    let palette: Vec<String> = PALETTE.iter().enumerate().map(|(i, k)| format!("{} = \"{k}\"", i + 1)).collect();
    let cells = toml::Value::try_from(&grid.grid).expect("a grid writes")["cells"].as_str().unwrap_or_default().to_owned();
    format!(
        "[entity.VoxelGrid]\ncell = [1, 1, 1]\nchunk = [32, 4, 32]\ncells = \"{cells}\"\n[entity.BrushSets]\nsets = [\"maze\"]\npalette = {{ {} }}\n",
        palette.join(", ")
    )
}
