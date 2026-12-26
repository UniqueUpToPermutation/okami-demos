//! The level gone back in time (okami's docs/design/multiplayer.md §4): the
//! controller and the camera are the player's own (unmarked), what it plays is
//! `Server`, predicted. A click is turned into `move` once, by the controller; the steps
//! played again get that `move`, whatever the mouse and the camera do since.

use std::path::PathBuf;

use blocks::components::{PlayerState, Tile};
use okami_core::{InputEvent, Key, Modifiers, MouseButton, PointerEvent, PointerEventKind, Timestamp};
use okami_ecs::{Entity, World, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_visual::{Camera, glam::IVec3};

fn mouse(headless: &Headless, kind: PointerEventKind) {
    let (time, modifiers) = (Timestamp::from_secs_f64(0.0), Modifiers::NONE);
    headless.input(InputEvent::Pointer(PointerEvent { time, kind, modifiers }));
}

fn click(headless: &Headless, x: f32, y: f32) {
    mouse(headless, PointerEventKind::Moved { x, y });
    mouse(headless, PointerEventKind::Button { button: MouseButton::Left, pressed: true });
}

fn the<T: okami_ecs::Component>(world: &World) -> Entity {
    world.storage::<T>().expect("there's one").entities()[0]
}

fn cell(headless: &Headless) -> IVec3 {
    let world = headless.sim().world();
    world.get::<PlayerState>(the::<PlayerState>(&world)).unwrap().cell
}

/// Where the camera is.
fn camera(headless: &Headless) -> String {
    let world = headless.sim().world();
    format!("{:?}", world.get::<WorldTransform>(the::<Camera>(&world)))
}

/// Everything that's shared, an entity a line.
fn shared(headless: &Headless) -> Vec<String> {
    let world = headless.sim().world();
    let line = |e| {
        let (at, tile, state) = (world.get::<WorldTransform>(e), world.get::<Tile>(e), world.get::<PlayerState>(e));
        format!("{at:?} {tile:?} {state:?}")
    };
    let mut lines: Vec<String> = world.entities().filter(|&e| !world.is_local(e)).map(line).collect();
    lines.sort();
    lines
}

#[test]
fn a_click_played_again_goes_where_it_went() {
    // SAFETY: the only test here, and nothing else runs yet that could read
    // the environment.
    unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/level.scene.toml") };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rewind-content");
    let pace = Pace::Rounds { step: STEP, deltas: 2 };
    let mut headless = Headless::start_at(&project, blocks::game, |_| {}, (320, 180), &out, pace).unwrap();
    let frames = |headless: &mut Headless, n: usize| (0..n).for_each(|_| headless.round().unwrap());
    frames(&mut headless, 60);
    let start = cell(&headless);

    let snapshot = headless.sim().world().snapshot();
    let still = camera(&headless);
    let mut before = Vec::new();
    click(&headless, 118.0, 104.0);
    for step in 0..90 {
        if step == 5 {
            // The camera turns: under the mouse there's something else now.
            headless.key(Key::KeyD, true);
        }
        frames(&mut headless, 1);
        before.push(shared(&headless));
    }
    let there = cell(&headless);
    assert_ne!(there, start, "the click sent it somewhere");
    let turned = camera(&headless);
    assert_ne!(turned, still);

    headless.sim().world_mut().load_snapshot(&snapshot);
    assert_eq!((cell(&headless), camera(&headless)), (start, turned.clone()), "the player goes back, the camera doesn't");
    // Another click meanwhile: it waits for the next new step.
    click(&headless, 160.0, 60.0);
    for (step, before) in before.iter().enumerate() {
        frames(&mut headless, 1);
        assert_eq!(&shared(&headless), before, "step {step} again");
        assert_eq!(camera(&headless), turned, "step {step} again");
    }
    assert_eq!(cell(&headless), there);
}
