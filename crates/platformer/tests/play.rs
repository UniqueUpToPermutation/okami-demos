//! The platformer played in the scene editor's helper (▶), its keys sent
//! as the webview would: the runner stands on the ground (the grid's
//! merged colliders), runs into the bricks and stops, jumps onto them and
//! takes the coin there (its cell erased), and falling off the level takes
//! it back to the start. Every step is as long as the next, however slow the
//! machine: by the clock, long steps would have its jumps land elsewhere.

use std::{fs, path::{Path, PathBuf}, thread, time::Duration};

use okami_editor::Session;
use okami_protocol::scene::SceneCommand;
use okami_sim::voxel::PixelGrid;
use okami_visual::glam::{IVec2, Vec3};

fn key(session: &mut Session, key: &str, pressed: bool) {
    session.command(SceneCommand::Key { key: key.into(), pressed, repeat: false });
}

/// How long every step is, in seconds; each frame [`until`] draws is one.
const STEP: f32 = 0.01;

/// The project at `from` copied to `to`, its sim's steps all [`STEP`] long.
fn with_even_steps(from: &Path, to: &Path) {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
            let to = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &to);
            } else {
                fs::copy(entry.path(), to).unwrap();
            }
        }
    }
    let _ = fs::remove_dir_all(to); // another run's
    copy(&from.join("content"), &to.join("content"));
    fs::copy(from.join("okami.toml"), to.join("okami.toml")).unwrap();
    let config = fs::read_to_string(from.join("config/engine.toml")).unwrap();
    let sim = "[modules.sim]";
    assert_eq!(config.matches(sim).count(), 1);
    fs::create_dir_all(to.join("config")).unwrap();
    fs::write(to.join("config/engine.toml"), config.replace(sim, &format!("{sim}\nfixed_dt = {STEP}"))).unwrap();
}

/// Frames until `done` (at most `seconds`, as the game counts them); whether it came.
fn until(session: &mut Session, seconds: f32, mut done: impl FnMut(&Session) -> bool) -> bool {
    let frames = (seconds / STEP) as usize;
    for _ in 0..frames {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
        if done(session) {
            return true;
        }
    }
    false
}

/// The first player's.
fn first_runner(world: &okami_ecs::World) -> Option<okami_ecs::Entity> {
    let runners = world.storage::<platformer::components::Runner>()?.entities();
    runners.iter().copied().find(|&e| world.get::<okami_ecs::PlayedBy>(e).is_some_and(|p| p.player == 1))
}

fn feet(session: &Session) -> Vec3 {
    let world = session.world();
    let runner = first_runner(&world).expect("the runner");
    world.get::<okami_ecs::WorldTransform>(runner).unwrap().matrix().w_axis.truncate()
}

fn grounded(session: &Session) -> bool {
    let world = session.world();
    let runner = first_runner(&world).unwrap();
    world.get::<okami_sim::KinematicMotion>(runner).is_some_and(|m| m.grounded)
}

fn coin_at(session: &Session, cell: IVec2) -> bool {
    let world = session.world();
    let grid = world.entities().find_map(|e| world.get::<PixelGrid>(e).cloned()).expect("the grid");
    grid.kind_at(cell).is_some_and(|k| &**k == "coin")
}

#[test]
fn the_runner_runs_jumps_takes_a_coin_and_starts_again() {
    let project = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("play-project");
    with_even_steps(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), &project);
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
    // The runner's a prefab, placed once it has loaded.
    let placed = |s: &Session| s.world().storage::<platformer::components::Runner>().is_some_and(|r| !r.is_empty());
    assert!(until(&mut session, 5.0, placed), "a runner");
    // The project's collision layers: the runner is on `player`, which hits the
    // level and other players (config/engine.toml's matrix), and the ground's on `level`.
    {
        let world = session.world();
        let runner = first_runner(&world).unwrap();
        let collider = world.get::<okami_sim::Collider2D>(runner).unwrap().as_3d();
        assert_eq!(collider.layers.names().unwrap(), ["player"]);
        assert_eq!(collider.hits().names().unwrap(), ["level", "player"]);
    }
    // The other players' are off, but only when it's played: here they're edited.
    let off = |s: &Session| {
        let world = s.world();
        let runners = world.storage::<platformer::components::Runner>().unwrap().entities();
        runners.iter().filter(|&&e| world.is_disabled(e)).count()
    };
    assert_eq!(off(&session), 0);
    assert!(session.play(), "it plays");

    // On the ground: the top of the ground row, y = 2.
    assert!(until(&mut session, 3.0, grounded), "lands: {}", feet(&session));
    assert_eq!(off(&session), 3);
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
    assert!(until(&mut session, 5.0, |s| placed(s) && off(s) == 0), "edited again");
    session.stop();
}

