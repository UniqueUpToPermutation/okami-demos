//! Running: what its player says becomes a [`Runner`]'s velocity (and gravity, and
//! jumps); spikes, a fall and the level's rules take it back to where it began; its [`Look`]
//! shows it standing or jumping, facing the way it runs; a [`Follow`]
//! (the camera) keeps it in view.
//!
//! Behaviours in Rust (okami's docs/design/rust-behaviours.md) on okami's kinematic bodies:
//! read last step's `KinematicMotion` (what the velocity became, whether it's on the
//! ground), ask for this step's change to it (`Cx::add_velocity`). It's moved by its
//! average velocity over the step ([`Stride`]), so it goes the same way
//! however long the steps are (tests/rates.rs).

use okami_ecs::PlayedBy;
use okami_sim::{Cx, Keep, KinematicBody, KinematicMotion, behaviour};
use okami_visual::{
    Transform,
    glam::{Vec2, Vec3, Vec4},
    sprite::SpriteDraw,
};
use serde::{Deserialize, Serialize};

use crate::components::{Hazard, Look};
use crate::level::touches;
use crate::signals::Signal;

/// Below this, a runner has fallen off the level.
const FALLEN: f32 = -12.0;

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

impl Keep for Running {}

/// What a [`Runner`]'s player wants, until they say otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Controls {
    /// −1, 0 or 1.
    pub run: f32,
    /// The jump is held.
    pub jump: bool,
}

impl Keep for Controls {}

/// The player: a `KinematicBody` run and jumped by the signals of the
/// platformer's controller, beside a `Collider2D` (so it never moves along z). A jump goes higher the longer it's
/// held (let go early: it falls `cut` times as hard while rising); a jump
/// pressed a little before landing, or a little after running off an edge
/// (`grace` seconds), still counts. Spikes and falling off the level take it back to where it began.
///
/// ```toml
/// [entity.Runner]
/// speed = 7.0          # running, units per second
/// acceleration = 210.0 # up to it (in the air: half)
/// braking = 280.0      # down from it, to stop or turn round (in the air: half)
/// jump_speed = 12.0    # up, when it jumps
/// gravity = 34.0       # down, units per second per second
/// ```
#[behaviour]
#[derive(Copy, Debug)]
pub struct Runner {
    pub speed: f32,
    pub acceleration: f32,
    pub braking: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    /// Gravity's multiple while rising with the jump let go.
    pub cut: f32,
    /// Coyote time and the jump buffer, in seconds.
    pub grace: f32,
    /// How its run goes; none until its first step.
    #[state]
    pub running: Option<Running>,
    /// What its player wants.
    #[state]
    pub controls: Controls,
    /// The jump was pressed since the last step.
    #[state]
    pub pressed: bool,
    /// It goes back to where it began in the next step.
    #[state]
    pub restart: bool,
}

impl Default for Runner {
    fn default() -> Self {
        Self {
            speed: 7.0,
            acceleration: 210.0,
            braking: 280.0,
            jump_speed: 12.0,
            gravity: 34.0,
            cut: 2.5,
            grace: 0.1,
            running: None,
            controls: Controls::default(),
            pressed: false,
            restart: false,
        }
    }
}

#[behaviour]
impl Runner {
    #[on(Signal::Run)]
    fn told_to_run(&mut self, _cx: &mut Cx, way: f32) {
        self.controls.run = way.clamp(-1.0, 1.0);
    }

    /// `held`: pressed, or let go.
    #[on(Signal::Jump)]
    fn told_to_jump(&mut self, _cx: &mut Cx, held: bool) {
        self.controls.jump = held;
        self.pressed |= held;
    }

    /// The level starts again.
    #[on(Signal::Restart)]
    fn told_to_restart(&mut self, _cx: &mut Cx) {
        self.restart = true;
    }

    /// (After its player's signals of the same step: it goes at once.)
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let me = cx.me();
        let (Some(body), Some(place)) = (cx.get::<KinematicBody>(me), cx.get::<Transform>(me)) else { return };
        let last = cx.get::<KinematicMotion>(me).cloned().unwrap_or_default();
        let pressed = std::mem::take(&mut self.pressed);
        let began = Running {
            start: self.running.map_or(place.translation, |running| running.start),
            since_press: f32::INFINITY,
            since_ground: 0.0,
            left: false,
            velocity: Vec3::ZERO,
            average: Vec3::ZERO,
        };
        if std::mem::take(&mut self.restart) {
            // Back to the start, standing still.
            cx.teleport(me, began.start);
            cx.add_velocity(me, -body.velocity);
            self.running = Some(began);
            self.show(cx, &began, last.grounded);
            return;
        }
        let dt = cx.dt();
        let mut now = self.running.unwrap_or(began);
        now.since_press = if pressed { 0.0 } else { now.since_press + dt };
        now.since_ground = if last.grounded { 0.0 } else { now.since_ground + dt };
        let Controls { run: way, jump: holding } = self.controls;
        let intent = Intent { run: way, holding, since_press: now.since_press, since_ground: now.since_ground };
        let stride = run(self, now.going(&last), last.grounded, intent, dt);
        (now.velocity, now.average) = (stride.velocity, stride.average);
        if stride.jumped {
            // One jump a press; none again until it's left the ground.
            (now.since_press, now.since_ground) = (f32::INFINITY, f32::INFINITY);
        }
        // The way its player wants, at once, still sliding the other way or not.
        if way != 0.0 {
            now.left = way < 0.0;
        }
        cx.add_velocity(me, stride.average - body.velocity);
        self.running = Some(now);
        self.show(cx, &now, last.grounded);

        // (Its own to say, not the level's: played with others, one's own runner is ahead of the host.)
        let Some(feet) = cx.world(me).map(|w| w.w_axis.truncate()) else { return };
        // Spikes: their lower part.
        let spiked = cx.in_scene::<Hazard>().filter_map(|(e, _)| cx.world(e)).any(|spikes| {
            touches(feet, spikes.w_axis.truncate() - Vec3::Y * 0.2, Vec2::new(0.35, 0.25))
        });
        if spiked || feet.y < FALLEN {
            log::info!("platformer: {} — back to the start", if spiked { "spiked" } else { "fell off" });
            self.restart = true;
        }
    }
}

impl Runner {
    /// Its [`Look`]: standing or jumping, facing the way it runs, in its [`PlayedBy`]'s colour.
    fn show(&self, cx: &mut Cx, now: &Running, grounded: bool) {
        let me = cx.me();
        let Some(look) = cx.children(me).find(|&child| cx.get::<Look>(child).is_some()) else { return };
        let Some(sprite) = cx.get::<SpriteDraw>(look) else { return };
        // Jumping from the step it jumps in: the ground is still the step before's, and only a jump goes
        // up from it.
        let standing = grounded && now.velocity.y <= 0.0;
        let [u0, v0, u1, v1] = uv_rect(if standing { STANDING } else { JUMPING });
        let uv_rect = if now.left { [u1, v0, u0, v1] } else { [u0, v0, u1, v1] };
        let color = tint(cx.get::<PlayedBy>(me));
        if sprite.uv_rect != uv_rect || sprite.color != color {
            cx.set(look, SpriteDraw { uv_rect, color, ..sprite.clone() });
        }
    }
}

/// Keeps its entity (the camera) on its player's [`Runner`], smoothly: `ease` is
/// how much of the gap it closes in a second (the gap left after a second
/// is `1 − ease` of it). Its z stays. Its player's is the first in its scene the keys here reach, which
/// among several players is its own only; somebody who only watches sees the first there is.
///
/// ```toml
/// [entity.Follow]
/// ease = 0.99
/// offset = [0, 2]   # where the runner is kept, from the middle
/// ```
#[behaviour]
#[derive(Copy, Debug)]
pub struct Follow {
    pub ease: f32,
    pub offset: Vec2,
}

impl Default for Follow {
    fn default() -> Self {
        Self { ease: 0.99, offset: Vec2::new(0.0, 2.0) }
    }
}

#[behaviour]
impl Follow {
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let me = cx.me();
        let runners = || cx.in_scene::<Runner>().map(|(e, _)| e);
        let own = runners().find(|&e| cx.is_controlled_here(e)).or_else(|| runners().next());
        let Some(at) = own.and_then(|e| cx.world(e)) else { return };
        let Some(&place) = cx.get::<Transform>(me) else { return };
        let want = at.w_axis.truncate().truncate() + self.offset;
        let now = place.translation.truncate();
        // The gap left after `dt` seconds: (1 − ease)^dt of it.
        let keep = (1.0 - self.ease.clamp(0.0, 0.999_999)).powf(cx.dt());
        let next = want + (now - want) * keep;
        if next.distance(now) > 1e-5 {
            cx.set(me, Transform { translation: next.extend(place.translation.z), ..place });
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
