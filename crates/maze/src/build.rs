//! Making a maze from its `VoxelGrid` (okami's voxel brushes,
//! .okami/docs/design/brushes.md): the chunk generator [`chunk`] makes the
//! floor and the static cells merged into boxes ([`merge`], plain, so it's
//! tested alone); the brush block [`MazeBrush`] makes a crate, an elevator
//! or a goal for each cell painted with one.

use std::sync::Arc;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Changed, Client, Query, Server};
use okami_sim::{
    Collider, KinematicBody,
    brush::{BrushSets, BuildChunk, MadeEntity, VOXEL_EVENTS, VoxelChange, VoxelEvents, VoxelGrid, BrushOutputs},
};
use okami_visual::{
    Transform,
    glam::{IVec3, Vec3, Vec4},
    okami_asset::{Material, Mesh, Resource},
    static_mesh::MeshDraw,
};

use crate::components::{Falls, Goal, GoalRing, Maze, Shuttle};

/// The palette's types the maze knows, in its text form's legend
/// ([`legend`]); the static ones are its chunk generator's, the others
/// its brushes'.
pub const STATIC: [&str; 5] = ["wall", "curb", "ledge", "plateau", "goal"];
pub const THINGS: [&str; 3] = ["crate", "elevator", "goal"];

/// A maze's character, as a palette type: `#` wall, `-` curb, `=` ledge,
/// `H` plateau, `G` goal (on plateau), `E` elevator, `c` crate; anything
/// else is floor (` `, `.`, `S`: where the scene puts the player).
pub fn legend(c: char) -> Option<&'static str> {
    Some(match c {
        '#' => "wall",
        '-' => "curb",
        '=' => "ledge",
        'H' => "plateau",
        'G' => "goal",
        'E' => "elevator",
        'c' => "crate",
        _ => return None,
    })
}

/// What a static cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Solid {
    Wall,
    Curb,
    Ledge,
    Plateau,
}

impl Solid {
    /// A palette type's solid (a goal stands on plateau).
    pub fn of(kind: &str) -> Option<Solid> {
        match kind {
            "wall" => Some(Solid::Wall),
            "curb" => Some(Solid::Curb),
            "ledge" => Some(Solid::Ledge),
            "plateau" | "goal" => Some(Solid::Plateau),
            _ => None,
        }
    }

    fn height(self, maze: &Maze) -> f32 {
        match self {
            Solid::Wall => maze.wall_height,
            Solid::Curb => maze.curb_height,
            Solid::Ledge => maze.ledge_height,
            Solid::Plateau => maze.plateau_height,
        }
    }

    fn color(self, maze: &Maze) -> Vec4 {
        match self {
            Solid::Wall | Solid::Plateau => maze.wall_color,
            Solid::Curb | Solid::Ledge => maze.wall_color.lerp(Vec4::ONE, 0.35),
        }
    }
}

/// Solid cells merged: the block from `min`, `size` cells along x and z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MergedBox {
    pub solid: Solid,
    pub min: (i32, i32),
    pub size: (i32, i32),
}

/// A layer's solid cells (`at(x, z)`, within `min`..`min + size`) covered
/// by as few boxes as a greedy pass finds: from each cell not yet covered,
/// as far along x as the kind goes, then as many rows along z as all of
/// that span is the same.
pub fn merge(min: (i32, i32), size: (i32, i32), at: impl Fn(i32, i32) -> Option<Solid>) -> Vec<MergedBox> {
    let (w, d) = (size.0.max(0) as usize, size.1.max(0) as usize);
    let mut covered = vec![vec![false; w]; d];
    let mut out = Vec::new();
    let cell = |x: usize, z: usize| at(min.0 + x as i32, min.1 + z as i32);
    for z in 0..d {
        for x in 0..w {
            let Some(solid) = cell(x, z) else { continue };
            if covered[z][x] {
                continue;
            }
            let same = |x: usize, z: usize, covered: &Vec<Vec<bool>>| cell(x, z) == Some(solid) && !covered[z][x];
            let mut run = 1;
            while x + run < w && same(x + run, z, &covered) {
                run += 1;
            }
            let mut rows = 1;
            while z + rows < d && (x..x + run).all(|x| same(x, z + rows, &covered)) {
                rows += 1;
            }
            for row in covered.iter_mut().skip(z).take(rows) {
                row[x..x + run].fill(true);
            }
            out.push(MergedBox { solid, min: (min.0 + x as i32, min.1 + z as i32), size: (run as i32, rows as i32) });
        }
    }
    out
}

/// The meshes and materials the maze is drawn with.
#[derive(Clone)]
pub struct MazeAssets {
    pub cube: Resource<Mesh>,
    pub solid: Resource<Material>,
    pub glow: Resource<Material>,
}

impl MazeAssets {
    /// A unit cube scaled to `size` at `at`, coloured, maybe solid.
    fn block(&self, name: impl Into<String>, at: Vec3, size: Vec3, color: Vec4, glow: bool, solid: bool) -> MadeEntity {
        let mut draw = MeshDraw::new(self.cube.clone(), if glow { self.glow.clone() } else { self.solid.clone() });
        draw.color = color;
        let made = MadeEntity::new(name).with(Transform::from_translation(at).with_scale(size)).with(draw);
        if solid { made.with(Collider::cuboid(Vec3::ONE)) } else { made }
    }
}

/// The maze's chunk generator: under each layer's painted cells (their
/// bounds) a floor, and its static cells merged into boxes. In the grid's
/// space: cell (x, y, z) from (x, y, z) to (x + 1, y + 1, z + 1) times the
/// cell size; each box rises its type's height from the layer's bottom.
pub fn chunk(maze: &Maze, chunk: &BuildChunk, assets: &MazeAssets) -> Vec<MadeEntity> {
    let cell = chunk.cell();
    let painted: Vec<(IVec3, Option<Solid>)> = chunk.painted().map(|(c, kind)| (c, Solid::of(kind))).collect();
    let mut layers: Vec<i32> = painted.iter().map(|(c, _)| c.y).collect();
    layers.sort();
    layers.dedup();
    let mut out = Vec::new();
    for y in layers {
        let here = || painted.iter().filter(move |(c, _)| c.y == y);
        let lo = here().fold(IVec3::MAX, |m, (c, _)| m.min(*c));
        let hi = here().fold(IVec3::MIN, |m, (c, _)| m.max(*c)) + IVec3::ONE;
        let base = y as f32 * cell.y;
        let size = hi - lo;
        let floor_at = Vec3::new((lo.x + hi.x) as f32 * 0.5 * cell.x, base - 0.5, (lo.z + hi.z) as f32 * 0.5 * cell.z);
        let floor_size = Vec3::new(size.x as f32 * cell.x, 1.0, size.z as f32 * cell.z);
        out.push(assets.block(format!("floor {y}"), floor_at, floor_size, maze.floor_color, false, true));
        let at = |x: i32, z: i32| chunk.now.kind_at(IVec3::new(x, y, z)).and_then(|k| Solid::of(k));
        for (i, b) in merge((lo.x, lo.z), (size.x, size.z), at).into_iter().enumerate() {
            let h = b.solid.height(maze);
            let middle = Vec3::new(
                (b.min.0 as f32 + b.size.0 as f32 * 0.5) * cell.x,
                base + h * 0.5,
                (b.min.1 as f32 + b.size.1 as f32 * 0.5) * cell.z,
            );
            let extent = Vec3::new(b.size.0 as f32 * cell.x, h, b.size.1 as f32 * cell.z);
            out.push(assets.block(format!("block {y}.{i}"), middle, extent, b.solid.color(maze), false, true));
        }
    }
    out
}

/// The brush type `kind` (`crate`, `elevator` or `goal`): what each of its
/// cells makes, from the maze's settings (its grid's `Maze`). Made again
/// when the `Maze` changes (its colours, heights); kept while neighbours
/// change.
#[derive(Ports)]
pub struct MazeBrush {
    #[input(requests = VOXEL_EVENTS)]
    pub events: In<VoxelEvents>,
    #[input]
    pub mazes: In<Query<(Maze, VoxelGrid, BrushSets)>>,
    #[input]
    pub changed: In<Changed<Maze>>,
    #[output]
    pub made: Out<BrushOutputs>,
    kind: Arc<str>,
    assets: MazeAssets,
}

impl MazeBrush {
    pub fn new(kind: &str, assets: MazeAssets) -> Self {
        Self { events: In::default(), mazes: In::default(), changed: In::default(), made: Out::default(), kind: kind.into(), assets }
    }

    /// What a cell of this type makes. What a player pushes or rides is predicted, though the grid
    /// isn't (okami's docs/design/multiplayer.md §3): it moves at once under one's own.
    fn make(&self, maze: &Maze, grid: &VoxelGrid, cell: IVec3) -> Vec<MadeEntity> {
        let centre = grid.centre(cell);
        let floor = Vec3::new(centre.x, cell.y as f32 * grid.cell.y, centre.z);
        let a = &self.assets;
        let predicted = Server { predicted: true };
        match &*self.kind {
            "crate" => vec![
                a.block("crate", floor + Vec3::Y * 0.41, Vec3::splat(0.8), maze.crate_color, false, true)
                    .with(KinematicBody { mass: maze.crate_mass, ..KinematicBody::default() })
                    .with(Falls::default())
                    .with(predicted),
            ],
            "elevator" => vec![
                a.block("platform", floor + Vec3::Y * 0.1, Vec3::new(0.96, 0.2, 0.96), maze.platform_color, false, true)
                    .with(KinematicBody { mass: f32::INFINITY, ..KinematicBody::default() })
                    .with(Shuttle { to: Vec3::Y * (maze.plateau_height - 0.2), ..Shuttle::default() })
                    .with(predicted),
            ],
            "goal" => {
                let at = floor + Vec3::Y * (maze.plateau_height + 0.03);
                vec![
                    a.block("goal", at, Vec3::new(0.8, 0.06, 0.8), Vec4::new(1.0, 0.75, 0.1, 1.0), true, false).with(Goal::default()),
                    MadeEntity::new("ring").under("goal").with(Transform::default()).with(Client {}).with(GoalRing {}),
                ]
            }
            _ => Vec::new(),
        }
    }
}

#[okami_block::block]
impl Block for MazeBrush {
    fn process(&mut self, io: &Io) {
        let events = io.read(self.events);
        let changed = io.read(self.changed);
        let mine = events.of(&self.kind);
        if mine.is_empty() && changed.set().is_empty() {
            return;
        }
        let mazes = io.read(self.mazes);
        let mazes = mazes.view();
        let defaults = Maze::default();
        let mut made = io.write(self.made);
        for event in mine {
            if event.change == VoxelChange::Create {
                let maze = mazes.get(event.grid).map_or(&defaults, |(m, ..)| m);
                made.push(event.made(self.make(maze, &event.now, event.cell)));
            }
        }
        // A maze's settings changed: its cells of this type made again.
        let created: Vec<_> = mine.iter().filter(|e| e.change == VoxelChange::Create).map(|e| (e.grid, e.cell)).collect();
        for &grid in changed.set() {
            let Some((maze, voxels, brushes)) = mazes.get(grid) else { continue };
            let Some(id) = brushes.palette.id_of(&self.kind) else { continue };
            for (cell, _) in voxels.cells.painted().filter(|(_, n)| *n == id) {
                if !created.contains(&(grid, cell)) {
                    let key = okami_sim::brush::MadeKey::Cell(cell);
                    made.push(okami_sim::brush::Made { grid, key, entities: self.make(maze, voxels, cell) });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at<'a>(rows: &'a [&str]) -> impl Fn(i32, i32) -> Option<Solid> + 'a {
        move |x, z| {
            let c = rows.get(z as usize)?.chars().nth(x as usize)?;
            Solid::of(legend(c)?)
        }
    }

    #[test]
    fn runs_of_a_kind_become_the_largest_boxes() {
        let rows = ["####", "#--#", "#--#", "####"];
        let blocks: Vec<_> = merge((0, 0), (4, 4), at(&rows)).into_iter().map(|b| (b.solid, b.min, b.size)).collect();
        assert_eq!(
            blocks,
            vec![
                (Solid::Wall, (0, 0), (4, 1)),
                (Solid::Wall, (0, 1), (1, 3)),
                (Solid::Curb, (1, 1), (2, 2)),
                (Solid::Wall, (3, 1), (1, 3)),
                (Solid::Wall, (1, 3), (2, 1)),
            ]
        );
    }

    #[test]
    fn the_rest_of_the_legend() {
        let rows = ["HG", "Ec?"];
        let blocks = merge((0, 0), (3, 2), at(&rows));
        assert_eq!(blocks, [MergedBox { solid: Solid::Plateau, min: (0, 0), size: (2, 1) }], "G is plateau too");
        assert_eq!(legend('E'), Some("elevator"));
        assert_eq!(legend('c'), Some("crate"));
        assert_eq!(legend('?'), None);
        assert_eq!(legend('S'), None, "S is floor");
    }

    #[test]
    fn merging_works_anywhere_on_the_grid() {
        let solid = |x: i32, z: i32| ((-5..-2).contains(&x) && z == -7).then_some(Solid::Ledge);
        assert_eq!(merge((-6, -8), (5, 3), solid), [MergedBox { solid: Solid::Ledge, min: (-5, -7), size: (3, 1) }]);
    }
}
