//! A dump of the played maze (the scene editor's dump button): flat, its
//! walls written and its `VoxelGrid` left out, and it loads again.

use std::{path::PathBuf, thread, time::Duration};

#[test]
fn the_played_maze_dumps_and_loads_again() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dump-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, maze::game);
    let mut session = okami_editor::Session::start(&project, &registry, Some(&out), Some("scenes/maze.scene.toml"))
        .expect("the helper starts");
    session.resize(320, 180);
    let text = std::fs::read_to_string(project.join("content/scenes/maze.scene.toml")).unwrap();
    session.scene(&text).expect("the maze loads");
    assert!(session.play(), "it plays");
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
    }
    let dump = session.dump().expect("a dump");
    let file: toml::Table = toml::from_str(&dump).unwrap_or_else(|err| panic!("TOML: {err}\n{dump}"));
    let entities: Vec<&toml::Table> = file["entity"].as_array().unwrap().iter().map(|e| e.as_table().unwrap()).collect();
    assert!(entities.iter().all(|e| !e.contains_key("VoxelGrid")), "the grid, whose walls are written, left out");
    let walls = entities.iter().filter(|e| e.contains_key("Collider") && e.contains_key("MeshDraw")).count();
    assert!(walls > 20, "the maze's blocks (runs merged into boxes): {walls}");
    assert!(entities.iter().any(|e| e.contains_key("Walker")), "the player");
    session.stop_play();
    assert_eq!(session.scene(&dump), Ok(entities.len()), "it loads again");
    session.stop();
}
