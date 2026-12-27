//! Walking: what its player says becomes each [`Walker`]'s desired velocity (and
//! gravity, and jumps), and every [`Falls`] body falls. The kinematic body
//! solver does the rest: walls, steps, slopes, pushing crates, riding the
//! elevator.
//!
//! The game's part of okami's kinematic bodies: read last step's
//! `KinematicMotion` (what the velocity became, whether it's on the
//! ground), send the solver this step's change to the velocity
//! (`BodyCommands`: what's wanted less `KinematicBody::velocity`).

use std::collections::HashMap;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Component, Entity, Parent, Query, Store};
use okami_sim::{BehaviourValue, BodyCommands, KinematicBody, KinematicMotion, PLAYER_INPUT, PlayerSignals, SIM_STEP, SimStep};
use okami_visual::{
    Transform,
    glam::{Quat, Vec2, Vec3},
};

use serde::{Deserialize, Serialize};

use crate::components::{Facing, Falls, Walker};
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

/// How a [`Walker`] goes: made when it's first stepped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Walking {
    /// Which way its player wants to go (x, z), until they say otherwise.
    pub wish: Vec2,
    /// Which way it faces (radians about +y; 0 is −z), once it has walked.
    pub yaw: Option<f32>,
}

impl Component for Walking {}

type Bodies = Query<(KinematicBody, Option<Walker>, Option<Falls>, Option<KinematicMotion>, Option<Walking>)>;

/// Every [`Walker`] walked by its player's signals, every [`Falls`] body falling; each
/// [`Facing`] turned towards where its walker goes.
#[derive(Ports, Default)]
pub struct Walk {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    /// What the players said ([`Signal::Walk`], [`Signal::Jump`]).
    #[input(requests = PLAYER_INPUT)]
    pub input: In<PlayerSignals>,
    #[input]
    pub bodies: In<Bodies>,
    #[input]
    pub faces: In<Query<(Facing, Parent, Transform)>>,
    /// Velocity changes, to the solver (this step's move).
    #[output]
    pub commands: Out<BodyCommands>,
    #[output]
    pub set_transforms: Out<Store<Transform>>,
    #[output]
    pub walkings: Out<Store<Walking>>,
}

#[okami_block::block]
impl Block for Walk {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let input = io.read(self.input);
        let bodies = io.read(self.bodies);
        let mut commands = io.write(self.commands);
        let mut walkings = io.write(self.walkings);
        let mut facing: HashMap<Entity, f32> = HashMap::new();
        let none = KinematicMotion::default();
        for (entity, (body, walker, falls, last, walking)) in bodies.view().iter() {
            let last = last.unwrap_or(&none);
            let velocity = match (walker, falls) {
                (Some(walker), _) => {
                    let mut now = walking.copied().unwrap_or_default();
                    let mut jump = false;
                    for (signal, value) in input.heard_by::<Signal>(entity) {
                        match (signal, value) {
                            (Signal::Walk, BehaviourValue::Vec3(to)) => now.wish = Vec2::new(to.x, to.z).clamp_length_max(1.0),
                            (Signal::Jump, _) => jump = true,
                            _ => {}
                        }
                    }
                    let v = walk(walker, last, now.wish, jump, dt);
                    let across = Vec2::new(v.x, v.z);
                    if across.length() > 0.3 {
                        let want = (-across.x).atan2(-across.y);
                        let yaw = now.yaw.unwrap_or(want);
                        let turn = wrap(want - yaw);
                        now.yaw = Some(wrap(yaw + turn.clamp(-TURN_SPEED * dt, TURN_SPEED * dt)));
                    }
                    facing.extend(now.yaw.map(|yaw| (entity, yaw)));
                    if walking != Some(&now) {
                        walkings.set(entity, now);
                    }
                    v
                }
                (None, Some(falls)) => {
                    let fall = if last.grounded { 0.0 } else { last.velocity.y - falls.gravity * dt };
                    Vec3::new(0.0, fall, 0.0)
                }
                (None, None) => continue,
            };
            commands.add_velocity(entity, velocity - body.velocity);
        }
        let faces = io.read(self.faces);
        let mut transforms = io.write(self.set_transforms);
        for (entity, (_, parent, transform)) in faces.view().iter() {
            let Some(&yaw) = facing.get(&parent.get()) else { continue };
            let rotation = Quat::from_rotation_y(yaw);
            // (To the last digit: a client's must come to be the host's.)
            if transform.rotation != rotation {
                transforms.set(entity, Transform { rotation, ..*transform });
            }
        }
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
