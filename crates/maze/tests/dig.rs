//! The maze changed while it's played (crates/maze/src/dig.rs): G builds a
//! wall in the cell the character faces, F digs it out again. Through
//! okami's run-time voxel edits: the grid changes, and the chunk generator
//! builds the maze's solid boxes again around the cell, at once.

use std::{path::PathBuf, thread, time::Duration};

use okami_editor::Session;
use okami_protocol::scene::SceneCommand;
use okami_sim::brush::{PaintedVoxels, VoxelGrid};
use okami_visual::glam::{IVec3, Vec3};

/// A key pressed and let go, with frames (each a step of the play) after.
fn press(session: &mut Session, key: &str) {
    for pressed in [true, false] {
        session.command(SceneCommand::Key { key: key.into(), pressed, repeat: false });
        frames(session, 2);
    }
    frames(session, 6);
}

fn frames(session: &mut Session, n: usize) {
    for _ in 0..n {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
    }
}

/// The maze's grid as played, and where it sits.
fn grid(session: &Session) -> (PaintedVoxels, okami_ecs::WorldTransform) {
    let entity = session.all::<VoxelGrid>()[0];
    let world = session.world();
    (PaintedVoxels::of(&world, entity).unwrap(), *world.get::<okami_ecs::WorldTransform>(entity).unwrap())
}

/// Whether a solid box (a collider the maze's generator made) covers `point`.
fn solid_at(session: &Session, point: Vec3) -> bool {
    let colliders = session.all::<okami_sim::Collider>();
    let world = session.world();
    colliders.into_iter().any(|e| {
        world.get::<okami_sim::KinematicBody>(e).is_none()
            && world.get::<okami_ecs::WorldTransform>(e).is_some_and(|w| {
                let local = w.matrix().inverse().transform_point3(point);
                local.abs().max_element() < 0.5
            })
    })
}

#[test]
fn g_builds_a_wall_where_the_character_faces_and_f_digs_it_out() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dig-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, maze::game);
    maze::controllers(&mut registry);
    let mut session = Session::start(&project, &registry, Some(&out), Some("scenes/maze.scene.toml")).expect("the helper starts");
    session.resize(320, 180);
    // Every brush type has an icon in the palette, from one atlas that's there.
    let icons: Vec<&str> = session.voxel_icons.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(icons.len(), 7, "{icons:?}");
    assert!(session.voxel_icons.iter().all(|i| i.image == "icons/maze.png" && i.part.is_some()));
    assert!(project.join("content/icons/maze.png").is_file());
    let text = std::fs::read_to_string(project.join("content/scenes/maze.scene.toml")).unwrap();
    session.scene(&text).expect("the maze loads");
    assert!(session.play(), "it plays");
    frames(&mut session, 20);

    // The character faces −z at the start (it hasn't turned): the cell
    // beside its own that way.
    let feet = {
        let walkers = session.all::<maze::components::Walker>();
        let world = session.world();
        // (The other players' are off: nobody else has joined.)
        let player = walkers.into_iter().find(|&e| !world.is_disabled(e)).expect("the player");
        world.get::<okami_ecs::WorldTransform>(player).unwrap().matrix().w_axis.truncate()
    };
    let (before, placed) = grid(&session);
    let local = placed.matrix().inverse().transform_point3(feet + Vec3::Y * 0.3) / before.cell;
    let target = maze::dig::faced(local.floor().as_ivec3(), Vec3::NEG_Z);
    let middle = placed.matrix().transform_point3(before.centre(target));
    // Clear it first if the maze has something there (dug out: F).
    if before.kind_at(target).is_some() {
        assert!(before.kind_at(target).is_some_and(|k| maze::dig::DIGGABLE.contains(&&**k)), "{:?}", before.kind_at(target));
        press(&mut session, "KeyF");
        assert_eq!(grid(&session).0.kind_at(target), None, "dug out");
    }
    assert!(!solid_at(&session, middle), "nothing solid in the cell faced at {target}");

    // G: a wall, in the grid and as a solid box made again around it.
    press(&mut session, "KeyG");
    assert_eq!(grid(&session).0.kind_at(target).map(|k| k.to_string()), Some("wall".into()), "built");
    assert!(solid_at(&session, middle), "the new wall is solid at {target}");
    // Again: nothing (the cell's taken); the grid's other cells as they were.
    press(&mut session, "KeyG");
    let built = grid(&session).0;
    let others = |g: &VoxelGrid| g.cells.painted().filter(|(c, _)| *c != target).collect::<Vec<(IVec3, u32)>>();
    assert_eq!(others(&built), others(&before), "only the cell faced changed");

    // F: dug out again, the box gone.
    press(&mut session, "KeyF");
    assert_eq!(grid(&session).0.kind_at(target), None, "dug out");
    assert!(!solid_at(&session, middle), "the gap is clear");
    session.stop_play();
    session.stop();
}
