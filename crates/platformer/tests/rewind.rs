//! The platformer gone back in time (okami's docs/design/multiplayer.md §2):
//! every ten steps the world is put back to what it was ten steps ago and the
//! same ten are played again. The keys are pressed once: the steps played again
//! get what the sim recorded (`okami_sim::PlayerInput`). Everything has to come out
//! the same, so whatever a block keeps outside the world shows up here.

use std::path::PathBuf;

use okami_core::Key;
use okami_ecs::{Component, Entity, Name, World, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_sim::brush::{BrushMade, PixelGrid};
use okami_sim::{KinematicBody, KinematicMotion, PLAYERS, PlayerChange, SceneTime};
use okami_visual::{Transform, glam::Vec3, sprite::SpriteDraw};
use okami_visual::InstanceValues;
use platformer::components::{Goal, Level, Runner};

/// How many steps are played again.
const BACK: u64 = 10;
/// The keys: at which step from the start, which, pressed or let go.
const KEYS: [(u64, Key, bool); 9] = [
    // Right, up to the bricks; a hop onto them, taking the coin; into the spikes.
    // (The first in the step after a snapshot.)
    (31, Key::KeyD, true),
    (73, Key::Space, true),
    (84, Key::Space, false),
    // The other way, off the level's edge.
    (201, Key::KeyD, false),
    (203, Key::KeyA, true),
    (245, Key::KeyA, false),
    // On the flag, jumping about.
    (402, Key::Space, true),
    (415, Key::Space, false),
    (421, Key::ArrowLeft, true),
];
/// When the runner is put over the flag, and the last step.
const TO_THE_FLAG: u64 = 390;
const LAST: u64 = 620;

/// Everything there is, an entity a line, in an order that isn't by their ids
/// (one made again has a new one).
fn all(world: &World) -> Vec<String> {
    // What's shared: the camera, each player's own, doesn't go back.
    let mut lines: Vec<String> = world.entities().filter(|&e| !world.is_local(e)).map(|e| line(world, e)).collect();
    // But the scene's clock does, on its root.
    lines.extend(world.storage::<SceneTime>().into_iter().flat_map(|times| times.iter()).map(|(_, time)| format!("{time:?}")));
    lines.sort();
    lines
}

fn line(world: &World, e: Entity) -> String {
    fn show<T: Component + std::fmt::Debug>(world: &World, e: Entity) -> String {
        world.get::<T>(e).map_or(String::new(), |v| format!(" {v:?}"))
    }
    let grid = world.get::<PixelGrid>(e).map(|g| g.cells.painted().map(|(c, id)| (c.to_array(), id)).collect::<Vec<_>>());
    [
        show::<Name>(world, e),
        world.get::<BrushMade>(e).map_or(String::new(), |m| format!(" {:?} {}", m.key, m.name)),
        show::<Transform>(world, e),
        show::<WorldTransform>(world, e),
        show::<KinematicBody>(world, e),
        show::<KinematicMotion>(world, e),
        show::<Runner>(world, e),
        show::<Level>(world, e),
        show::<InstanceValues>(world, e),
        world.get::<SpriteDraw>(e).map_or(String::new(), |s| format!(" {:?}", s.uv_rect)),
        grid.map_or(String::new(), |g| format!(" {g:?}")),
    ]
    .concat()
}

fn find<T: Component>(world: &World) -> Option<Entity> {
    world.storage::<T>()?.entities().first().copied()
}

fn runners(world: &World) -> impl Iterator<Item = &Runner> {
    world.storage::<Runner>().into_iter().flat_map(|all| all.iter()).map(|(_, runner)| runner)
}

fn level(world: &World) -> Level {
    find::<Level>(world).and_then(|e| world.get::<Level>(e).cloned()).unwrap_or_default()
}

#[test]
fn ten_steps_played_again_come_out_the_same() {
    // SAFETY: the only test here, and nothing else runs yet that could read
    // the environment.
    unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/platformer.scene.toml") };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rewind-content");
    let pace = Pace::Rounds { step: STEP, deltas: 2 };
    let mut headless = Headless::start_at(&project, platformer::game, platformer::controllers, (64, 36), &out, pace).unwrap();

    // Loading, however many steps that takes; the level's flag is its last thing.
    let step = |headless: &mut Headless| {
        headless.round().unwrap();
        headless.sim().world().frame().unwrap()
    };
    // Two players, both run by the keys (nobody's a client here), so into each other.
    headless.send(PLAYERS, PlayerChange::Joined(2)).unwrap();
    while step(&mut headless) < 20 {}
    assert!(find::<Goal>(&headless.sim().world()).is_some(), "loaded by step 20");

    // What happened, to know that the ten steps had something in them.
    let playing = runners(&headless.sim().world()).filter(|r| r.running.is_some()).count();
    assert_eq!(playing, 2, "the second player's runner");
    let (mut coins, mut restarts, mut won) = (0, 0, false);
    let mut snapshot = headless.sim().world().snapshot();
    let mut before = Vec::new();
    let mut frame = headless.sim().world().frame().unwrap();
    loop {
        for (_, key, pressed) in KEYS.into_iter().filter(|&(at, ..)| at == frame + 1) {
            headless.key(key, pressed);
        }
        frame = step(&mut headless);
        {
            let world = headless.sim().world();
            before.push(all(&world));
            restarts += u32::from(runners(&world).any(|r| r.restart));
            let level = level(&world);
            won |= level.won;
            coins = coins.max(level.taken.len());
        }
        if !frame.is_multiple_of(BACK) {
            continue;
        }

        headless.sim().world_mut().load_snapshot(&snapshot);
        for (i, before) in before.drain(..).enumerate() {
            let again = step(&mut headless);
            assert_eq!(again, frame - BACK + 1 + i as u64);
            let now = all(&headless.sim().world());
            for (was, is) in before.iter().zip(&now) {
                assert_eq!(is, was, "step {again}, played again from {}", frame - BACK);
            }
            assert_eq!(now.len(), before.len(), "step {again}: how many entities");
        }

        if frame == TO_THE_FLAG {
            let mut world = headless.sim().world_mut();
            let (runner, flag) = (find::<Runner>(&world).unwrap(), find::<Goal>(&world).unwrap());
            let over = world.get::<WorldTransform>(flag).unwrap().matrix().w_axis.truncate() + Vec3::Y;
            world.get_mut::<Transform>(runner).unwrap().translation = Vec3::new(over.x, over.y, 0.0);
        }
        if frame >= LAST {
            break;
        }
        snapshot = headless.sim().world().snapshot();
    }
    assert!(coins >= 1, "a coin was taken");
    assert!(restarts >= 3, "back to the start by spikes, by a fall and by winning: {restarts}");
    assert!(won, "the flag was reached");
    assert!(!level(&headless.sim().world()).won, "and the level began again");
}
