//! The platformer is the same game however long its steps are: alone it steps
//! once per frame of the display, in multiplayer at the server's tick rate
//! (okami's docs/design/multiplayer.md §1). The same keys at the same times,
//! at several rates: the runner has to go the same way.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use okami_block::{Block, Io, Outbox, Ports};
use okami_core::{Key, KeyEvent, Modifiers, Timestamp};
use okami_ecs::{Entity, World, WorldTransform};
use okami_engine::input::KEY_INPUT;
use okami_examples::headless::{Headless, Pace};
use okami_sim::KinematicMotion;
use okami_visual::glam::Vec2;
use platformer::components::{Goal, Runner};
use platformer::run::Controls;

/// Steps a second: a slow display's, the server's, two fast displays'. Each
/// has a step ending at every [`MARK`].
const RATES: [u32; 4] = [36, 60, 144, 240];
/// Keys are pressed, and the runner looked at, every twelfth of a second.
const MARKS: u32 = 12;
/// The keys: at which mark, which, pressed or let go.
const KEYS: [(u32, Key, bool); 10] = [
    // A run, and to a stop.
    (0, Key::KeyD, true),
    (3, Key::KeyD, false),
    // As high as it jumps; then a hop, let go early.
    (6, Key::Space, true),
    (16, Key::Space, false),
    (18, Key::Space, true),
    (20, Key::Space, false),
    // Running jumps, there and back.
    (28, Key::KeyA, true),
    (29, Key::Space, true),
    (30, Key::KeyA, false),
    (31, Key::KeyD, true),
];
const LAST: u32 = 40;

type Pressed = Arc<Mutex<Vec<KeyEvent>>>;

/// Sends the keys the test presses, as the window would.
#[derive(Ports)]
struct Script {
    #[outbox(provides = KEY_INPUT)]
    keys: Outbox<KeyEvent>,
    pressed: Pressed,
}

#[okami_block::block]
impl Block for Script {
    fn process(&mut self, io: &Io) {
        for key in self.pressed.lock().unwrap().drain(..) {
            io.send(self.keys, key);
        }
    }
}

/// How the runner went: where its feet were at each mark, and the highest
/// they got in each jump.
struct Went {
    marks: Vec<Vec2>,
    highest: [f32; 2],
}

fn play(project: &Path, out: &Path, rate: u32) -> Went {
    let pressed = Pressed::default();
    let keys = pressed.clone();
    let game = move |game: &mut okami_sim::Game<'_>| {
        let keys = keys.clone();
        game.add("script", move || Script { keys: Outbox::default(), pressed: keys.clone() });
        platformer::game(game)
    };
    let pace = Pace::Rounds { step: 1.0 / f64::from(rate), deltas: 2 };
    let mut headless = Headless::start_at(project, game, (64, 36), out, pace).unwrap();

    fn runner(world: &World) -> Option<Entity> {
        world.storage::<Runner>()?.entities().first().copied()
    }
    let feet = |headless: &Headless| {
        let world = headless.sim().world();
        world.get::<WorldTransform>(runner(&world).unwrap()).unwrap().matrix().w_axis.truncate().truncate()
    };
    // Loaded, and standing still where it begins.
    let mut still = 0;
    for _ in 0..rate * 20 {
        headless.round().unwrap();
        let world = headless.sim().world();
        let made = world.storage::<Goal>().is_some_and(|goals| !goals.entities().is_empty());
        let standing = runner(&world).and_then(|r| world.get::<KinematicMotion>(r)).is_some_and(|m| m.grounded);
        still = if made && standing { still + 1 } else { 0 };
        if still > rate / 4 {
            break;
        }
    }
    assert!(still > rate / 4, "{rate}: never stood on the ground");

    let start = feet(&headless);
    let mut went = Went { marks: Vec::new(), highest: [0.0; 2] };
    let a_mark = rate / MARKS;
    // A key sent in one step reaches the runner in the next: sent one early,
    // so that it's there at its mark whatever the rate.
    let press = |step: u32| {
        for (_, key, on) in KEYS.into_iter().filter(|&(at, ..)| at * a_mark == step) {
            let event = KeyEvent { time: Timestamp::default(), key, pressed: on, repeat: false, modifiers: Modifiers::default() };
            pressed.lock().unwrap().push(event);
        }
    };
    let held = |headless: &Headless| {
        let world = headless.sim().world();
        world.get::<Controls>(runner(&world).unwrap()).is_some_and(|c| !c.held.is_empty())
    };
    press(0);
    headless.round().unwrap();
    assert!(!held(&headless), "{rate}: the first key came a step early");
    for step in 0..LAST * a_mark {
        press(step + 1);
        headless.round().unwrap();
        assert!(step > 0 || held(&headless), "{rate}: the first key came late");
        let at = feet(&headless) - start;
        let mark = (step + 1) / a_mark;
        if (6..18).contains(&mark) {
            went.highest[0] = went.highest[0].max(at.y);
        } else if (19..28).contains(&mark) {
            went.highest[1] = went.highest[1].max(at.y);
        }
        if (step + 1) % a_mark == 0 {
            went.marks.push(at);
        }
    }
    went
}

#[test]
fn the_runner_goes_the_same_way_at_any_rate() {
    // SAFETY: the only test here, and nothing else runs yet that could read
    // the environment.
    unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/platformer.scene.toml") };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rates-content");
    let went = RATES.map(|rate| play(&project, &out, rate));

    let finest = went.last().unwrap();
    for (rate, went) in RATES.iter().zip(&went) {
        // v² / 2g: as high as jump_speed and gravity say.
        let [jump, hop] = went.highest;
        assert!((jump - 144.0 / 68.0).abs() < 0.01, "{rate}: jumps {jump} high");
        assert!((hop - finest.highest[1]).abs() < 0.03 && hop < jump - 0.2, "{rate}: hops {hop} high");
        for (mark, (at, fine)) in went.marks.iter().zip(&finest.marks).enumerate() {
            // What a landing leaves: the body's skin, some of it.
            assert!(at.distance(*fine) < 0.03, "{rate} steps a second, mark {}: at {at}, not {fine}", mark + 1);
        }
    }
}
