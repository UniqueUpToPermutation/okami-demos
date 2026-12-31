//! The character controller, on `controller.prefab.toml`: shows the way the player would take to
//! the place under the mouse: the place filled in the player's colour, however far, and the way
//! there over the faces it rolls across. (A click sends it there: the graph `steer`, beside it.)
//!
//! The way is the one a click takes: the player's behaviour asks the same [`way`].
//!
//! Only for the player that's played here, and only while it stands: on its
//! way there's nothing to click for.

use okami_sim::{Cx, Keep, behaviour};
use okami_visual::{
    SceneDraw,
    glam::{Vec3, Vec4},
};

use crate::{
    behaviours::{hit_face, solid, way},
    components::PlayerState,
    grid::{self, BlockFace, Move, MoveKind},
    level::TILE_HEIGHT,
};

/// How far the way is drawn off the blocks: above the tiles and their fill.
const WAY_HEIGHT: f32 = TILE_HEIGHT + 0.025;

/// Shows where the player can go: every step, as the mouse, the camera and the player all move.
#[behaviour]
#[derive(Debug)]
pub struct CharacterController {
    /// How wide its lines are, in pixels: the outline of the place under the
    /// mouse and the way there are drawn in proportion.
    pub line_width: f32,
    /// The rolls it shows, in order; none: there's nothing to show.
    #[state]
    pub way: Vec<Move>,
}

impl Default for CharacterController {
    fn default() -> Self {
        Self { line_width: 3.0, way: Vec::new() }
    }
}

impl Keep for Move {}

#[behaviour]
impl CharacterController {
    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        self.way.clear();
        let Some(player) = cx.own_player() else { return };
        let (Some(state), Some(world)) = (cx.get::<PlayerState>(player), cx.world(player)) else { return };
        if !world.w_axis.truncate().abs_diff_eq(state.cell.as_vec3(), 1e-3) {
            return;
        }
        let Some(hit) = cx.mouse_ray().and_then(|(origin, direction)| cx.raycast(origin, direction)) else { return };
        let Some(face) = hit_face(hit.point, hit.normal) else { return };
        self.way = way(cx, player, face.to_point()).unwrap_or_default();
        let Some(last) = self.way.last() else { return };
        // Every face it would stand on there, not only the one rolled
        // onto: landing paints them all.
        let color = state.color.color();
        for face in grid::contacts(last.to, solid(cx.scene_collision())) {
            outline(cx.draw(), face, self.line_width * 1.6, color);
            fill(cx.draw(), face, color.truncate().lerp(Vec3::ONE, 0.35).extend(1.0));
        }
        draw_way(cx.draw(), &self.way, self.line_width * 2.0, color);
    }
}

/// The line the cube follows over the faces, just above them: from the
/// middle of the face it sets out on to the middle of the last one it rolls
/// onto, bending over each edge and through the foot of each wall.
fn way_line(rolls: &[Move]) -> Vec<Vec3> {
    let middle = |face: BlockFace| face.center() + face.face.normal().as_vec3() * WAY_HEIGHT;
    let mut line = Vec::new();
    let mut on: Option<BlockFace> = None;
    for roll in rolls {
        let from = BlockFace::under(roll.from, roll.up);
        if on != Some(from) {
            // It stands on both, and sets off along the other one: through
            // where the two meet (two facing each other don't).
            if let Some(on) = on
                && on.face.normal() != -from.face.normal()
            {
                let out = (on.face.normal() + from.face.normal()).as_vec3();
                line.push(roll.from.as_vec3() - out * (0.5 - WAY_HEIGHT));
            }
            line.push(middle(from));
        }
        if roll.kind == MoveKind::Over {
            let out = (roll.up.normal() + roll.dir.normal()).as_vec3();
            line.push(roll.roll().pivot + out * WAY_HEIGHT);
        }
        line.push(middle(roll.onto()));
        on = Some(roll.onto());
    }
    line
}

/// The way the cube takes: its line, a dot where it lands after each roll.
/// Edged dark, to be seen on faces of its own colour; faint where a block
/// hides it.
fn draw_way(draw: &mut SceneDraw, rolls: &[Move], width: f32, color: Vec4) {
    let line = way_line(rolls);
    let landings: Vec<Vec3> =
        rolls.iter().map(|m| m.onto()).map(|f| f.center() + f.face.normal().as_vec3() * WAY_HEIGHT).collect();
    let edge = Vec4::new(0.02, 0.02, 0.03, 1.0);
    for (extra, color) in [(4.0, edge), (0.0, color)] {
        for ends in line.windows(2) {
            draw.line_width(ends[0], ends[1], width + extra, color);
        }
        // Round joints: the lines' ends are cut square.
        for &at in &line {
            draw.point(at, width + extra, color);
        }
        for &at in &landings {
            draw.point(at, width * 2.2 + extra, color);
        }
    }
    let faint = color.truncate().extend(0.55);
    for ends in line.windows(2) {
        draw.on_top.line_width(ends[0], ends[1], width * 0.6, faint);
    }
}

/// A face's corners, `half` from its middle along its edges, just above
/// its tile.
fn corners(at: BlockFace, half: f32) -> [Vec3; 4] {
    let center = at.center() + at.face.normal().as_vec3() * (TILE_HEIGHT + 0.012);
    let (u, v) = at.tangents();
    [center + (u + v) * half, center + (u - v) * half, center - (u + v) * half, center - (u - v) * half]
}

fn outline(draw: &mut SceneDraw, at: BlockFace, width: f32, color: Vec4) {
    let c = corners(at, 0.42);
    for i in 0..4 {
        draw.line_width(c[i], c[(i + 1) % 4], width, color);
    }
}

fn fill(draw: &mut SceneDraw, at: BlockFace, color: Vec4) {
    let [a, b, c, d] = corners(at, 0.36);
    draw.triangle(a, b, c, color).triangle(a, c, d, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{behaviours::rolls, grid::Face};
    use okami_visual::glam::IVec3;

    /// A 3×1×3 floor at y = 0, and a wall block at (1, 1, 0).
    fn solid(c: IVec3) -> bool {
        (c.y == 0 && c.x.abs() <= 1 && c.z.abs() <= 1) || c == IVec3::new(1, 1, 0)
    }

    #[test]
    fn the_way_bends_over_edges_and_up_walls() {
        let h = WAY_HEIGHT;
        let line = |path: &[[i32; 3]], onto| {
            let cells: Vec<IVec3> = path.iter().map(|&c| c.into()).collect();
            way_line(&rolls(cells[0], &cells, onto, solid).unwrap())
        };
        let same = |line: Vec<Vec3>, want: &[[f32; 3]]| {
            assert!(line.len() == want.len() && line.iter().zip(want).all(|(a, &b)| a.abs_diff_eq(b.into(), 1e-5)), "{line:?}\n{want:?}");
        };
        // Along the floor, then over its edge onto its side.
        same(
            line(&[[0, 1, 1], [-1, 1, 1], [-2, 0, 1]], None),
            &[[0.0, 0.5 + h, 1.0], [-1.0, 0.5 + h, 1.0], [-1.5 - h, 0.5 + h, 1.0], [-1.5 - h, 0.0, 1.0]],
        );
        // To the wall's foot, up the wall and over its top.
        let top = BlockFace { block: IVec3::new(1, 1, 0), face: Face::PosY };
        same(
            line(&[[-1, 1, 0], [0, 1, 0], [1, 2, 0]], Some(top)),
            &[
                [-1.0, 0.5 + h, 0.0],
                [0.0, 0.5 + h, 0.0],
                [0.5 - h, 0.5 + h, 0.0], // the foot
                [0.5 - h, 1.0, 0.0],
                [0.5 - h, 1.5 + h, 0.0], // the top's edge
                [1.0, 1.5 + h, 0.0],
            ],
        );
    }
}
