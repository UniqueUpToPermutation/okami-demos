//! The platformer played in the scene editor's helper (▶), its keys sent
//! as the webview would: the runner stands on the ground (the grid's
//! merged colliders), runs into the bricks and stops, jumps onto them and
//! takes the coin there (its cell erased), and falling off the level takes
//! it back to the start.

use std::{path::PathBuf, thread, time::Duration};

use okami_editor::Session;
use okami_protocol::scene::SceneCommand;
use okami_sim::voxel::PixelGrid;
use okami_visual::glam::{IVec2, Vec3};

fn key(session: &mut Session, key: &str, pressed: bool) {
    session.command(SceneCommand::Key { key: key.into(), pressed, repeat: false });
}

/// Frames until `done` (at most `seconds`); whether it came.
fn until(session: &mut Session, seconds: f32, mut done: impl FnMut(&Session) -> bool) -> bool {
    let frames = (seconds * 100.0) as usize;
    for _ in 0..frames {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
        if done(session) {
            return true;
        }
    }
    false
}

fn feet(session: &Session) -> Vec3 {
    let world = session.world();
    let runner = world.entities().find(|&e| world.get::<platformer::components::Runner>(e).is_some()).expect("the runner");
    world.get::<okami_ecs::WorldTransform>(runner).unwrap().matrix().w_axis.truncate()
}

fn grounded(session: &Session) -> bool {
    let world = session.world();
    let runner = world.entities().find(|&e| world.get::<platformer::components::Runner>(e).is_some()).unwrap();
    world.get::<okami_sim::KinematicMotion>(runner).is_some_and(|m| m.grounded)
}

fn coin_at(session: &Session, cell: IVec2) -> bool {
    let world = session.world();
    let grid = world.entities().find_map(|e| world.get::<PixelGrid>(e).cloned()).expect("the grid");
    grid.kind_at(cell).is_some_and(|k| &**k == "coin")
}

#[test]
fn the_runner_runs_jumps_takes_a_coin_and_starts_again() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("play-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, platformer::game);
    platformer::controllers(&mut registry);
    let mut session =
        Session::start(&project, &registry, Some(&out), Some("scenes/platformer.scene.toml")).expect("the helper starts");
    session.resize(320, 180);
    let text = std::fs::read_to_string(project.join("content/scenes/platformer.scene.toml")).unwrap();
    session.scene(&text).expect("the scene loads");
    // The project's collision layers: the runner is on `player`, which
    // hits the level (config/engine.toml's matrix), and the ground's on `level`.
    {
        let world = session.world();
        let runner = world.entities().find(|&e| world.get::<platformer::components::Runner>(e).is_some()).unwrap();
        let collider = world.get::<okami_sim::Collider2D>(runner).unwrap().as_3d();
        assert_eq!(collider.layers.names().unwrap(), ["player"]);
        assert_eq!(collider.hits().names().unwrap(), ["level"]);
    }
    assert!(session.play(), "it plays");

    // On the ground: the top of the ground row, y = 2.
    assert!(until(&mut session, 3.0, grounded), "lands: {}", feet(&session));
    let start = feet(&session);
    assert!((start.y - 2.0).abs() < 0.1 && (start.x - 1.5).abs() < 0.1, "on the ground where it began: {start}");

    // Right: up to the bricks (x 4 to 7, a row high), and stopped there.
    key(&mut session, "KeyD", true);
    assert!(until(&mut session, 3.0, |s| feet(s).x > 3.4), "runs: {}", feet(&session));
    until(&mut session, 0.4, |_| false);
    let at_wall = feet(&session);
    assert!(at_wall.x < 3.7 && (at_wall.y - 2.0).abs() < 0.1 && at_wall.z.abs() < 1e-3, "stopped by the bricks: {at_wall}");

    // A jump onto them: the coin over them (cell 5, 3) taken.
    assert!(coin_at(&session, IVec2::new(5, 3)));
    // A short hop: let go once above the bricks (the jump cut), or it
    // sails over the coin.
    key(&mut session, "Space", true);
    let mut highest = at_wall.y;
    until(&mut session, 1.0, |s| {
        highest = highest.max(feet(s).y);
        highest > 3.1
    });
    key(&mut session, "Space", false);
    let taken = until(&mut session, 3.0, |s| {
        highest = highest.max(feet(s).y);
        !coin_at(s, IVec2::new(5, 3))
    });
    key(&mut session, "KeyD", false);
    assert!(highest > 3.0, "jumped onto the bricks: {highest}");
    assert!(taken, "the coin taken: {}", feet(&session));

    // Left, off the level's edge: back to the start.
    key(&mut session, "KeyA", true);
    assert!(until(&mut session, 4.0, |s| feet(s).y < 0.0), "falls off: {}", feet(&session));
    key(&mut session, "KeyA", false);
    assert!(until(&mut session, 4.0, |s| feet(s).distance(start) < 0.2 && grounded(s)), "back at the start: {}", feet(&session));
    assert!(!coin_at(&session, IVec2::new(5, 3)), "the coin stays taken");

    session.stop_play();
    session.stop();
}

