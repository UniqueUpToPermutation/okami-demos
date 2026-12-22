//! The level (content/scenes/level.scene.toml) played in the scene
//! editor's helper: its voxel grid makes the blocks, the overrides give
//! theirs paint and goals, and the level lays its tiles painted.

use std::{path::PathBuf, thread, time::Duration};

use blocks::components::{Block, Paint, Tile};
use okami_ecs::WorldTransform;

#[test]
fn the_levels_grid_makes_its_blocks_painted_as_the_overrides_say() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("level-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, blocks::game);
    let mut session = okami_editor::Session::start(&project, &registry, Some(&out), Some("scenes/level.scene.toml"))
        .expect("the helper starts");
    session.resize(320, 180);
    let text = std::fs::read_to_string(project.join("content/scenes/level.scene.toml")).unwrap();
    session.scene(&text).expect("the level loads");
    assert!(session.play(), "it plays");
    let mut tiles = 0;
    for _ in 0..200 {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
        tiles = session.world().entities().filter(|&e| session.world().get::<Tile>(e).is_some()).count();
        if tiles > 0 {
            break;
        }
    }
    let world = session.world();
    let blocks: Vec<_> = world.entities().filter_map(|e| Some((e, *world.get::<Block>(e)?, world.get::<WorldTransform>(e)?))).collect();
    assert_eq!(blocks.len(), 11, "the grid's eleven blocks, each once");
    let at = |x: i32, y: i32, z: i32| {
        let found = blocks.iter().find(|(_, _, w)| blocks::level::cell_of(w) == okami_visual::glam::IVec3::new(x, y, z));
        found.unwrap_or_else(|| panic!("no block at {x} {y} {z}")).1
    };
    assert_eq!(at(-1, 0, 1).top, Paint::Blue, "an override's own Block");
    assert_eq!(at(1, 0, 1).right, Paint::Green);
    assert_eq!(at(1, 1, -1), Block::default(), "a plain block");
    let painted: Vec<Paint> = world.entities().filter_map(|e| world.get::<Tile>(e)).map(|t| t.paint).collect();
    assert_eq!(tiles, painted.len());
    assert_eq!(painted.iter().filter(|&&p| p == Paint::Blue).count(), 1, "the blue source tile");
    assert_eq!(painted.iter().filter(|&&p| p == Paint::Green).count(), 1, "the green source tile");
    drop(world);
    session.stop_play();
    session.stop();
}
