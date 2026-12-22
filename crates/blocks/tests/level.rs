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

/// In the scene editor, before anything plays, tiles are drawn in their
/// paint (`Tiles` runs in the editor too), and the frame shows it.
#[test]
fn the_editor_draws_tiles_in_their_paint() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("level-content-editor");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, blocks::game);
    let mut session = okami_editor::Session::start(&project, &registry, Some(&out), Some("scenes/level.scene.toml"))
        .expect("the helper starts");
    session.resize(320, 180);
    let text = std::fs::read_to_string(project.join("content/scenes/level.scene.toml")).unwrap();
    session.scene(&text).expect("the level loads");
    let painted = |session: &okami_editor::Session| {
        let world = session.world();
        let tiles: Vec<_> = world.entities().filter_map(|e| Some((world.get::<Tile>(e)?, world.get::<okami_visual::static_mesh::MeshDraw>(e)?))).collect();
        (tiles.len(), tiles.iter().filter(|(t, d)| d.color == t.paint.color()).count())
    };
    let mut image = None;
    for _ in 0..200 {
        thread::sleep(Duration::from_millis(10));
        image = Some(session.render().unwrap());
        let (tiles, drawn) = painted(&session);
        if tiles > 0 && tiles == drawn && painted(&session).0 == 38 {
            break;
        }
    }
    assert_eq!(painted(&session), (38, 38), "every tile drawn in its paint");
    // A goal's pulse under each goal tile, in its colour (none is met yet).
    for _ in 0..3 {
        session.render().unwrap();
    }
    {
        let world = session.world();
        let pulses: Vec<_> = world.entities().filter(|&e| world.get::<blocks::components::GoalPulse>(e).is_some()).collect();
        assert_eq!(pulses.len(), 4, "one per goal");
        for pulse in pulses {
            let tile = world.get::<okami_ecs::Parent>(pulse).expect("under its tile").get();
            let want = world.get::<Tile>(tile).and_then(|t| t.goal.paint()).expect("a goal tile's");
            let draw = world.get::<okami_visual::static_mesh::MeshDraw>(pulse).expect("drawn");
            assert_eq!(draw.color, want.color(), "in the goal's colour");
        }
    }
    if let Some(path) = std::env::var_os("LEVEL_EDITOR_PNG") {
        // To look at: the meshes loaded too.
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(20));
            image = Some(session.render().unwrap());
        }
        let image = image.expect("a frame");
        let png = image::RgbaImage::from_raw(image.width, image.height, image.pixels).expect("a whole image");
        png.save(path).expect("saved");
    }
    session.stop();
}
