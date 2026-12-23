//! Running: the keys become each [`Runner`]'s velocity (and gravity, and
//! jumps); a [`Restart`] takes it back to where it began; its [`Look`]
//! shows it standing or jumping, facing the way it runs; a [`Follow`]
//! (the camera) keeps it in view.
//!
//! The game's part of okami's kinematic bodies: read last step's
//! `KinematicMotion` (what the velocity became, whether it's on the
//! ground), set this step's `KinematicBody::velocity`. The velocity set now
//! moves the body next step.

use std::collections::{HashMap, HashSet};

use okami_block::{Block, In, Inbox, Io, Out, Ports};
use okami_core::{Key, KeyEvent};
use okami_ecs::{Component, Entity, Parent, Query, Store, WorldTransform};
use okami_engine::input::KEY_INPUT;
use okami_sim::{KinematicBody, KinematicMotion, SIM_STEP, SimStep, Teleport};
use okami_visual::{
    Transform,
    glam::{Vec2, Vec3},
    sprite::SpriteDraw,
};
use serde::{Deserialize, Serialize};

use crate::components::{Follow, Look, Runner};

/// Put on a [`Runner`] (by the rules) to take it back to where it began;
/// [`Run`] takes it off once it's there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Restart {}

impl Component for Restart {}

/// The atlas's cells of the runner: standing, jumping.
pub const STANDING: u32 = 6;
pub const JUMPING: u32 = 7;

/// Which way the keys run: −1, 0 or 1.
pub fn direction(held: &HashSet<Key>) -> f32 {
    let any = |keys: [Key; 2]| keys.iter().any(|k| held.contains(k));
    (any([Key::KeyD, Key::ArrowRight]) as i32 - any([Key::KeyA, Key::ArrowLeft]) as i32) as f32
}

/// Whether `key` jumps.
fn jumps(key: Key) -> bool {
    matches!(key, Key::Space | Key::KeyW | Key::ArrowUp)
}

/// What the runner's keys and timers say this step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Intent {
    /// −1, 0 or 1.
    pub run: f32,
    /// The jump is held.
    pub holding: bool,
    /// Seconds since the jump was last pressed (∞: not lately).
    pub since_press: f32,
    /// Seconds since it was last on the ground.
    pub since_ground: f32,
}

/// What a runner is going at now: `now`, the velocity it was given last
/// step (moving it this step), less what the level took out of `before`
/// (the one before, which `last`, the solver's last motion, answers to):
/// an axis the level blocked (a wall, the ground, a ceiling) goes at the
/// motion's speed instead. (A velocity set moves the body the step after,
/// and its motion is read the step after that: integrating from the
/// motion alone would run two velocities a step apart, in turn.)
pub fn going(now: Vec3, before: Vec3, last: &KinematicMotion) -> Vec3 {
    let mut going = now;
    for axis in 0..2 {
        let (asked, got) = (before[axis], last.velocity[axis]);
        if got.abs() < asked.abs() - 1e-3 || got * asked < 0.0 {
            going[axis] = if now[axis] * asked > 0.0 { got } else { now[axis] };
        }
    }
    if last.grounded && going.y < 0.0 {
        going.y = 0.0;
    }
    going
}

/// A runner's next velocity from what it's going at ([`going`]): across
/// towards `run · speed`, up by a jump (pressed within `grace` of being on
/// the ground: coyote time and the jump buffer), else down by gravity
/// (harder while rising with the jump let go). Whether it jumped.
pub fn run(runner: &Runner, last: &KinematicMotion, going: Vec3, intent: Intent, dt: f32) -> (Vec3, bool) {
    let accel = if last.grounded { runner.acceleration } else { runner.acceleration * 0.5 };
    let wish = intent.run * runner.speed;
    let gap = wish - going.x;
    let across = going.x + gap.clamp(-accel * dt, accel * dt);
    let can_jump = last.grounded || intent.since_ground <= runner.grace;
    if can_jump && intent.since_press <= runner.grace {
        return (Vec3::new(across, runner.jump_speed, 0.0), true);
    }
    let up = if last.grounded && going.y <= 0.0 {
        0.0
    } else {
        let rising_cut = going.y > 0.0 && !intent.holding;
        going.y - runner.gravity * if rising_cut { runner.cut } else { 1.0 } * dt
    };
    (Vec3::new(across, up, 0.0), false)
}

/// A runner's own: where it began, its timers, where it faces.
#[derive(Clone, Copy, Debug)]
struct State {
    start: Vec3,
    /// The velocity given the step before last (what the last motion answers to).
    before: Vec3,
    since_press: f32,
    since_ground: f32,
    left: bool,
}

type Bodies = Query<(Runner, KinematicBody, Transform, Option<KinematicMotion>, Option<Restart>)>;

/// Every [`Runner`] run by the keys; each [`Restart`]ed one taken back to
/// its start (a `Teleport`: a game block mustn't write a body's
/// `Transform`, the body solver does), standing still; each [`Look`]
/// showing its runner.
#[derive(Ports, Default)]
pub struct Run {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    /// The window's keys (or the scene editor's, while it plays).
    #[inbox(capacity = 256, requests = KEY_INPUT)]
    pub keys: Inbox<KeyEvent>,
    #[input]
    pub bodies: In<Bodies>,
    #[input]
    pub looks: In<Query<(Look, Parent, SpriteDraw)>>,
    #[output]
    pub set_bodies: Out<Store<KinematicBody>>,
    #[output]
    pub restarted: Out<Store<Restart>>,
    #[output]
    pub teleports: Out<Store<Teleport>>,
    #[output]
    pub set_looks: Out<Store<SpriteDraw>>,
    #[state]
    held: HashSet<Key>,
    #[state]
    states: HashMap<Entity, State>,
}

impl Block for Run {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let mut pressed = false;
        for key in io.receive(self.keys) {
            if key.pressed {
                pressed |= jumps(key.key) && !key.repeat;
                self.held.insert(key.key);
            } else {
                self.held.remove(&key.key);
            }
        }
        let holding = self.held.iter().any(|&k| jumps(k));
        let wish = direction(&self.held);
        let bodies = io.read(self.bodies);
        let bodies = bodies.view();
        self.states.retain(|e, _| bodies.get(*e).is_some());
        let (mut set, mut restarted) = (io.write(self.set_bodies), io.write(self.restarted));
        let none = KinematicMotion::default();
        for (entity, (runner, body, transform, last, restart)) in bodies.iter() {
            let last = last.unwrap_or(&none);
            let state = self.states.entry(entity).or_insert(State {
                start: transform.translation,
                before: Vec3::ZERO,
                since_press: f32::INFINITY,
                since_ground: 0.0,
                left: false,
            });
            if restart.is_some() {
                // Back to the start, standing still.
                restarted.remove(entity);
                io.write(self.teleports).set(entity, Teleport { to: state.start });
                (state.since_press, state.since_ground, state.left) = (f32::INFINITY, 0.0, false);
                state.before = Vec3::ZERO;
                set.set(entity, KinematicBody { velocity: Vec3::ZERO, ..*body });
                continue;
            }
            state.since_press = if pressed { 0.0 } else { state.since_press + dt };
            state.since_ground = if last.grounded { 0.0 } else { state.since_ground + dt };
            let intent = Intent { run: wish, holding, since_press: state.since_press, since_ground: state.since_ground };
            let going = going(body.velocity, state.before, last);
            state.before = body.velocity;
            let (velocity, jumped) = run(runner, last, going, intent, dt);
            if jumped {
                // One jump a press; none again until it's left the ground.
                (state.since_press, state.since_ground) = (f32::INFINITY, f32::INFINITY);
            }
            if velocity.x.abs() > 0.1 {
                state.left = velocity.x < 0.0;
            }
            if velocity != body.velocity {
                set.set(entity, KinematicBody { velocity, ..*body });
            }
        }
        // The looks: standing or jumping, facing the way it runs.
        let looks = io.read(self.looks);
        let mut set_looks = io.write(self.set_looks);
        for (entity, (_, parent, sprite)) in looks.view().iter() {
            let Some(state) = self.states.get(&parent.get()) else { continue };
            let grounded = bodies.get(parent.get()).and_then(|(_, _, _, m, _)| m).is_some_and(|m| m.grounded);
            let [u0, v0, u1, v1] = crate::uv_rect(if grounded { STANDING } else { JUMPING });
            let uv_rect = if state.left { [u1, v0, u0, v1] } else { [u0, v0, u1, v1] };
            if sprite.uv_rect != uv_rect {
                set_looks.set(entity, SpriteDraw { uv_rect, ..sprite.clone() });
            }
        }
    }
}

/// Each [`Follow`] (the camera) eased towards the first [`Runner`].
#[derive(Ports, Default)]
pub struct FollowRunner {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub runners: In<Query<(Runner, WorldTransform)>>,
    #[input]
    pub followers: In<Query<(Follow, Transform)>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
}

impl Block for FollowRunner {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let runners = io.read(self.runners);
        let Some(at) = runners.view().iter().next().map(|(_, (_, w))| w.matrix().w_axis.truncate()) else { return };
        let followers = io.read(self.followers);
        let mut transforms = io.write(self.transforms);
        for (entity, (follow, transform)) in followers.view().iter() {
            let want = at.truncate() + Vec2::from(follow.offset);
            let now = transform.translation.truncate();
            // The gap left after `dt` seconds: (1 − ease)^dt of it.
            let keep = (1.0 - follow.ease.clamp(0.0, 0.999_999)).powf(dt);
            let next = want + (now - want) * keep;
            if next.distance(now) > 1e-5 {
                transforms.set(entity, Transform { translation: next.extend(transform.translation.z), ..*transform });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(run: f32) -> Intent {
        Intent { run, holding: false, since_press: f32::INFINITY, since_ground: 0.0 }
    }

    #[test]
    fn a_runner_speeds_up_and_jumps_with_some_grace() {
        let runner = Runner::default();
        let ground = KinematicMotion { grounded: true, ..KinematicMotion::default() };
        let (v, _) = run(&runner, &ground, Vec3::ZERO, intent(1.0), 0.05);
        assert!((v.x - 3.5).abs() < 1e-5 && v.y == 0.0, "70 per second², 0.05 s: {v}");
        let fast = KinematicMotion { velocity: Vec3::X * 6.9, ..ground.clone() };
        assert!((run(&runner, &fast, fast.velocity, intent(1.0), 0.05).0.x - 7.0).abs() < 1e-5, "no faster than its speed");
        // Pressed just before landing (the buffer) or just after leaving an edge (coyote time).
        let pressed = Intent { since_press: 0.05, ..intent(0.0) };
        assert_eq!(run(&runner, &ground, Vec3::ZERO, pressed, 0.05), (Vec3::Y * runner.jump_speed, true));
        let air = KinematicMotion { velocity: Vec3::NEG_Y, ..KinematicMotion::default() };
        assert!(run(&runner, &air, air.velocity, Intent { since_ground: 0.05, ..pressed }, 0.05).1, "coyote time");
        assert!(!run(&runner, &air, air.velocity, Intent { since_ground: 0.5, ..pressed }, 0.05).1, "too late");
    }

    /// What it was given carries on unless the level took it out.
    #[test]
    fn going_is_the_last_velocity_given_less_what_was_blocked() {
        let free = KinematicMotion { velocity: Vec3::new(3.0, 10.0, 0.0), ..KinematicMotion::default() };
        let now = Vec3::new(3.5, 8.3, 0.0);
        assert_eq!(going(now, free.velocity, &free), now, "nothing in the way: what it was given");
        // Just jumped: the last motion still on the ground, going up.
        let ground = KinematicMotion { grounded: true, ..KinematicMotion::default() };
        assert_eq!(going(Vec3::Y * 12.0, Vec3::ZERO, &ground), Vec3::Y * 12.0);
        // Landed, falling given: stopped.
        let landed = KinematicMotion { grounded: true, ..KinematicMotion::default() };
        assert_eq!(going(Vec3::NEG_Y * 5.0, Vec3::NEG_Y * 4.0, &landed), Vec3::ZERO);
        // A ceiling and a wall: the rise and the run taken out.
        let bumped = KinematicMotion { velocity: Vec3::ZERO, ..KinematicMotion::default() };
        assert_eq!(going(Vec3::new(4.0, 6.0, 0.0), Vec3::new(4.0, 7.0, 0.0), &bumped), Vec3::ZERO);
    }

    #[test]
    fn letting_go_of_the_jump_cuts_it_short() {
        let runner = Runner::default();
        let rising = KinematicMotion { velocity: Vec3::Y * 8.0, ..KinematicMotion::default() };
        let held = run(&runner, &rising, rising.velocity, Intent { holding: true, ..intent(0.0) }, 0.05).0.y;
        let let_go = run(&runner, &rising, rising.velocity, intent(0.0), 0.05).0.y;
        assert!((held - (8.0 - 34.0 * 0.05)).abs() < 1e-5 && let_go < held, "{held} vs {let_go}");
    }
}
