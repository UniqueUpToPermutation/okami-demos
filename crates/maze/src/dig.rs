//! Digging and building: the maze changed while it's played, by
//! signals to its grid (okami's `Cx::paint`). F knocks out the wall,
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

use okami_ecs::Entity;
use okami_sim::brush::{BrushSets, VoxelGrid};
use okami_sim::{Cx, KinematicBody, behaviour};
use okami_visual::glam::{IVec3, Mat4, Vec3, Vec4};

use crate::components::{Facing, Maze};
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

/// Beside a [`Walker`](crate::components::Walker): digs and builds the cell it faces in a [`Maze`]'s
/// grid, when its player says to.
#[behaviour]
#[derive(Copy, Debug, Default)]
pub struct Digger {}

#[behaviour]
impl Digger {
    #[on(Signal::Dig)]
    fn dig(&mut self, cx: &mut Cx) {
        for aim in aims(cx).into_iter().filter(|aim| aim.diggable) {
            cx.paint(aim.grid, aim.cell, 0);
        }
    }

    #[on(Signal::Build)]
    fn build(&mut self, cx: &mut Cx) {
        for aim in aims(cx).into_iter().filter(|aim| aim.free) {
            // The palette has a wall (the maze's own); else nothing to build.
            if let Some(id) = cx.get::<BrushSets>(aim.grid).and_then(|brushes| brushes.palette.id_of(BUILT)) {
                cx.paint(aim.grid, aim.cell, id);
            }
        }
    }

    /// Shows the cell it faces, to its own player only.
    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        if !cx.is_controlled_here(cx.me()) {
            return;
        }
        for aim in aims(cx) {
            if aim.diggable {
                cx.draw().box_lines_width(aim.placed, 2.5, DIG);
            } else if aim.free {
                cx.draw().box_lines_width(aim.placed, 2.5, BUILD);
            }
        }
    }
}

/// The cell faced in a maze's grid.
struct Aim {
    grid: Entity,
    cell: IVec3,
    /// A unit cube's matrix, to where the cell is.
    placed: Mat4,
    /// There's something F knocks out.
    diggable: bool,
    /// There's nothing, and nobody in the way of a wall.
    free: bool,
}

/// What the walker this is about faces, in each maze of its scene.
fn aims(cx: &Cx) -> Vec<Aim> {
    let me = cx.me();
    let Some(feet) = cx.world(me).map(|w| w.w_axis.truncate()) else { return Vec::new() };
    let face = cx.children(me).find(|&child| cx.get::<Facing>(child).is_some());
    let forward = face.and_then(|face| cx.world(face)).map_or(Vec3::NEG_Z, |w| w.transform_vector3(Vec3::NEG_Z));
    let aim = |(entity, _): (Entity, &Maze)| {
        let (grid, brushes) = (cx.get::<VoxelGrid>(entity)?, cx.get::<BrushSets>(entity)?);
        let to_world = cx.world(entity)?;
        let to_grid = to_world.inverse();
        // The cell the feet are in (a little up: standing on the floor is layer 0).
        let local = to_grid.transform_point3(feet + Vec3::Y * 0.3) / grid.cell;
        let cell = faced(local.floor().as_ivec3(), to_grid.transform_vector3(forward));
        let kind = brushes.palette.kind(grid.get(cell));
        let (low, high) = (grid.corner(cell), grid.corner(cell) + grid.cell);
        let clear = |body: Mat4| {
            let p = to_grid.transform_point3(body.w_axis.truncate());
            let near = p.clamp(low, high);
            let off = Vec3::new(p.x - near.x, 0.0, p.z - near.z);
            off.length() > ROOM || p.y > high.y || p.y + 1.6 < low.y
        };
        Some(Aim {
            grid: entity,
            cell,
            placed: to_world * Mat4::from_translation(grid.centre(cell)) * Mat4::from_scale(grid.cell),
            diggable: kind.is_some_and(|kind| DIGGABLE.contains(&&**kind)),
            free: kind.is_none() && cx.in_scene::<KinematicBody>().filter_map(|(e, _)| cx.world(e)).all(clear),
        })
    };
    cx.in_scene::<Maze>().filter_map(aim).collect()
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
