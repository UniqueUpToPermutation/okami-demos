//! More than one walker (okami's docs/design/multiplayer.md): the camera on this program's
//! own, and each in its player's colour.

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Parent, PlayedBy, Query, Store, WorldTransform};
use okami_sim::{SIM_STEP, SimStep};
use okami_visual::{Transform, glam::Vec4, static_mesh::MeshDraw};

use crate::components::{Chase, PlayerColor, Walker};

/// What each player's walker wears, from the first.
pub const COLORS: [Vec4; 4] = [
    Vec4::new(0.15, 0.75, 0.85, 1.0),
    Vec4::new(0.95, 0.45, 0.15, 1.0),
    Vec4::new(0.4, 0.8, 0.25, 1.0),
    Vec4::new(0.8, 0.35, 0.8, 1.0),
];

/// Each [`Chase`] (the camera) eased towards its place over its player's [`Walker`], in its
/// own scene: the first the keys here reach, which among several players is its own only.
/// Somebody who only watches sees the first there is.
#[derive(Ports, Default)]
pub struct ChaseWalker {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub walkers: In<Query<(Walker, WorldTransform)>>,
    #[input]
    pub chasers: In<Query<(Chase, Transform)>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
}

#[okami_block::block]
impl Block for ChaseWalker {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let (walkers, chasers) = (io.read(self.walkers), io.read(self.chasers));
        let (walkers, chasers) = (walkers.view(), chasers.view());
        let Some(world) = walkers.world() else { return };
        let mut transforms = io.write(self.transforms);
        for (entity, (chase, transform)) in chasers.iter() {
            let here = || walkers.in_scene(chasers.scene_of(entity));
            let Some((_, (_, at))) = here().find(|&(e, _)| world.is_controlled_here(e)).or_else(|| here().next()) else { continue };
            let to = at.matrix().w_axis.truncate() + chase.offset;
            let by = 1.0 - (1.0 - chase.ease.clamp(0.0, 1.0)).powf(dt);
            let translation = transform.translation.lerp(to, by);
            if translation != transform.translation {
                transforms.set(entity, Transform { translation, ..*transform });
            }
        }
    }
}

/// Each [`PlayerColor`]'s mesh in the colour of the player it's part of.
#[derive(Ports, Default)]
pub struct WearColors {
    #[input]
    pub worn: In<Query<(PlayerColor, MeshDraw)>>,
    #[input]
    pub parents: In<Query<(Parent,)>>,
    #[input]
    pub players: In<Query<(PlayedBy,)>>,
    #[output]
    pub draws: Out<Store<MeshDraw>>,
}

#[okami_block::block]
impl Block for WearColors {
    fn process(&mut self, io: &Io) {
        let (worn, parents, players) = (io.read(self.worn), io.read(self.parents), io.read(self.players));
        let (parents, players) = (parents.view(), players.view());
        let mut draws = io.write(self.draws);
        for (entity, (_, draw)) in worn.view().iter() {
            let mut above = std::iter::successors(Some(entity), |&e| parents.get(e).map(|(parent,)| parent.get()));
            let Some(player) = above.find_map(|e| players.get(e).map(|(by,)| by.player)) else { continue };
            let color = COLORS[(player.max(1) as usize - 1) % COLORS.len()];
            if draw.color != color {
                draws.set(entity, MeshDraw { color, ..draw.clone() });
            }
        }
    }
}
