//! More than one player (okami's docs/design/multiplayer.md): the scene's
//! players switched on as they join, and off as they leave; the keys here
//! running only this client's own; two runners meeting; a fall taking back only
//! the one who fell; one who joins when every runner's taken watching.

use std::path::PathBuf;

use okami_core::Key;
use okami_ecs::{Disabled, Entity, PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_sim::{BehaviourValue, KinematicMotion, PLAYERS, PlayerChange, ROLE, SIGNALS, SignalMail};
use okami_visual::{Transform, glam::Vec3};
use platformer::components::{Follow, Runner};
use platformer::signals::Signal;

/// Every runner there is, off or not, by its player's number.
fn runner(world: &World, number: u32) -> Entity {
    let players = world.storage::<PlayedBy>().expect("players");
    players.iter().find(|(e, p)| p.player == number && world.get::<Runner>(*e).is_some()).expect("the player's runner").0
}

fn feet(headless: &Headless, number: u32) -> Vec3 {
    let world = headless.sim().world();
    world.get::<WorldTransform>(runner(&world, number)).unwrap().matrix().w_axis.truncate()
}

fn steps(headless: &mut Headless, count: usize) {
    (0..count).for_each(|_| headless.round().unwrap());
}

/// Somebody's runner told to run, as their keys would.
fn run(headless: &Headless, number: u32, way: f32) {
    let to = runner(&headless.sim().world(), number);
    headless.send(SIGNALS, SignalMail::to(to, Signal::Run, BehaviourValue::Number(way), to)).unwrap();
}

fn put(headless: &Headless, number: u32, at: Vec3) {
    let mut world = headless.sim().world_mut();
    let runner = runner(&world, number);
    world.get_mut::<Transform>(runner).unwrap().translation = at;
}

#[test]
fn players_join_meet_fall_and_leave() {
    // SAFETY: the only test here, and nothing else runs yet that could read
    // the environment.
    unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/platformer.scene.toml") };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("players-content");
    let pace = Pace::Rounds { step: STEP, deltas: 2 };
    let mut headless = Headless::start_at(&project, platformer::game, platformer::controllers, (64, 36), &out, pace).unwrap();
    steps(&mut headless, 60);

    // Alone: the others are off. The keys reach the first.
    let off = |headless: &Headless| {
        let world = headless.sim().world();
        [1, 2, 3, 4].map(|n| world.get::<Disabled>(runner(&world, n)).is_some())
    };
    let moves = |headless: &Headless, n| {
        let world = headless.sim().world();
        world.get::<KinematicMotion>(runner(&world, n)).is_some()
    };
    assert_eq!(off(&headless), [false, true, true, true]);
    assert_eq!([1, 2, 3, 4].map(|n| moves(&headless, n)), [true, false, false, false], "off: no body moves it");
    let starts = [1, 2].map(|n| feet(&headless, n));
    // Through where the second stands.
    headless.key(Key::KeyD, true);
    steps(&mut headless, 40);
    headless.key(Key::KeyD, false);
    steps(&mut headless, 20);
    assert!(feet(&headless, 1).x > 3.4, "nobody's in the way: {}", feet(&headless, 1));
    put(&headless, 1, starts[0]);
    steps(&mut headless, 5);

    // The second joins, and this is their computer: the keys run theirs only.
    headless.send(PLAYERS, PlayerChange::Joined(2)).unwrap();
    headless.send(ROLE, Role::Client { player: 2 }).unwrap();
    steps(&mut headless, 20);
    assert_eq!(off(&headless), [false, false, true, true]);
    let before = [1, 2].map(|n| feet(&headless, n));
    headless.key(Key::KeyD, true);
    steps(&mut headless, 5);
    headless.key(Key::KeyD, false);
    steps(&mut headless, 20);
    assert!(feet(&headless, 2).x > before[1].x + 0.1, "{} from {}", feet(&headless, 2), before[1]);
    assert!(feet(&headless, 1).distance(before[0]) < 1e-3, "another's stays where it is");

    // Nor is it stepped here: it's as the host says, whatever this program would do.
    run(&headless, 1, 1.0);
    steps(&mut headless, 20);
    assert!(feet(&headless, 1).distance(before[0]) < 1e-3, "another's is the host's to run");

    // On the host's computer (the second's, say) everybody's is stepped.
    // The first runs into them: pushes, and never through.
    headless.send(ROLE, Role::Host { player: 2 }).unwrap();
    let before = feet(&headless, 2);
    run(&headless, 1, 1.0);
    let mut nearest = f32::INFINITY;
    for _ in 0..30 {
        steps(&mut headless, 1);
        nearest = nearest.min(feet(&headless, 2).x - feet(&headless, 1).x);
    }
    run(&headless, 1, 0.0);
    steps(&mut headless, 20);
    assert!(feet(&headless, 2).x > before.x + 0.1, "pushed: {} from {before}", feet(&headless, 2));
    assert!(nearest > 0.6, "a body's width apart: {nearest}");

    // Stood on: put above the second, the first lands on their head.
    let below = feet(&headless, 2);
    put(&headless, 1, below + Vec3::Y * 1.3);
    let mut lowest = f32::INFINITY;
    for _ in 0..10 {
        steps(&mut headless, 1);
        lowest = lowest.min(feet(&headless, 1).y - feet(&headless, 2).y);
    }
    assert!(lowest > 0.95, "on their head: {lowest}");

    // The camera is on this program's own.
    let camera = |headless: &Headless| {
        let world = headless.sim().world();
        let (camera, follow) = world.storage::<Follow>().unwrap().iter().next().unwrap();
        world.get::<Transform>(camera).unwrap().translation.x - follow.offset[0]
    };
    // The first falls: back to its start. The second stays.
    put(&headless, 1, Vec3::new(-6.0, 0.0, 0.0));
    let stays = feet(&headless, 2);
    steps(&mut headless, 90);
    assert!(feet(&headless, 1).distance(starts[0]) < 0.1, "back at the start: {}", feet(&headless, 1));
    assert!((feet(&headless, 2).x - stays.x).abs() < 0.05, "nobody else is: {} from {stays}", feet(&headless, 2));
    assert!((camera(&headless) - feet(&headless, 2).x).abs() < 0.1, "the camera on the second: {}", camera(&headless));

    // A fifth player has no runner: they watch, and their keys do nothing.
    headless.send(PLAYERS, PlayerChange::Joined(5)).unwrap();
    headless.send(ROLE, Role::Client { player: 5 }).unwrap();
    steps(&mut headless, 5);
    let before = [1, 2].map(|n| feet(&headless, n));
    headless.key(Key::KeyD, true);
    steps(&mut headless, 90);
    headless.key(Key::KeyD, false);
    for (n, before) in [1, 2].into_iter().zip(before) {
        assert!(feet(&headless, n).distance(before) < 1e-3, "player {n} isn't theirs");
    }
    assert!((camera(&headless) - feet(&headless, 1).x).abs() < 0.1, "watching the first: {}", camera(&headless));

    // The second leaves: gone from the way.
    headless.send(PLAYERS, PlayerChange::Left(2)).unwrap();
    headless.send(ROLE, Role::Host { player: 1 }).unwrap();
    steps(&mut headless, 5);
    assert_eq!(off(&headless), [false, true, true, true]);
    let before = feet(&headless, 2);
    run(&headless, 1, 1.0);
    steps(&mut headless, 60);
    assert_eq!(feet(&headless, 2), before, "nothing pushes it");
    assert!(feet(&headless, 1).x > 3.4, "nobody's in the way: {}", feet(&headless, 1));
}
