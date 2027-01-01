//! More than one walker (okami's docs/design/multiplayer.md): the camera on this program's
//! own, and each in its player's colour.

use okami_ecs::PlayedBy;
use okami_sim::{Cx, behaviour};
use okami_visual::{
    Transform,
    glam::{Vec3, Vec4},
    static_mesh::MeshDraw,
};

use crate::components::Walker;

/// What each player's walker wears, from the first.
pub const COLORS: [Vec4; 4] = [
    Vec4::new(0.15, 0.75, 0.85, 1.0),
    Vec4::new(0.95, 0.45, 0.15, 1.0),
    Vec4::new(0.4, 0.8, 0.25, 1.0),
    Vec4::new(0.8, 0.35, 0.8, 1.0),
];

/// Keeps its entity (the camera) `offset` from its player's [`Walker`]: `ease` is how much
/// of the gap it closes in a second. Its rotation stays. Its player's is the first in its scene
/// the keys here reach, which among several players is its own only; somebody who only watches
/// sees the first there is.
#[behaviour]
#[derive(Copy, Debug)]
pub struct Chase {
    pub offset: Vec3,
    pub ease: f32,
}

impl Default for Chase {
    fn default() -> Self {
        Self { offset: Vec3::new(0.0, 9.0, 5.5), ease: 0.99999 }
    }
}

#[behaviour]
impl Chase {
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let me = cx.me();
        let walkers = || cx.in_scene::<Walker>().map(|(e, _)| e);
        let own = walkers().find(|&e| cx.is_controlled_here(e)).or_else(|| walkers().next());
        let Some(at) = own.and_then(|e| cx.world(e)) else { return };
        let Some(&now) = cx.get::<Transform>(me) else { return };
        let by = 1.0 - (1.0 - self.ease.clamp(0.0, 1.0)).powf(cx.dt());
        let translation = now.translation.lerp(at.w_axis.truncate() + self.offset, by);
        if translation != now.translation {
            cx.set(me, Transform { translation, ..now });
        }
    }
}

/// Its mesh wears the colour of the player whose walker it's part of ([`PlayedBy`]).
#[behaviour]
#[derive(Copy, Debug, Default)]
pub struct PlayerColor {}

#[behaviour]
impl PlayerColor {
    #[on(tick)]
    fn wear(&mut self, cx: &mut Cx) {
        let me = cx.me();
        let mut above = std::iter::successors(Some(me), |&e| cx.parent(e));
        let Some(player) = above.find_map(|e| cx.get::<PlayedBy>(e)) else { return };
        let Some(draw) = cx.get::<MeshDraw>(me) else { return };
        let color = COLORS[(player.player.max(1) as usize - 1) % COLORS.len()];
        if draw.color != color {
            cx.set(me, MeshDraw { color, ..draw.clone() });
        }
    }
}
