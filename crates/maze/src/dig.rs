//! Digging and building: the maze changed while it's played, by
//! signals to its grid (okami's `SignalMail::paint`). F knocks out the wall,
//! curb or ledge the character faces; G puts a wall in the empty cell it
//! faces (not onto anything standing there). The grid's chunk generator
//! builds the maze's boxes again (colliders too), so the character can
//! walk through the gap, or not through the new wall, two steps later.
//!
//! Played with others, the host does it: a client's F reaches its own walker
//! there, which tells the grid, and the grid comes back with the host's state.
//!
//! The cell one's own character faces is drawn: orange where F would dig, green where G would
//! build.

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Parent, Query, WorldTransform};
use okami_sim::voxel::{BrushSets, VoxelGrid};
use okami_sim::{KinematicBody, Messages, PLAYER_INPUT, PlayerSignals, SignalMail};
use okami_visual::{
    DebugDraw,
    glam::{IVec3, Mat4, Vec3, Vec4},
};

use crate::components::{Facing, Maze, Walker};
use crate::controller::Signal;

/// What F knocks out.
pub const DIGGABLE: [&str; 3] = ["wall", "curb", "ledge"];
/// What G builds.
pub const BUILT: &str = "wall";
/// How far a body's middle may come to a cell before a wall can't be put
/// there (its capsule's radius, and a little).
const ROOM: f32 = 0.35;

const DIG: Vec4 = Vec4::new(1.0, 0.55, 0.1, 1.0);
const BUILD: Vec4 = Vec4::new(0.3, 1.0, 0.45, 1.0);

/// The cell beside `cell` that `forward` points at most (on the ground:
/// ±x or ±z).
pub fn faced(cell: IVec3, forward: Vec3) -> IVec3 {
    let step = if forward.x.abs() > forward.z.abs() {
        IVec3::new(forward.x.signum() as i32, 0, 0)
    } else {
        IVec3::new(0, 0, forward.z.signum() as i32)
    };
    cell + step
}

/// Digs and builds the cell each [`Walker`] faces in a [`Maze`]'s grid.
#[derive(Ports, Default)]
pub struct Dig {
    /// What the players said ([`Signal::Dig`], [`Signal::Build`]).
    #[input(requests = PLAYER_INPUT)]
    pub input: In<PlayerSignals>,
    #[input]
    pub grids: In<Query<(VoxelGrid, BrushSets, Maze, WorldTransform)>>,
    #[input]
    pub walkers: In<Query<(Walker, WorldTransform)>>,
    /// Which way a walker faces: its [`Facing`] child's turn.
    #[input]
    pub faces: In<Query<(Facing, Parent, WorldTransform)>>,
    /// What a new wall mustn't go onto.
    #[input]
    pub bodies: In<Query<(KinematicBody, WorldTransform)>>,
    #[output]
    pub signals: Out<Messages<SignalMail>>,
    #[output]
    pub draw: Out<DebugDraw>,
}

#[okami_block::block]
impl Block for Dig {
    fn process(&mut self, io: &Io) {
        let input = io.read(self.input);
        let (grids, walkers, faces, bodies) =
            (io.read(self.grids), io.read(self.walkers), io.read(self.faces), io.read(self.bodies));
        let (faces, grids, bodies) = (faces.view(), grids.view(), bodies.view());
        let walkers = walkers.view();
        let Some(world) = walkers.world() else { return };
        let mut draw = io.write(self.draw);
        for (walker, (_, at)) in walkers.iter() {
            let told = |to| input.heard_by::<Signal>(walker).any(|(signal, _)| signal == to);
            let own = world.is_controlled_here(walker);
            let (dig, build) = (told(Signal::Dig), told(Signal::Build));
            // Its own scene's grids and bodies.
            let scene = walkers.scene_of(walker);
            let feet = at.matrix().w_axis.truncate();
            let turn = faces.iter().find(|(_, (_, parent, _))| parent.get() == walker).map(|(_, (_, _, w))| w.matrix());
            let forward = turn.map_or(Vec3::NEG_Z, |m| m.transform_vector3(Vec3::NEG_Z));
            for (grid_entity, (grid, brushes, _, placed)) in grids.in_scene(scene) {
                let to_grid = placed.matrix().inverse();
                // The cell the feet are in (a little up: standing on the floor is layer 0).
                let local = to_grid.transform_point3(feet + Vec3::Y * 0.3) / grid.cell;
                let target = faced(local.floor().as_ivec3(), to_grid.transform_vector3(forward));
                let kind = brushes.palette.kind(grid.get(target)).map(|k| k.to_string());
                let diggable = kind.as_deref().is_some_and(|k| DIGGABLE.contains(&k));
                let box_world = |cell: IVec3| placed.matrix() * Mat4::from_translation(grid.centre(cell)) * Mat4::from_scale(grid.cell);
                let free = kind.is_none() && {
                    let (low, high) = (grid.corner(target), grid.corner(target) + grid.cell);
                    bodies.in_scene(scene).all(|(_, (_, body))| {
                        let p = to_grid.transform_point3(body.matrix().w_axis.truncate());
                        let near = p.clamp(low, high);
                        let off = Vec3::new(p.x - near.x, 0.0, p.z - near.z);
                        off.length() > ROOM || p.y > high.y || p.y + 1.6 < low.y
                    })
                };
                if !own {
                    // Somebody else's.
                } else if diggable {
                    draw.scene(scene).box_lines_width(box_world(target), 2.5, DIG);
                } else if free {
                    draw.scene(scene).box_lines_width(box_world(target), 2.5, BUILD);
                }
                if dig && diggable {
                    io.write(self.signals).send(SignalMail::paint(grid_entity, target, 0, walker));
                } else if build && free {
                    // The palette has a wall (the maze's own); else nothing to build.
                    if let Some(id) = brushes.palette.id_of(BUILT) {
                        io.write(self.signals).send(SignalMail::paint(grid_entity, target, id, walker));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cell_faced_is_beside_along_the_axis_pointed_at_most() {
        assert_eq!(faced(IVec3::new(1, 0, 11), Vec3::NEG_Z), IVec3::new(1, 0, 10));
        assert_eq!(faced(IVec3::ZERO, Vec3::new(0.9, 0.0, 0.3)), IVec3::X);
        assert_eq!(faced(IVec3::ZERO, Vec3::new(-0.2, 0.0, 0.7)), IVec3::Z);
    }
}
