//! The level (content/scenes/level.scene.toml) played in the scene
//! editor's helper: its voxel grid makes the blocks and their tiles, and
//! the overrides give tiles their paint and goals.

use std::{path::PathBuf, thread, time::Duration};

use blocks::{
    components::{Block, Goal, Paint, Tile, TileFace},
    grid::{BlockFace, Face},
};
use okami_ecs::WorldTransform;

#[test]
fn the_levels_grid_makes_its_blocks_and_tiles_painted_as_the_overrides_say() {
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
    let blocks = world.entities().filter(|&e| world.get::<Block>(e).is_some()).count();
    assert_eq!(blocks, 11, "the grid's eleven blocks, each once");
    let tile = |x: i32, y: i32, z: i32, face: Face| {
        let at = BlockFace { block: okami_visual::glam::IVec3::new(x, y, z), face };
        let found = world.entities().find(|&e| {
            let (Some(f), Some(w)) = (world.get::<TileFace>(e), world.get::<WorldTransform>(e)) else { return false };
            f.at(w) == at
        });
        *world.get::<Tile>(found.unwrap_or_else(|| panic!("no tile at {at:?}"))).unwrap()
    };
    assert_eq!(tile(-1, 0, 1, Face::PosY).paint, Paint::Blue, "an override's own Tile");
    assert_eq!(tile(1, 0, 1, Face::PosX).paint, Paint::Green);
    assert_eq!(tile(1, 2, -1, Face::PosY).goal, Goal::Blue);
    assert_eq!(tile(0, 0, 0, Face::NegY).goal, Goal::Blue, "underneath");
    assert_eq!(tile(1, 1, -1, Face::PosX), Tile::default(), "a plain face");
    let painted: Vec<Paint> = world.entities().filter_map(|e| world.get::<Tile>(e)).map(|t| t.paint).collect();
    assert_eq!(tiles, painted.len());
    assert_eq!(tiles, 38, "every open face: the level as it was");
    assert_eq!(painted.iter().filter(|&&p| p == Paint::Blue).count(), 1, "the blue source tile");
    assert_eq!(painted.iter().filter(|&&p| p == Paint::Green).count(), 1, "the green source tile");
    let goals = world.entities().filter_map(|e| world.get::<Tile>(e)).filter(|t| t.goal != Goal::None).count();
    assert_eq!(goals, 4);
    drop(world);
    session.stop_play();
    session.stop();
}
