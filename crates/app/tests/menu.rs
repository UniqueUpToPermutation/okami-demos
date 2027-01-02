//! The menu (content/scenes/menu.scene.toml, all behaviours), in the whole
//! project without a window, its keys and clicks sent as the window's: into
//! each demo and back, nothing of the one left staying behind.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use okami_core::{InputEvent, Key, Modifiers, MouseButton, PointerEvent, PointerEventKind, Timestamp};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_visual::{Camera, ParticleEmitter, RenderSceneGlobals, sprite::SpriteDraw, static_mesh::MeshDraw, terrain::Terrain};

/// What the test's hand does.
#[derive(Clone, Copy, Debug)]
enum Input {
    Key(Key),
    /// The mouse there, in pixels.
    Move(f32, f32),
    Click,
}
use Input::{Click, Move};

const SIZE: (u32, u32) = (320, 180);

/// `input`, as the window would say it.
fn give(engine: &Headless, input: Input) {
    let (time, modifiers) = (Timestamp::from_secs_f64(0.0), Modifiers::NONE);
    let pointer = |kind| engine.input(InputEvent::Pointer(PointerEvent { time, kind, modifiers }));
    match input {
        Input::Key(key) => {
            for pressed in [true, false] {
                engine.key(key, pressed);
            }
        }
        Move(x, y) => pointer(PointerEventKind::Moved { x, y }),
        Click => {
            for pressed in [true, false] {
                pointer(PointerEventKind::Button { button: MouseButton::Left, pressed });
            }
        }
    }
}

struct Tour {
    engine: Headless,
}

impl Tour {
    /// A click there, in the scene that's on, and time for what it does to be seen.
    fn click(&mut self, x: f32, y: f32) {
        for input in [Move(x, y), Click] {
            give(&self.engine, input);
            self.engine.round().unwrap();
        }
        (0..60).for_each(|_| self.engine.round().unwrap());
    }

    fn keys_only(&mut self, keys: &[Key]) {
        for &key in keys {
            give(&self.engine, Input::Key(key));
            (0..30).for_each(|_| self.engine.round().unwrap());
        }
    }
}

/// What's drawn: cameras, scenes, meshes and sprites.
type Drawn = (usize, usize, usize, usize);

impl Tour {
    /// [`go`](Self::go), pressing `keys`.
    fn keys(&mut self, keys: &[Key]) -> Drawn {
        self.go(&keys.iter().map(|&k| Input::Key(k)).collect::<Vec<_>>())
    }

    /// Do `inputs` (none: nothing), one a step, then run until the scene drawn is
    /// another, or again from its start, and a while more: all of it made.
    fn go(&mut self, inputs: &[Input]) -> Drawn {
        let mut last = self.engine.time().unwrap_or(f64::INFINITY);
        let mut todo = inputs.iter();
        let started = (0..3000).any(|_| {
            if let Some(&input) = todo.next() {
                give(&self.engine, input);
            }
            self.engine.round().unwrap();
            let now = self.engine.time();
            let started = now.is_some_and(|t| t < last);
            last = now.unwrap_or(last);
            started
        });
        assert!(started, "no other scene after {inputs:?}");
        for _ in 0..120 {
            self.engine.round().unwrap();
        }
        let world = self.engine.scene().world();
        (
            world.storage::<Camera>().map_or(0, |s| s.len()),
            world.storage::<RenderSceneGlobals>().map_or(0, |s| s.len()),
            world.storage::<MeshDraw>().map_or(0, |s| s.len()),
            world.storage::<SpriteDraw>().map_or(0, |s| s.len()),
        )
    }
}

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn every_demo_starts_from_the_menu_and_esc_comes_back() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("menu-content");
    let pace = Pace::Rounds { step: STEP, deltas: 2 };
    let engine = Headless::start_at(&project(), app::game, app::controllers, SIZE, &out, pace).expect("the project starts");
    let mut tour = Tour { engine };
    const BACK: &[Key] = &[Key::Escape];

    let menu = tour.go(&[]);
    assert_eq!(menu, (1, 1, 0, 22), "eight cards, a frame and a picture each, the switch's two sides, and four players");
    // All of it is drawn: a material that didn't build leaves the picture empty.
    let pixels = tour.engine.pixels().unwrap();
    let colours: std::collections::HashSet<_> = pixels.chunks(4).collect();
    assert!(colours.len() > 100, "the menu's picture has {} colours", colours.len());

    // Blocks, chosen to begin with.
    let blocks = tour.keys(&[Key::Enter]);
    assert!(blocks.0 == 1 && blocks.2 > 30, "the blocks and their tiles: {blocks:?}");
    assert_eq!(tour.keys(BACK), menu);

    let platformer = tour.keys(&[Key::ArrowRight, Key::Enter]);
    assert!(platformer.0 == 1 && platformer.2 == 0 && platformer.3 > 20, "tiles: {platformer:?}");
    assert_eq!(tour.keys(BACK), menu);

    // The other way: round the end, to the last, and the one before it.
    let third_person = tour.keys(&[Key::ArrowLeft, Key::Enter]);
    assert!(third_person.0 == 4 && third_person.2 > 60 && third_person.3 == 0, "a camera a player, the ruins, crystals and pines: {third_person:?}");
    assert_eq!(tour.keys(BACK), menu);
    let terrain = tour.keys(&[Key::ArrowLeft, Key::ArrowLeft, Key::Enter]);
    assert!(terrain.2 > 20 && terrain.3 == 0, "the stones and boulders: {terrain:?}");
    assert_eq!(tour.engine.scene().world().storage::<Terrain>().map_or(0, |s| s.len()), 1);
    assert_eq!(tour.keys(BACK), menu);
    let first_person = tour.keys(&[Key::ArrowLeft, Key::ArrowLeft, Key::ArrowLeft, Key::Enter]);
    assert!(first_person.2 >= 3 && first_person.3 == 0, "the course: {first_person:?}");
    assert_eq!(tour.keys(BACK), menu);
    let particles = tour.keys(&[[Key::ArrowLeft; 4].as_slice(), &[Key::Enter]].concat());
    assert!(particles.0 == 1 && particles.2 > 5 && particles.3 == 0, "the camp: {particles:?}");
    let emitters = tour.engine.scene().world().storage::<ParticleEmitter>().map_or(0, |s| s.len());
    assert_eq!(emitters, 7, "two fires of two, the smoke, the fountain and the wisp");
    assert_eq!(tour.keys(BACK), menu);
    let csg = tour.keys(&[[Key::ArrowLeft; 5].as_slice(), &[Key::Enter]].concat());
    assert!(csg.0 == 1 && csg.2 > 3 && csg.3 == 0, "the room: {csg:?}");
    assert_eq!(tour.keys(BACK), menu);

    // Round and round, to the maze.
    let round = [[Key::ArrowRight; 10].as_slice(), &[Key::Enter]].concat();
    let maze = tour.keys(&round);
    assert!(maze.0 == 1 && maze.2 > 10 && maze.3 == 0 && maze != csg, "the maze: {maze:?}");
    assert_eq!(tour.keys(BACK), menu);

    // The mouse: a click on none; on the card at the right, which is chosen by it, and once
    // it's there on it again; then an arrow, and Enter.
    tour.click(3.0, 3.0);
    tour.click(290.0, 75.0);
    assert_eq!(tour.go(&[Move(160.0, 75.0), Click]), platformer);
    assert_eq!(tour.keys(BACK), menu);
    tour.click(82.0, 65.0);
    assert_eq!(tour.keys(&[Key::Enter]), third_person);
    assert_eq!(tour.keys(BACK), menu);

    // Again: as it was the first time. Nobody here can play with others: the switch does nothing.
    tour.keys_only(&[Key::Tab]);
    assert_eq!(tour.keys(&[Key::Enter]), blocks);
}

/// Every card names a scene that's there, each once; every scene has a card
/// and Esc.
#[test]
fn every_scene_has_a_card() {
    let scenes = project().join("content/scenes");
    let text = std::fs::read_to_string(scenes.join("menu.scene.toml")).unwrap();
    let file: toml::Table = text.parse().unwrap();
    let mut cards = BTreeSet::new();
    for entity in file["entity"].as_array().unwrap() {
        if let Some(card) = entity.get("Card") {
            assert!(cards.insert(card["scene"].as_str().unwrap().to_owned()), "twice: {card}");
        }
    }
    let files = std::fs::read_dir(&scenes).unwrap().map(|e| format!("scenes/{}", e.unwrap().file_name().display()));
    let all: BTreeSet<String> = files.filter(|f| f.ends_with(".scene.toml") && f != "scenes/menu.scene.toml").collect();
    assert_eq!(cards, all);
    for scene in all {
        let text = std::fs::read_to_string(project().join("content").join(&scene)).unwrap();
        assert!(text.contains("prefabs/back_to_menu.prefab.toml"), "{scene}: no way back to the menu");
    }
}
