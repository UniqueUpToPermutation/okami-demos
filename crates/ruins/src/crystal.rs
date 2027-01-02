use std::f32::consts::TAU;

use okami_character::ThirdPerson;
use okami_sim::{Cx, behaviour};
use okami_visual::{Transform, glam::Vec3};

use crate::{Beacon, Signal};

/// How high above its character's feet a crystal is reached from, metres.
const CHEST: f32 = 1.0;
/// The ring of crystals round the beacon: its radius, and how fast it turns (radians a second).
const RING: f32 = 1.7;
const TURNS: f32 = 0.7;
/// A crystal flies this fast at most, metres a second.
const FLIES: f32 = 13.0;

/// Waits where it's placed until a player touches it, then flies to the scene's [`Beacon`] and
/// circles it, until it's sent home.
#[behaviour]
#[derive(Debug)]
pub struct Crystal {
    /// Its place in the ring round the beacon: 0, 1, 2, ...
    pub place: f32,
    /// How near a player has to come, metres.
    pub reach: f32,
    /// A player has it: it's on its way to the beacon, or there.
    #[state]
    pub taken: bool,
    /// On its way home: nobody can take it.
    #[state]
    returning: bool,
    /// Where it was placed.
    #[state]
    home: Vec3,
}

impl Default for Crystal {
    fn default() -> Self {
        Self { place: 0.0, reach: 1.2, taken: false, returning: false, home: Vec3::ZERO }
    }
}

#[behaviour]
impl Crystal {
    #[on(start)]
    fn begin(&mut self, cx: &mut Cx) {
        self.home = cx.transform(cx.me()).map_or(Vec3::ZERO, |(at, ..)| at);
    }

    #[on(Signal::CrystalHome)]
    fn go_home(&mut self, _cx: &mut Cx) {
        self.returning = self.taken;
        self.taken = false;
    }

    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let Some((at, rotation, scale)) = cx.transform(cx.me()) else { return };
        if !self.taken && !self.returning {
            let mut players = cx.in_scene::<ThirdPerson>().filter_map(|(e, _)| cx.world(e));
            self.taken = players.any(|player| (player.w_axis.truncate() + Vec3::Y * CHEST).distance(at) < self.reach);
        }
        let goal = match self.taken {
            true => self.in_the_ring(cx).unwrap_or(at),
            false => self.home,
        };
        let way = goal - at;
        if way.length() < 1e-3 {
            self.returning = false;
            return;
        }
        // Over what's in between: the further it has to go, the higher it flies.
        let over = Vec3::Y * (way.with_y(0.0).length() * 0.35).min(4.0);
        let go = way + over;
        let step = (go.length() * (1.0 - (-4.0 * cx.dt()).exp())).min(FLIES * cx.dt());
        let at = at + go.normalize_or_zero() * step;
        cx.set(cx.me(), Transform { translation: at, rotation, scale });
    }

    /// Where it belongs now, circling the beacon.
    fn in_the_ring(&self, cx: &Cx) -> Option<Vec3> {
        let (beacon, _) = cx.in_scene::<Beacon>().next()?;
        let all = cx.in_scene::<Crystal>().count().max(1) as f32;
        // (Whole turns left out: `time` may be large.)
        let turned = (cx.time() * f64::from(TURNS)).rem_euclid(f64::from(TAU)) as f32;
        let (sin, cos) = (TAU * self.place / all + turned).sin_cos();
        Some(cx.world(beacon)?.w_axis.truncate() + Vec3::new(cos, 0.0, sin) * RING)
    }
}
