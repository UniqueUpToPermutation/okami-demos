//! Walking: the keys held become each [`Walker`]'s desired velocity (and
//! gravity, and jumps), and every [`Falls`] body falls. The kinematic body
//! solver does the rest: walls, steps, slopes, pushing crates, riding the
//! elevator.
//!
//! The game's part of okami's kinematic bodies: read last step's
//! `KinematicMotion` (what the velocity became, whether it's on the
//! ground), send the solver this step's change to the velocity
//! (`BodyCommands`: what's wanted less `KinematicBody::velocity`).

use std::collections::{HashMap, HashSet};

use okami_block::{Block, In, Inbox, Io, Out, Ports};
use okami_core::{Key, KeyEvent};
use okami_ecs::{Entity, Parent, Query, Store};
use okami_engine::input::KEY_INPUT;
use okami_sim::{BodyCommands, KinematicBody, KinematicMotion, SIM_STEP, SimStep};
use okami_visual::{
    Transform,
    glam::{Quat, Vec2, Vec3},
};

use crate::components::{Facing, Falls, Walker};

/// How fast the body turns to face where it walks (radians per second, at most).
const TURN_SPEED: f32 = 12.0;

/// Which way the keys held point, on the ground (x, z): W or ↑ is −z (away
/// from the camera, which looks along −z), D or → is +x. Unit length, or zero.
pub fn direction(held: &HashSet<Key>) -> Vec2 {
    let any = |keys: [Key; 2]| keys.iter().any(|k| held.contains(k));
    let x = any([Key::KeyD, Key::ArrowRight]) as i32 - any([Key::KeyA, Key::ArrowLeft]) as i32;
    let z = any([Key::KeyS, Key::ArrowDown]) as i32 - any([Key::KeyW, Key::ArrowUp]) as i32;
    Vec2::new(x as f32, z as f32).normalize_or_zero()
}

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

type Bodies = Query<(KinematicBody, Option<Walker>, Option<Falls>, Option<KinematicMotion>)>;

/// Every [`Walker`] walked by the keys, every [`Falls`] body falling; each
/// [`Facing`] turned towards where its walker goes.
#[derive(Ports, Default)]
pub struct Walk {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    /// The window's keys (or the scene editor's, while it plays).
    #[inbox(capacity = 256, requests = KEY_INPUT)]
    pub keys: Inbox<KeyEvent>,
    #[input]
    pub bodies: In<Bodies>,
    #[input]
    pub faces: In<Query<(Facing, Parent, Transform)>>,
    /// Velocity changes, to the solver (this step's move).
    #[output]
    pub commands: Out<BodyCommands>,
    #[output]
    pub set_transforms: Out<Store<Transform>>,
    /// The keys held now.
    #[state]
    held: HashSet<Key>,
    /// Which way each walker faces (radians about +y; 0 is −z).
    #[state]
    facing: HashMap<Entity, f32>,
}

#[okami_block::block]
impl Block for Walk {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let mut jump = false;
        for key in io.receive(self.keys) {
            if key.pressed {
                jump |= key.key == Key::Space && !key.repeat;
                self.held.insert(key.key);
            } else {
                self.held.remove(&key.key);
            }
        }
        let wish = direction(&self.held);
        let bodies = io.read(self.bodies);
        let mut commands = io.write(self.commands);
        let none = KinematicMotion::default();
        for (entity, (body, walker, falls, last)) in bodies.view().iter() {
            let last = last.unwrap_or(&none);
            let velocity = match (walker, falls) {
                (Some(walker), _) => {
                    let v = walk(walker, last, wish, jump, dt);
                    let across = Vec2::new(v.x, v.z);
                    if across.length() > 0.3 {
                        let want = (-across.x).atan2(-across.y);
                        let yaw = self.facing.entry(entity).or_insert(want);
                        let turn = wrap(want - *yaw);
                        *yaw = wrap(*yaw + turn.clamp(-TURN_SPEED * dt, TURN_SPEED * dt));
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
            let Some(&yaw) = self.facing.get(&parent.get()) else { continue };
            let rotation = Quat::from_rotation_y(yaw);
            if !transform.rotation.abs_diff_eq(rotation, 1e-5) {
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
    fn keys_point_the_way_relative_to_the_camera() {
        let held = |keys: &[Key]| keys.iter().copied().collect::<HashSet<_>>();
        assert_eq!(direction(&held(&[Key::KeyW])), Vec2::new(0.0, -1.0));
        assert_eq!(direction(&held(&[Key::ArrowRight])), Vec2::new(1.0, 0.0));
        let diagonal = direction(&held(&[Key::KeyW, Key::KeyD]));
        assert!((diagonal.length() - 1.0).abs() < 1e-6 && diagonal.x > 0.0 && diagonal.y < 0.0);
        assert_eq!(direction(&held(&[Key::KeyW, Key::KeyS])), Vec2::ZERO, "opposites cancel");
    }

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
