//! Building a [`Maze`]: its text read into pieces ([`layout`], plain, so
//! it's tested alone), then made into entities under the maze's own
//! ([`BuildMaze`]).

use std::collections::HashSet;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Entity, Parent, Query, Spawn, Store};
use okami_sim::{Collider, KinematicBody};
use okami_visual::{
    Transform,
    glam::{Vec3, Vec4},
    okami_asset::{Material, Mesh, Resource},
    static_mesh::MeshDraw,
};

use crate::components::{Falls, Goal, Maze, Shuttle};

/// What a solid cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Solid {
    Wall,
    Curb,
    Ledge,
    Plateau,
}

impl Solid {
    fn of(c: char) -> Option<Solid> {
        match c {
            '#' => Some(Solid::Wall),
            '-' => Some(Solid::Curb),
            '=' => Some(Solid::Ledge),
            'H' | 'G' => Some(Solid::Plateau),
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
}

/// A piece of a maze, by cells: (column, row).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// Solid cells merged: the block from `min`, `size` cells along x and z.
    Block { solid: Solid, min: (usize, usize), size: (usize, usize) },
    Goal((usize, usize)),
    Elevator((usize, usize)),
    Crate((usize, usize)),
}

/// A maze's text as pieces, and how big it is (columns, rows). Each kind
/// of solid cell is covered by as few boxes as a greedy pass finds: from
/// each cell not yet covered, as far along the row as the kind goes, then
/// as many rows down as all of that span is the same. Characters it
/// doesn't know are floor, each said once in `unknown`.
pub fn layout(rows: &[String]) -> (Vec<Piece>, (usize, usize), Vec<char>) {
    let grid: Vec<Vec<char>> = rows.iter().map(|r| r.chars().collect()).collect();
    let width = grid.iter().map(Vec::len).max().unwrap_or(0);
    let at = |c: usize, r: usize| grid.get(r).and_then(|row| row.get(c)).copied().unwrap_or(' ');
    let mut pieces = Vec::new();
    let mut unknown = Vec::new();
    let mut covered = vec![vec![false; width]; grid.len()];
    for r in 0..grid.len() {
        for c in 0..width {
            let ch = at(c, r);
            match ch {
                'G' => pieces.push(Piece::Goal((c, r))),
                'E' => pieces.push(Piece::Elevator((c, r))),
                'c' => pieces.push(Piece::Crate((c, r))),
                ' ' | '.' | 'S' => {}
                _ if Solid::of(ch).is_some() => {}
                _ => {
                    if !unknown.contains(&ch) {
                        unknown.push(ch);
                    }
                }
            }
            let Some(solid) = Solid::of(ch) else { continue };
            if covered[r][c] {
                continue;
            }
            let same = |c: usize, r: usize, covered: &Vec<Vec<bool>>| Solid::of(at(c, r)) == Some(solid) && !covered[r][c];
            let mut w = 1;
            while c + w < width && same(c + w, r, &covered) {
                w += 1;
            }
            let mut d = 1;
            while r + d < grid.len() && (c..c + w).all(|x| same(x, r + d, &covered)) {
                d += 1;
            }
            for row in covered.iter_mut().skip(r).take(d) {
                row[c..c + w].fill(true);
            }
            pieces.push(Piece::Block { solid, min: (c, r), size: (w, d) });
        }
    }
    (pieces, (width, grid.len()), unknown)
}

/// Builds each [`Maze`] once (again, if the scene editor plays it again):
/// the floor (one box under all of it), its blocks, crates, elevators and
/// goal, as children of its entity.
#[derive(Ports)]
pub struct BuildMaze {
    #[input]
    pub mazes: In<Query<(Maze,)>>,
    #[output]
    pub spawn: Out<Spawn>,
    #[output]
    pub parents: Out<Store<Parent>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
    #[output]
    pub draws: Out<Store<MeshDraw>>,
    #[output]
    pub colliders: Out<Store<Collider>>,
    #[output]
    pub bodies: Out<Store<KinematicBody>>,
    #[output]
    pub falls: Out<Store<Falls>>,
    #[output]
    pub shuttles: Out<Store<Shuttle>>,
    #[output]
    pub goals: Out<Store<Goal>>,
    cube: Resource<Mesh>,
    solid: Resource<Material>,
    glow: Resource<Material>,
    /// The mazes built.
    #[state]
    built: HashSet<Entity>,
}

impl BuildMaze {
    pub fn new(cube: Resource<Mesh>, solid: Resource<Material>, glow: Resource<Material>) -> Self {
        Self {
            mazes: In::default(),
            spawn: Out::default(),
            parents: Out::default(),
            transforms: Out::default(),
            draws: Out::default(),
            colliders: Out::default(),
            bodies: Out::default(),
            falls: Out::default(),
            shuttles: Out::default(),
            goals: Out::default(),
            cube,
            solid,
            glow,
            built: HashSet::new(),
        }
    }
}

/// What one entity of a maze is.
struct Made {
    at: Vec3,
    size: Vec3,
    color: Vec4,
    glow: bool,
    solid: bool,
}

impl Block for BuildMaze {
    fn process(&mut self, io: &Io) {
        let mazes = io.read(self.mazes);
        let mazes = mazes.view();
        // Gone (the scene stopped): built afresh next time.
        self.built.retain(|e| mazes.get(*e).is_some());
        let mut spawn = io.write(self.spawn);
        let mut parents = io.write(self.parents);
        let mut transforms = io.write(self.transforms);
        let mut draws = io.write(self.draws);
        let mut colliders = io.write(self.colliders);
        let mut bodies = io.write(self.bodies);
        let mut falls = io.write(self.falls);
        let mut shuttles = io.write(self.shuttles);
        let mut goals = io.write(self.goals);
        for (entity, (maze,)) in mazes.iter() {
            if !self.built.insert(entity) {
                continue;
            }
            let (pieces, (width, depth), unknown) = layout(&maze.rows);
            if !unknown.is_empty() {
                log::warn!("maze: {unknown:?} aren't in the legend: floor");
            }
            let mut make = |m: Made| {
                let e = spawn.spawn();
                parents.set(e, Parent::new(entity));
                transforms.set(e, Transform::from_translation(m.at).with_scale(m.size));
                let mut draw = MeshDraw::new(self.cube.clone(), if m.glow { self.glow.clone() } else { self.solid.clone() });
                draw.color = m.color;
                draws.set(e, draw);
                if m.solid {
                    colliders.set(e, Collider::cuboid(Vec3::ONE));
                }
                e
            };
            let middle = |c: usize, r: usize, w: usize, d: usize| {
                Vec3::new(c as f32 + (w as f32 - 1.0) * 0.5, 0.0, r as f32 + (d as f32 - 1.0) * 0.5)
            };
            let floor = middle(0, 0, width, depth) - Vec3::Y * 0.5;
            make(Made { at: floor, size: Vec3::new(width as f32, 1.0, depth as f32), color: maze.floor_color, glow: false, solid: true });
            let mut counts = [0; 3];
            for piece in pieces {
                match piece {
                    Piece::Block { solid, min: (c, r), size: (w, d) } => {
                        let h = solid.height(maze);
                        let color = match solid {
                            Solid::Wall | Solid::Plateau => maze.wall_color,
                            Solid::Curb | Solid::Ledge => maze.wall_color.lerp(Vec4::ONE, 0.35),
                        };
                        let at = middle(c, r, w, d) + Vec3::Y * h * 0.5;
                        make(Made { at, size: Vec3::new(w as f32, h, d as f32), color, glow: false, solid: true });
                        counts[0] += 1;
                    }
                    Piece::Goal((c, r)) => {
                        let at = Vec3::new(c as f32, maze.plateau_height + 0.03, r as f32);
                        let pad = make(Made { at, size: Vec3::new(0.8, 0.06, 0.8), color: Vec4::new(1.0, 0.75, 0.1, 1.0), glow: true, solid: false });
                        goals.set(pad, Goal {});
                    }
                    Piece::Elevator((c, r)) => {
                        let at = Vec3::new(c as f32, 0.1, r as f32);
                        let lift = make(Made { at, size: Vec3::new(0.96, 0.2, 0.96), color: maze.platform_color, glow: false, solid: true });
                        bodies.set(lift, KinematicBody { mass: f32::INFINITY, ..KinematicBody::default() });
                        let to = Vec3::Y * (maze.plateau_height - 0.2);
                        shuttles.set(lift, Shuttle { to, ..Shuttle::default() });
                        counts[1] += 1;
                    }
                    Piece::Crate((c, r)) => {
                        let at = Vec3::new(c as f32, 0.41, r as f32);
                        let box_ = make(Made { at, size: Vec3::splat(0.8), color: maze.crate_color, glow: false, solid: true });
                        bodies.set(box_, KinematicBody { mass: maze.crate_mass, ..KinematicBody::default() });
                        falls.set(box_, Falls::default());
                        counts[2] += 1;
                    }
                }
            }
            log::info!(
                "maze: {width}×{depth} cells: {} boxes, {} elevators, {} crates",
                counts[0], counts[1], counts[2]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &[&str]) -> Vec<String> {
        text.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn runs_of_a_kind_become_the_largest_boxes() {
        let (pieces, size, unknown) = layout(&rows(&["####", "#--#", "#--#", "####"]));
        assert_eq!(size, (4, 4));
        assert!(unknown.is_empty());
        let blocks: Vec<_> = pieces.iter().filter_map(|p| match p {
            Piece::Block { solid, min, size } => Some((*solid, *min, *size)),
            _ => None,
        }).collect();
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
        let (pieces, size, unknown) = layout(&rows(&["HG", "Ec?", "S"]));
        assert_eq!(size, (3, 3), "the longest row; short rows are floor");
        assert_eq!(unknown, vec!['?']);
        assert!(pieces.contains(&Piece::Block { solid: Solid::Plateau, min: (0, 0), size: (2, 1) }), "G is plateau too");
        assert!(pieces.contains(&Piece::Goal((1, 0))));
        assert!(pieces.contains(&Piece::Elevator((0, 1))));
        assert!(pieces.contains(&Piece::Crate((1, 1))));
    }
}
