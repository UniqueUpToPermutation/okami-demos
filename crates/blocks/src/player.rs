//! The player's colours: paints the faces it lands on (all those around its
//! cell) or takes their colour, and its body wears it.
//!
//! Its moving is its scene's behaviour, `move` (`player.prefab.toml`): the
//! timeline that makes says where it has landed with a [`Standing`] each
//! time a roll ends, and this block answers it.

use std::collections::HashSet;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Changed, Disabled, Entity, Parent, PlayedBy, Query, Store, WorldTransform};
use okami_sim::{COLLISION_WORLD, Collision};
use okami_visual::{Transform, glam::IVec3, static_mesh::MeshDraw};

use crate::{
    behaviours::solid,
    components::{Paint, Player, PlayerBody, PlayerState, RollCell, Standing, Tile, TileFace, Way},
    grid::{self, BlockFace},
    level::cell_of,
    ways,
};

/// A player: its settings, where it is, its state (none until made),
/// where its timeline says it has landed and its way (none until it has rolled), and its number.
pub type PlayerQuery =
    Query<(Player, WorldTransform, Option<PlayerState>, Option<Standing>, Option<Way>, Option<PlayedBy>, Option<Transform>)>;

/// See the [module docs](self). A player's state is a [`PlayerState`] on its
/// entity, made the first step it's seen, from where the entity is; if another cube has that cell when it joins
/// the game, from the nearest free one.
#[derive(Ports, Default)]
pub struct PlayerPaint {
    #[input(requests = COLLISION_WORLD)]
    pub collision: In<Collision>,
    #[input]
    pub players: In<PlayerQuery>,
    #[input]
    pub bodies: In<Query<(PlayerBody, MeshDraw, Parent)>>,
    #[input]
    pub tiles: In<Query<(Tile, TileFace, WorldTransform, MeshDraw)>>,
    /// Who joins the game: they were disabled.
    #[input]
    pub joined: In<Changed<Disabled>>,
    #[input]
    pub nodes: In<Query<(RollCell,)>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
    #[output]
    pub standings: Out<Store<Standing>>,
    #[output]
    pub ways: Out<Store<Way>>,
    #[output]
    pub set_states: Out<Store<PlayerState>>,
    #[output]
    pub set_tiles: Out<Store<Tile>>,
    #[output]
    pub set_draws: Out<Store<MeshDraw>>,
}

#[okami_block::block]
impl Block for PlayerPaint {
    fn process(&mut self, io: &Io) {
        let collision = io.read(self.collision);
        let (players, bodies, tiles) = (io.read(self.players), io.read(self.bodies), io.read(self.tiles));

        let (nodes, joined) = (io.read(self.nodes), io.read(self.joined));
        let new = |player: Entity| joined.removed().contains(&player);
        // Where those who join in this step are, and in which scene.
        let mut given: Vec<(Entity, IVec3)> = Vec::new();

        let players = players.view();
        let mut in_order: Vec<_> = players.iter().collect();
        in_order.sort_by_key(|(e, (.., by, _))| (by.map(|by| by.player), *e));
        for (entity, (player, world, before, standing, _, _, at)) in in_order {
            // Its own scene's level and tiles.
            let scene = players.scene_of(entity);
            let mut state =
                before.copied().unwrap_or_else(|| PlayerState { cell: cell_of(world), color: player.color });
            // Landed: every face since the one it stood on.
            for &onto in standing.map_or(&[][..], |s| landed_since(&s.landed, state.cell)) {
                state.cell = onto.cell();
                state.color = self.land(io, &tiles, scene, onto, solid(collision.in_scene(scene)), state.color);
            }
            // Joining where another is by now: beside them instead.
            if new(entity) {
                let others = players.in_scene(scene).filter(|(e, _)| !new(*e));
                let theirs = others.filter_map(|(_, (_, _, state, _, way, ..))| Some(ways::cells(state?, way)));
                let taken: HashSet<IVec3> =
                    theirs.flatten().chain(given.iter().filter(|(s, _)| *s == scene).map(|(_, cell)| *cell)).collect();
                let nodes = nodes.view();
                let free = ways::nearest_free(state.cell, nodes.in_scene(scene).map(|(_, (node,))| node.cell), &taken);
                if let (true, Some(cell), Some(at)) = (taken.contains(&state.cell), free, at) {
                    state.cell = cell;
                    let above = world.matrix() * at.to_matrix().inverse();
                    let translation = above.inverse().transform_point3(cell.as_vec3());
                    io.write(self.transforms).set(entity, Transform { translation, ..*at });
                    // (From when it was here before: not a way from there.)
                    io.write(self.standings).remove(entity);
                    io.write(self.ways).remove(entity);
                }
                given.push((scene, state.cell));
            }
            if before != Some(&state) {
                io.write(self.set_states).set(entity, state);
            }

            // Its body wears its colour.
            for (body, (_, draw, body_parent)) in bodies.view().iter() {
                if body_parent.get() == entity && draw.color != state.color.color() {
                    let mut draw = draw.clone();
                    draw.color = state.color.color();
                    io.write(self.set_draws).set(body, draw);
                }
            }
        }
    }
}

/// Which of `landed` come after standing in `cell`: all of them if it isn't
/// one of their cells (a new way, from there). A way is the shortest, so it
/// never comes by a cell twice.
fn landed_since(landed: &[BlockFace], cell: IVec3) -> &[BlockFace] {
    let next = landed.iter().rposition(|face| face.cell() == cell).map_or(0, |i| i + 1);
    &landed[next..]
}

impl PlayerPaint {
    /// Landing with `color` after rolling onto `onto`, on every face around
    /// the cell there (in `scene`, its root): the white ones are painted that colour; a painted one
    /// gives the player its colour ([`Paint::after_landing`]). Returns the
    /// player's colour now.
    fn land(
        &self,
        io: &Io,
        tiles: &Query<(Tile, TileFace, WorldTransform, MeshDraw)>,
        scene: Entity,
        onto: BlockFace,
        solid: impl Fn(IVec3) -> bool,
        color: Paint,
    ) -> Paint {
        let tiles = tiles.view();
        let mut faces: Vec<_> = grid::contacts(onto.cell(), solid).collect();
        faces.sort_by_key(|&face| face != onto); // the one it rolled onto first
        // A face with no tile (not made yet): nothing to paint.
        let landed: Vec<_> =
            faces.iter().filter_map(|&at| tiles.in_scene(scene).find(|(_, (_, face, world, _))| face.at(world) == at)).collect();
        for &(entity, (tile, _, _, draw)) in landed.iter().filter(|(_, (t, ..))| t.paint == Paint::White) {
            paint_tile(io, self.set_tiles, self.set_draws, entity, *tile, draw, color);
        }
        color.after_landing(landed.iter().map(|(_, (t, ..))| t.paint))
    }
}

fn paint_tile(
    io: &Io,
    set_tiles: Out<Store<Tile>>,
    set_draws: Out<Store<MeshDraw>>,
    entity: Entity,
    tile: Tile,
    draw: &MeshDraw,
    paint: Paint,
) {
    io.write(set_tiles).set(entity, Tile { paint, ..tile });
    let mut draw = draw.clone();
    draw.color = paint.color();
    io.write(set_draws).set(entity, draw);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Face;

    #[test]
    fn every_landing_counts_once() {
        let on = |x: i32| BlockFace { block: IVec3::new(x, 0, 0), face: Face::PosY };
        let cell = |x: i32| on(x).cell();
        let way = [on(1), on(2), on(3)];
        assert_eq!(landed_since(&way[..1], cell(0)), [on(1)]);
        assert_eq!(landed_since(&way[..1], cell(1)), [], "already stood there");
        assert_eq!(landed_since(&way, cell(1)), [on(2), on(3)], "two in one step");
        // Set out again, back the way it came.
        assert_eq!(landed_since(&[on(2)], cell(3)), [on(2)]);
    }
}
