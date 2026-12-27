//! Running: what its player says becomes each [`Runner`]'s velocity (and gravity, and
//! jumps); a [`Restart`] takes it back to where it began; its [`Look`]
//! shows it standing or jumping, facing the way it runs; a [`Follow`]
//! (the camera) keeps it in view.
//!
//! The game's part of okami's kinematic bodies: read last step's
//! `KinematicMotion` (what the velocity became, whether it's on the
//! ground), send this step's change to it (`BodyCommands`). It's moved by its
//! average velocity over the step ([`Stride`]), so it goes the same way
//! however long the steps are (tests/rates.rs).

use std::collections::HashMap;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Component, Entity, Parent, PlayedBy, Query, Store, WorldTransform};
use okami_sim::{BehaviourValue, BodyCommands, KinematicBody, KinematicMotion, PLAYER_INPUT, PlayerSignals, SIM_STEP, SimStep};
use okami_visual::{
    Transform,
    glam::{Vec2, Vec3, Vec4},
    sprite::SpriteDraw,
};
use serde::{Deserialize, Serialize};

use crate::components::{Follow, Look, Runner};
use crate::signals::Signal;

/// Put on a [`Runner`] (by its behaviour, when the rules say `restart`) to take it back to where it began;
/// [`Run`] takes it off once it's there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Restart {}

impl Component for Restart {}

/// The atlas's cells of the runner: standing, jumping.
pub const STANDING: u32 = 11;
pub const JUMPING: u32 = 12;

/// What a player's runner is tinted by its number (from 1): the first as it's painted.
const TINTS: [Vec4; 4] =
    [Vec4::ONE, Vec4::new(0.55, 0.8, 1.0, 1.0), Vec4::new(0.65, 1.0, 0.6, 1.0), Vec4::new(1.0, 0.65, 0.9, 1.0)];

fn tint(player: Option<&PlayedBy>) -> Vec4 {
    let number = player.map_or(1, |p| p.player.max(1));
    TINTS[(number as usize - 1) % TINTS.len()]
}

/// What the runner's player and timers say this step.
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

/// Where a step takes a runner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stride {
    /// Its velocity at the step's end: the next one starts from it.
    pub velocity: Vec3,
    /// Its average velocity over the step: what moves it. (Moved by the
    /// velocity at the end instead, it would jump higher the longer the
    /// steps are, and steps are as long as the display's frames, or the
    /// server's ticks.)
    pub average: Vec3,
    pub jumped: bool,
}

/// `from` going towards `to` by `rate` a second, for `dt` seconds: where it
/// is then, its average on the way, and the seconds left once it was there.
fn towards(from: f32, to: f32, rate: f32, dt: f32) -> (f32, f32, f32) {
    let needs = (to - from).abs() / rate;
    if needs >= dt {
        let end = from + (to - from).signum() * rate * dt;
        return (end, (from + end) * 0.5, 0.0);
    }
    let left = dt - needs;
    (to, ((from + to) * 0.5 * needs + to * left) / dt, left)
}

/// `from` (a velocity) going towards `to`, as [`towards`]: slowing down by `braking`, and once it goes
/// the right way (or stands), speeding up by `acceleration`.
fn steer(from: f32, to: f32, acceleration: f32, braking: f32, dt: f32) -> (f32, f32) {
    // As slow as it gets before it speeds up: standing, if it turns round.
    let slowest = if from * to <= 0.0 { 0.0 } else { from.abs().min(to.abs()).copysign(to) };
    let (slowed, average, left) = towards(from, slowest, braking, dt);
    if left <= 0.0 {
        return (slowed, average);
    }
    // `average` has it at `slowest` for what's left: instead, what it does then.
    let (end, after, _) = towards(slowed, to, acceleration, left);
    (end, average + (after - slowest) * left / dt)
}

/// `up` (a velocity) after `dt` seconds of gravity, and its average: harder
/// while rising with the jump let go.
fn fall(runner: &Runner, up: f32, holding: bool, dt: f32) -> (f32, f32) {
    let (top, rising, left) =
        if up > 0.0 && !holding { towards(up, 0.0, runner.gravity * runner.cut, dt) } else { (up, 0.0, dt) };
    let end = top - runner.gravity * left;
    (end, rising * f32::from(left < dt) + (top + end) * 0.5 * left / dt)
}

/// A runner's next step, from its velocity and whether it's on the ground:
/// across towards `run · speed` (braking harder than it speeds up), up by a jump (pressed within `grace` of
/// being on the ground: coyote time and the jump buffer), and down by
/// gravity.
pub fn run(runner: &Runner, going: Vec3, grounded: bool, intent: Intent, dt: f32) -> Stride {
    let grip = if grounded { 1.0 } else { 0.5 };
    let (across, across_average) =
        steer(going.x, intent.run * runner.speed, runner.acceleration * grip, runner.braking * grip, dt);
    let jumped = (grounded || intent.since_ground <= runner.grace) && intent.since_press <= runner.grace;
    let (up, up_average) = if jumped {
        fall(runner, runner.jump_speed, intent.holding, dt)
    } else if grounded {
        (0.0, 0.0)
    } else {
        fall(runner, going.y, intent.holding, dt)
    };
    Stride { velocity: Vec3::new(across, up, 0.0), average: Vec3::new(across_average, up_average, 0.0), jumped }
}

/// How a [`Runner`]'s run goes, made when it's first stepped.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Running {
    /// Where it began.
    pub start: Vec3,
    /// Seconds since the jump was last pressed (∞: not lately, or used).
    pub since_press: f32,
    /// Seconds since it was last on the ground.
    pub since_ground: f32,
    /// Which way it faces.
    pub left: bool,
    /// Its last step's.
    pub velocity: Vec3,
    pub average: Vec3,
}

impl Running {
    /// The velocity it goes on from, `last` being what its last step became:
    /// its own, but where something else changed the average it was moved by
    /// (a wall, the ground, a push), what that made of it.
    fn going(&self, last: &KinematicMotion) -> Vec3 {
        let as_asked = (last.velocity - self.average).abs().cmplt(Vec3::splat(1e-3));
        Vec3::select(as_asked, self.velocity, last.velocity)
    }
}

impl Component for Running {}

/// What a [`Runner`]'s player wants, until they say otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Controls {
    /// −1, 0 or 1.
    pub run: f32,
    /// The jump is held.
    pub jump: bool,
}

impl Component for Controls {}

type Bodies = Query<(
    Runner,
    KinematicBody,
    Transform,
    Option<KinematicMotion>,
    Option<Restart>,
    Option<Running>,
    Option<Controls>,
)>;

/// Every [`Runner`] run by its player's signals; each [`Restart`]ed one taken back to
/// its start, standing still; each [`Look`] showing its runner, in its [`PlayedBy`]'s colour. Velocities
/// and the teleport go to the body solver (`BodyCommands`), which moves the
/// runner by them this step.
#[derive(Ports, Default)]
pub struct Run {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    /// What the players said ([`Signal::Run`], [`Signal::Jump`]).
    #[input(requests = PLAYER_INPUT)]
    pub input: In<PlayerSignals>,
    #[input]
    pub bodies: In<Bodies>,
    #[input]
    pub looks: In<Query<(Look, Parent, SpriteDraw)>>,
    #[input]
    pub players: In<Query<(PlayedBy,)>>,
    #[output]
    pub commands: Out<BodyCommands>,
    #[output]
    pub restarted: Out<Store<Restart>>,
    #[output]
    pub set_looks: Out<Store<SpriteDraw>>,
    #[output]
    pub runnings: Out<Store<Running>>,
    #[output]
    pub set_controls: Out<Store<Controls>>,
}

#[okami_block::block]
impl Block for Run {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let input = io.read(self.input);
        let bodies = io.read(self.bodies);
        let bodies = bodies.view();
        let (mut commands, mut restarted) = (io.write(self.commands), io.write(self.restarted));
        let (mut runnings, mut set_controls) = (io.write(self.runnings), io.write(self.set_controls));
        // How each goes now, for the looks.
        let mut now: HashMap<Entity, Running> = HashMap::new();
        let none = KinematicMotion::default();
        for (entity, (runner, body, transform, last, restart, running, controls)) in bodies.iter() {
            let mut controls = controls.copied().unwrap_or_default();
            let mut pressed = false;
            for (signal, value) in input.heard_by::<Signal>(entity) {
                match (signal, value) {
                    (Signal::Run, BehaviourValue::Number(run)) => controls.run = run.clamp(-1.0, 1.0),
                    (Signal::Jump, BehaviourValue::Bool(jump)) => {
                        controls.jump = *jump;
                        pressed |= jump;
                    }
                    _ => {}
                }
            }
            let last = last.unwrap_or(&none);
            let mut state = running.copied().unwrap_or(Running {
                start: transform.translation,
                since_press: f32::INFINITY,
                since_ground: 0.0,
                left: false,
                velocity: Vec3::ZERO,
                average: Vec3::ZERO,
            });
            if restart.is_some() {
                // Back to the start, standing still.
                restarted.remove(entity);
                commands.teleport(entity, state.start).add_velocity(entity, -body.velocity);
                state = Running { since_press: f32::INFINITY, since_ground: 0.0, left: false, velocity: Vec3::ZERO, average: Vec3::ZERO, ..state };
                runnings.set(entity, state);
                now.insert(entity, state);
                set_controls.set(entity, controls);
                continue;
            }
            state.since_press = if pressed { 0.0 } else { state.since_press + dt };
            state.since_ground = if last.grounded { 0.0 } else { state.since_ground + dt };
            let intent = Intent { run: controls.run, holding: controls.jump, since_press: state.since_press, since_ground: state.since_ground };
            let stride = run(runner, state.going(last), last.grounded, intent, dt);
            (state.velocity, state.average) = (stride.velocity, stride.average);
            if stride.jumped {
                // One jump a press; none again until it's left the ground.
                (state.since_press, state.since_ground) = (f32::INFINITY, f32::INFINITY);
            }
            // The way its player wants, at once, still sliding the other way or not.
            if controls.run != 0.0 {
                state.left = controls.run < 0.0;
            }
            commands.add_velocity(entity, stride.average - body.velocity);
            runnings.set(entity, state);
            now.insert(entity, state);
            set_controls.set(entity, controls);
        }
        // The looks: standing or jumping, facing the way it runs.
        let (looks, players) = (io.read(self.looks), io.read(self.players));
        let players = players.view();
        let mut set_looks = io.write(self.set_looks);
        for (entity, (_, parent, sprite)) in looks.view().iter() {
            let Some(state) = now.get(&parent.get()) else { continue };
            // Jumping from the step it jumps in: the ground is still the step before's, and only a jump goes
            // up from it.
            let grounded = bodies.get(parent.get()).and_then(|(_, _, _, m, ..)| m).is_some_and(|m| m.grounded);
            let standing = grounded && state.velocity.y <= 0.0;
            let [u0, v0, u1, v1] = uv_rect(if standing { STANDING } else { JUMPING });
            let uv_rect = if state.left { [u1, v0, u0, v1] } else { [u0, v0, u1, v1] };
            let color = tint(players.get(parent.get()).map(|(p,)| p));
            if sprite.uv_rect != uv_rect || sprite.color != color {
                set_looks.set(entity, SpriteDraw { uv_rect, color, ..sprite.clone() });
            }
        }
    }
}

/// Each [`Follow`] (the camera) eased towards its player's [`Runner`], in its own
/// scene: the first the keys here reach, which among several players is its own only.
/// Somebody who only watches sees the first there is.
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

#[okami_block::block]
impl Block for FollowRunner {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let runners = io.read(self.runners);
        let runners = runners.view();
        let followers = io.read(self.followers);
        let followers = followers.view();
        let mut transforms = io.write(self.transforms);
        for (entity, (follow, transform)) in followers.iter() {
            let scene = followers.scene_of(entity);
            let own = |&(e, _): &(Entity, _)| runners.world().is_some_and(|w| w.is_controlled_here(e));
            let first = runners.in_scene(scene).find(own).or_else(|| runners.in_scene(scene).next());
            let Some(at) = first.map(|(_, (_, w))| w.matrix().w_axis.truncate()) else { continue };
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

/// The atlas's columns and rows (`content/icons/platformer.png`, 256 × 256).
const ATLAS: (u32, u32) = (4, 4);

/// The atlas's cell `at` as `[u0, v0, u1, v1]`, (u0, v0) its top left;
/// half a texel in from its edges, so filtering never reaches a neighbour.
fn uv_rect(at: u32) -> [f32; 4] {
    const TEXEL: (f32, f32) = (0.5 / 256.0, 0.5 / 256.0);
    let (w, h) = (1.0 / ATLAS.0 as f32, 1.0 / ATLAS.1 as f32);
    let (u, v) = ((at % ATLAS.0) as f32 * w, (at / ATLAS.0) as f32 * h);
    [u + TEXEL.0, v + TEXEL.1, u + w - TEXEL.0, v + h - TEXEL.1]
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
        let step = run(&runner, Vec3::ZERO, true, intent(1.0), 0.02);
        assert!((step.velocity.x - 4.2).abs() < 1e-5 && step.velocity.y == 0.0, "210 per second², 0.02 s: {step:?}");
        assert!((step.average.x - 2.1).abs() < 1e-5, "from standing: {step:?}");
        assert_eq!(run(&runner, Vec3::X * 6.9, true, intent(1.0), 0.05).velocity.x, 7.0, "no faster than its speed");
        // Pressed just before landing (the buffer) or just after leaving an edge (coyote time).
        let pressed = Intent { since_press: 0.05, holding: true, ..intent(0.0) };
        let step = run(&runner, Vec3::ZERO, true, pressed, 0.05);
        assert!(step.jumped && (step.velocity.y - (runner.jump_speed - 34.0 * 0.05)).abs() < 1e-5, "{step:?}");
        assert!(run(&runner, Vec3::NEG_Y, false, Intent { since_ground: 0.05, ..pressed }, 0.05).jumped, "coyote time");
        assert!(!run(&runner, Vec3::NEG_Y, false, Intent { since_ground: 0.5, ..pressed }, 0.05).jumped, "too late");
    }

    #[test]
    fn it_turns_round_and_stops_faster_than_it_speeds_up() {
        let runner = Runner::default();
        let after = |going: f32, wants, dt| run(&runner, Vec3::X * going, true, intent(wants), dt).velocity.x;
        assert!(after(7.0, -1.0, 0.025).abs() < 1e-4, "280 per second²: standing after 25 ms");
        assert!((after(7.0, -1.0, 0.045) + 4.2).abs() < 1e-4, "then 210 per second² the other way");
        assert_eq!(after(7.0, 0.0, 0.05), 0.0, "to a stop, and no further");
        assert_eq!(after(9.0, 1.0, 0.05), 7.0, "down to its speed");
    }

    #[test]
    fn letting_go_of_the_jump_cuts_it_short() {
        let runner = Runner::default();
        let rising = |holding| run(&runner, Vec3::Y * 8.0, false, Intent { holding, ..intent(0.0) }, 0.05).velocity.y;
        assert!((rising(true) - (8.0 - 34.0 * 0.05)).abs() < 1e-5 && rising(false) < rising(true));
    }

    /// One long step goes as far, and ends as fast, as many short ones: up
    /// to speed, and over the top of a jump let go.
    #[test]
    fn a_long_step_is_many_short_ones() {
        let runner = Runner::default();
        for (going, grounded) in [(Vec3::ZERO, true), (Vec3::new(-2.0, 5.0, 0.0), false), (Vec3::X * -7.0, true)] {
            let long = run(&runner, going, grounded, intent(1.0), 0.2);
            let (mut velocity, mut moved) = (going, Vec3::ZERO);
            for _ in 0..200 {
                let short = run(&runner, velocity, grounded, intent(1.0), 0.001);
                velocity = short.velocity;
                moved += short.average * 0.001;
            }
            assert!(long.velocity.distance(velocity) < 1e-2, "{long:?}, not {velocity}");
            assert!((long.average * 0.2).distance(moved) < 1e-3, "{long:?}, not {}", moved / 0.2);
        }
    }
}
