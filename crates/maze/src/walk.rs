//! Walking: what its player says becomes a [`Walker`]'s desired velocity (and
//! gravity, and jumps), and a [`Falls`] body falls. The kinematic body
//! solver does the rest: walls, steps, slopes, pushing crates, riding the
//! elevator.
//!
//! Behaviours in Rust (okami's docs/design/rust-behaviours.md), each its own entity's: every
//! step they read the last one's `KinematicMotion` (what the velocity became, whether it's on the
//! ground) and tell the solver this step's change to the velocity
//! (`Cx::add_velocity`: what's wanted less `KinematicBody::velocity`).

use okami_ecs::Entity;
use okami_sim::{Cx, KinematicBody, KinematicMotion, behaviour};
use okami_visual::{
    Transform,
    glam::{Quat, Vec2, Vec3},
};

use crate::components::Facing;
use crate::controller::Signal;

/// How fast the body turns to face where it walks (radians per second, at most).
const TURN_SPEED: f32 = 12.0;

/// A walker's next desired velocity, from its last motion: across towards
/// `wish · speed` by its acceleration, up by a jump if it's on the ground
/// and asked to, else down by gravity.
pub fn walk(walker: &Walker, last: &KinematicMotion, wish: Vec2, jump: bool, dt: f32) -> Vec3 {
    let now = Vec2::new(last.velocity.x, last.velocity.z);
    let accel = if last.grounded { walker.acceleration } else { walker.acceleration / 3.0 };
    let across = move_towards(now, wish * walker.speed, accel * dt);
    let up = if last.grounded {
        if jump { walker.jump_speed } else { 0.0 }
    } else {
        last.velocity.y - walker.gravity * dt
    };
    Vec3::new(across.x, up, across.y)
}

/// `from` moved towards `to` by at most `by`.
fn move_towards(from: Vec2, to: Vec2, by: f32) -> Vec2 {
    let gap = to - from;
    if gap.length() <= by { to } else { from + gap.normalize() * by }
}

/// A character its player walks, by the signals of the maze's controller, on an
/// entity with a `KinematicBody` and a `Collider`; its [`Facing`] child turns to where it
/// goes. Gravity is the game's (okami leaves it to games): this one's `gravity`.
///
/// ```toml
/// [entity.Walker]
/// speed = 4.0          # units per second
/// acceleration = 40.0  # how fast it gets there (on the ground; a third of it in the air)
/// jump_speed = 6.0     # straight up, when it jumps (6² / (2 · 22): 0.82 high)
/// gravity = 22.0       # down, units per second per second
/// ```
#[behaviour]
#[derive(Copy, Debug)]
pub struct Walker {
    pub speed: f32,
    pub acceleration: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    /// Which way its player wants to go (x, z), until they say otherwise.
    #[state]
    pub wish: Vec2,
    /// Its player said to jump since the last step.
    #[state]
    pub jump: bool,
    /// Which way it faces (radians about +y; 0 is −z), once it has walked.
    #[state]
    pub yaw: Option<f32>,
}

impl Default for Walker {
    fn default() -> Self {
        Self { speed: 4.0, acceleration: 40.0, jump_speed: 6.0, gravity: 22.0, wish: Vec2::ZERO, jump: false, yaw: None }
    }
}

#[behaviour]
impl Walker {
    #[on(Signal::Walk)]
    fn wish(&mut self, _cx: &mut Cx, to: Vec3) {
        self.wish = Vec2::new(to.x, to.z).clamp_length_max(1.0);
    }

    #[on(Signal::Jump)]
    fn jump(&mut self, _cx: &mut Cx) {
        self.jump = true;
    }

    /// (After its player's signals of the same step: it goes at once.)
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let (me, dt) = (cx.me(), cx.dt());
        let jump = std::mem::take(&mut self.jump);
        let Some(body) = cx.get::<KinematicBody>(me) else { return };
        let last = cx.get::<KinematicMotion>(me).cloned().unwrap_or_default();
        let velocity = walk(self, &last, self.wish, jump, dt);
        cx.add_velocity(me, velocity - body.velocity);

        let across = Vec2::new(velocity.x, velocity.z);
        if across.length() > 0.3 {
            let want = (-across.x).atan2(-across.y);
            let yaw = self.yaw.unwrap_or(want);
            let turn = wrap(want - yaw);
            self.yaw = Some(wrap(yaw + turn.clamp(-TURN_SPEED * dt, TURN_SPEED * dt)));
        }
        let Some(rotation) = self.yaw.map(Quat::from_rotation_y) else { return };
        let Some((face, now)) = facing(cx, me) else { return };
        // (To the last digit: a client's must come to be the host's.)
        if now.rotation != rotation {
            cx.set(face, Transform { rotation, ..now });
        }
    }
}

/// `walker`'s [`Facing`] child, and its place.
fn facing(cx: &Cx, walker: Entity) -> Option<(Entity, Transform)> {
    let face = cx.children(walker).find(|&child| cx.get::<Facing>(child).is_some())?;
    Some((face, *cx.get::<Transform>(face)?))
}

/// Gravity for a `KinematicBody` nothing walks (a crate).
#[behaviour]
#[derive(Copy, Debug)]
pub struct Falls {
    pub gravity: f32,
}

impl Default for Falls {
    fn default() -> Self {
        Self { gravity: 22.0 }
    }
}

#[behaviour]
impl Falls {
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let me = cx.me();
        let Some(body) = cx.get::<KinematicBody>(me) else { return };
        let last = cx.get::<KinematicMotion>(me).cloned().unwrap_or_default();
        let fall = if last.grounded { 0.0 } else { last.velocity.y - self.gravity * cx.dt() };
        cx.add_velocity(me, Vec3::Y * fall - body.velocity);
    }
}

/// An angle in −π..π.
fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walker_speeds_up_jumps_from_the_ground_and_falls_in_the_air() {
        let walker = Walker::default();
        let grounded = KinematicMotion { grounded: true, ..KinematicMotion::default() };
        let v = walk(&walker, &grounded, Vec2::X, false, 0.05);
        assert!((v.x - 2.0).abs() < 1e-5 && v.y == 0.0, "40 per second², 0.05 s: {v}");
        let v = walk(&walker, &KinematicMotion { velocity: Vec3::X * 3.9, ..grounded.clone() }, Vec2::X, false, 0.05);
        assert!((v.x - 4.0).abs() < 1e-5, "no faster than its speed: {v}");
        assert_eq!(walk(&walker, &grounded, Vec2::ZERO, true, 0.05).y, walker.jump_speed);
        let air = KinematicMotion { velocity: Vec3::Y * 2.0, ..KinematicMotion::default() };
        let v = walk(&walker, &air, Vec2::ZERO, true, 0.05);
        assert!((v.y - (2.0 - 22.0 * 0.05)).abs() < 1e-5, "no jumping in the air: {v}");
    }
}
