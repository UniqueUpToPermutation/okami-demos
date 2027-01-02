//! The third person demo (content/scenes/third_person.scene.toml) played through in the whole project
//! without a window: to each crystal, by stairs, jumps and the ferry, until the beacon burns.

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use okami_character::ThirdPersonState;
use okami_core::Key;
use okami_ecs::{Entity, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_sim::{CHANGE_SCENE, ChangeScene, KinematicMotion};
use okami_visual::{
    Ambient, InstanceValues, Light,
    glam::{Vec2, Vec3, Vec3Swizzles, vec2},
};
use ruins::{Beacon, Crystal, Ferry};

/// What the player does next.
#[derive(Clone, Copy, Debug)]
enum Go {
    /// Runs there.
    To(f32, f32),
    /// Runs there, jumping a little after it starts.
    Jump(f32, f32),
    /// Waits for the ferry to be at this end (0 where it's placed, 1 the other).
    Ferry(f32),
}
use Go::{Jump, To};

/// One game at a time: okami's asset registry is the process's, and two games
/// in one would wait for each other's assets for ever.
fn alone() -> MutexGuard<'static, ()> {
    static RUNNING: Mutex<()> = Mutex::new(());
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()) // a test that failed before is no matter
}

struct Play {
    game: Headless,
    player: Entity,
    /// After every round: for pictures.
    seen: Box<dyn FnMut(&Headless)>,
    /// Given back last: fields are dropped in order, the game first.
    _alone: MutexGuard<'static, ()>,
}

impl Play {
    fn start(name: &str, size: (u32, u32), seen: Box<dyn FnMut(&Headless)>) -> Self {
        let alone = alone();
        let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let pace = Pace::Rounds { step: STEP, deltas: 2 };
        let mut game = Headless::start_at(&project, app::game, app::controllers, size, &out, pace).expect("the project starts");
        for _ in 0..60 {
            game.round().unwrap();
        }
        game.send(CHANGE_SCENE, ChangeScene::to("scenes/third_person.scene.toml")).unwrap();
        // By the clock: it's read from files meanwhile, however many rounds go by.
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(120) {
            game.round().unwrap();
            let player = game.sim().world().storage::<ThirdPersonState>().and_then(|s| s.entities().first().copied());
            if let Some(player) = player {
                let mut play = Self { game, player, seen: Box::new(|_| ()), _alone: alone };
                play.rounds(60);
                play.seen = seen;
                return play;
            }
        }
        panic!("nobody to play");
    }

    /// No shadows: most of a step's time without a graphics card, and nobody's looking.
    fn unlit(mut self) -> Self {
        {
            let mut world = self.game.sim().world_mut();
            let (sun, light) = world.storage::<Light>().unwrap().iter().find(|(_, l)| l.shadows).map(|(e, l)| (e, *l)).unwrap();
            world.insert(sun, Light { shadows: false, ..light });
            let ambient = world.storage::<Ambient>().unwrap().iter().map(|(e, a)| (e, *a)).next().unwrap();
            world.insert(ambient.0, ambient.1.with_occlusion(0.0));
        }
        self.rounds(1);
        self
    }

    fn rounds(&mut self, n: usize) {
        for _ in 0..n {
            self.game.round().unwrap();
            (self.seen)(&self.game);
        }
    }

    fn feet(&self) -> Vec3 {
        self.game.sim().world().get::<WorldTransform>(self.player).unwrap().matrix().w_axis.truncate()
    }

    fn grounded(&self) -> bool {
        self.game.sim().world().get::<KinematicMotion>(self.player).is_some_and(|m| m.grounded)
    }

    /// The camera a little further round towards `to`, as a player's hand would turn it.
    fn look(&self, to: Vec2, most: f32) {
        let mut world = self.game.sim().world_mut();
        let state = *world.get::<ThirdPersonState>(self.player).unwrap();
        let off = (f32::atan2(-to.x, -to.y) - state.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        world.insert(self.player, ThirdPersonState { yaw: state.yaw + off.clamp(-most, most), ..state });
    }

    fn go(&mut self, go: Go) {
        let (to, jumps) = match go {
            To(x, z) => (vec2(x, z), false),
            Jump(x, z) => (vec2(x, z), true),
            Go::Ferry(end) => {
                // Just come, so there's time to get on or off.
                let there = |play: &Self| (play.ferry() - end).abs() < 0.01;
                for wanted in [false, true] {
                    (0..14 * 60).find(|_| {
                        self.rounds(1);
                        there(self) == wanted
                    });
                }
                assert!(there(self), "no ferry");
                return;
            }
        };
        // Turned before it sets off, and then kept on course.
        for _ in 0..40 {
            self.look(to - self.feet().xz(), 0.1);
            self.rounds(1);
        }
        let from = self.feet().xz();
        let (mut running, mut last) = (false, from);
        // (A short jump from slower.)
        let run_up = if from.distance(to) < 2.3 { 0.08 } else { 0.3 };
        let mut jumped = !jumps;
        for _ in 0..10 * 60 {
            let at = self.feet().xz();
            let (left, speed) = (at.distance(to), at.distance(last) / STEP as f32);
            last = at;
            if left < 0.3 && speed < 0.5 && self.grounded() {
                break;
            }
            self.look(to - at, 0.3);
            // Let go of in time to stop there; in the air it hardly slows.
            let runs = left > if self.grounded() { speed * speed / 50.0 + 0.1 } else { 1.3 };
            if runs != running {
                running = runs;
                self.game.key(Key::KeyW, runs);
            }
            if !jumped && at.distance(from) > run_up {
                jumped = true;
                for pressed in [true, false] {
                    self.game.key(Key::Space, pressed);
                }
            }
            self.rounds(1);
        }
        self.game.key(Key::KeyW, false);
        self.rounds(20);
        let at = self.feet();
        assert!(at.xz().distance(to) < 0.6 && self.grounded(), "{go:?} from {from}: {at}");
    }

    /// 0 where it's placed, 1 at the other end.
    fn ferry(&self) -> f32 {
        let world = self.game.sim().world();
        let (ferry, settings) = world.storage::<Ferry>().unwrap().iter().next().unwrap();
        let at = world.get::<WorldTransform>(ferry).unwrap().matrix().w_axis.truncate();
        (at.x - 5.3) / settings.to.x
    }

    fn beacon<T>(&self, get: impl Fn(&Beacon) -> T) -> T {
        get(self.game.sim().world().storage::<Beacon>().unwrap().iter().next().unwrap().1)
    }

    fn taken(&self) -> Vec<u32> {
        let world = self.game.sim().world();
        let mut taken: Vec<u32> = world.storage::<Crystal>().unwrap().iter().filter(|(_, c)| c.taken).map(|(_, c)| c.place as u32 + 1).collect();
        taken.sort();
        taken
    }
}

/// From the start to each crystal, and its number.
const ROUTE: &[(u32, &[Go])] = &[
    (1, &[To(-3.6, 12.8), Jump(-6.7, 12.8), Jump(-5.6, 14.6)]),
    (2, &[To(0.0, 13.0), To(6.0, 13.0), To(11.2, 13.0)]),
    (3, &[To(13.2, 7.0), To(9.7, 6.4), Jump(9.7, 3.5), Jump(11.9, 2.2), Jump(14.2, 1.5), Jump(16.5, 0.5), Jump(18.1, -1.8)]),
    (5, &[To(8.0, -3.0), To(2.2, -3.0), To(2.2, -12.5), To(-6.0, -15.5)]),
    (6, &[To(-10.3, -17.8), Jump(-12.7, -17.8), To(-12.7, -17.5), Jump(-12.6, -15.8), Jump(-15.0, -16.0), To(-17.0, -17.5)]),
    (7, &[To(-15.0, -16.0), To(-10.0, -15.0), To(3.0, -17.0), Go::Ferry(0.0), To(5.3, -17.0), Go::Ferry(1.0), To(14.0, -17.3)]),
    (8, &[To(14.0, -11.5), To(14.0, -17.0)]),
    (4, &[To(14.0, -10.0), To(6.0, -7.0), To(-7.0, 5.0), To(-14.5, 5.0)]),
];

#[test]
fn every_crystal_can_be_reached_and_the_beacon_burns() {
    let mut play = Play::start("third-person-content", (64, 36), Box::new(|_| ())).unlit();
    assert!(play.feet().distance(Vec3::new(0.0, 0.1, 16.0)) < 0.1 && play.grounded());
    play_through(&mut play);
}

fn play_through(play: &mut Play) {
    let mut found = Vec::new();
    for &(crystal, way) in ROUTE {
        assert!(!play.beacon(|b| b.burning), "only with all of them");
        way.iter().for_each(|&go| play.go(go));
        found.push(crystal);
        found.sort();
        assert_eq!(play.taken(), found, "at {}", play.feet());
    }
    // Out of the gatehouse, to see it.
    play.go(To(-6.0, 5.0));
    for _ in 0..3 * 60 {
        play.look(-play.feet().xz(), 0.05);
        play.rounds(1);
    }
    assert!(play.beacon(|b| b.burning && b.lit > 0.95));
    {
        let world = play.game.sim().world();
        let brightest = world.storage::<Light>().unwrap().iter().map(|(_, l)| l.intensity).fold(0.0, f32::max);
        assert!(brightest > 10.0, "its light: {brightest}");
        assert!(world.storage::<InstanceValues>().is_some_and(|s| s.len() == 1), "its gem's glow");
        // They circle it.
        for (e, _) in world.storage::<Crystal>().unwrap().iter() {
            let at = world.get::<WorldTransform>(e).unwrap().matrix().w_axis.truncate();
            assert!((at.xz().length() - 1.7).abs() < 0.2 && (at.y - 3.4).abs() < 0.2, "{at}");
        }
    }
    // Then they go home, and it can be played again.
    play.rounds(15 * 60);
    assert!(!play.beacon(|b| b.burning));
    assert!(play.taken().is_empty());
}

/// Pictures to look at: `OKAMI_PICTURES=<folder> cargo test --test third_person pictures`, every
/// `OKAMI_EVERY`th frame (30).
#[test]
fn pictures() {
    let Some(folder) = std::env::var_os("OKAMI_PICTURES").map(PathBuf::from) else { return };
    let every = std::env::var("OKAMI_EVERY").ok().and_then(|e| e.parse().ok()).unwrap_or(30);
    let size = (1280, 720);
    let mut round = 0;
    let seen = move |game: &Headless| {
        if round % every == 0 {
            let path = folder.join(format!("third-person-{:05}.png", round / every));
            image::save_buffer(path, &game.pixels().unwrap(), size.0, size.1, image::ColorType::Rgba8).unwrap();
        }
        round += 1;
    };
    play_through(&mut Play::start("third-person-pictures-content", size, Box::new(seen)));
}
