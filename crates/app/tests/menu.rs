//! The menu (content/scenes/menu.scene.toml, all behaviours), in the whole
//! project without a window, its keys and clicks sent as the window's: into
//! each demo and back, nothing of the one left staying behind.

use std::{
    collections::{BTreeSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use okami_block::{Block, Io, Outbox, Ports};
use okami_core::{
    Key, KeyEvent, Modifiers, MouseButton, PointerEvent, PointerEventKind, Timestamp, WindowEvent, WindowEventKind,
};
use okami_engine::input::{KEY_INPUT, POINTER_INPUT, WINDOW_INPUT};
use okami_examples::headless::Headless;
use okami_visual::{Camera, RenderSceneGlobals, sprite::SpriteDraw, static_mesh::MeshDraw};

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

/// The window's input (there's no window here): what the test does, one a
/// step.
#[derive(Ports)]
struct Hand {
    todo: Arc<Mutex<VecDeque<Input>>>,
    sized: bool,
    #[outbox(provides = KEY_INPUT)]
    keys: Outbox<KeyEvent>,
    #[outbox(provides = POINTER_INPUT)]
    pointer: Outbox<PointerEvent>,
    #[outbox(provides = WINDOW_INPUT)]
    window: Outbox<WindowEvent>,
}

#[okami_block::block]
impl Block for Hand {
    fn process(&mut self, io: &Io) {
        let (time, modifiers) = (Timestamp::from_secs_f64(0.0), Modifiers::NONE);
        if !std::mem::replace(&mut self.sized, true) {
            io.send(self.window, WindowEvent { time, kind: WindowEventKind::Resized { width: SIZE.0, height: SIZE.1 } });
        }
        let pointer = |kind| io.send(self.pointer, PointerEvent { time, kind, modifiers });
        match self.todo.lock().unwrap().pop_front() {
            Some(Input::Key(key)) => {
                for pressed in [true, false] {
                    io.send(self.keys, KeyEvent { time, key, pressed, repeat: false, modifiers });
                }
            }
            Some(Move(x, y)) => pointer(PointerEventKind::Moved { x, y }),
            Some(Click) => {
                for pressed in [true, false] {
                    pointer(PointerEventKind::Button { button: MouseButton::Left, pressed });
                }
            }
            None => {}
        }
    }
}

struct Tour {
    engine: Headless,
    todo: Arc<Mutex<VecDeque<Input>>>,
}

/// What's drawn: cameras, scenes, meshes and sprites.
type Drawn = (usize, usize, usize, usize);

impl Tour {
    /// [`go`](Self::go), pressing `keys`.
    fn keys(&mut self, keys: &[Key]) -> Drawn {
        self.go(&keys.iter().map(|&k| Input::Key(k)).collect::<Vec<_>>())
    }

    /// Do `inputs` (none: nothing), then run until the scene drawn is
    /// another, or again from its start, and a while more: all of it made.
    fn go(&mut self, inputs: &[Input]) -> Drawn {
        let mut last = self.engine.time().unwrap_or(f64::INFINITY);
        self.todo.lock().unwrap().extend(inputs);
        let started = (0..3000).any(|_| {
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
    let todo: Arc<Mutex<VecDeque<Input>>> = Arc::default();
    let hand = todo.clone();
    let game = move |game: &mut okami_sim::Game<'_>| {
        blocks::game(game)?;
        maze::game(game)?;
        platformer::game(game)?;
        let todo = hand.clone();
        game.add("hand", move || Hand {
            todo: todo.clone(),
            sized: false,
            keys: Outbox::default(),
            pointer: Outbox::default(),
            window: Outbox::default(),
        });
        Ok(())
    };
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("menu-content");
    let engine = Headless::start(&project(), game, SIZE, &out, 2).expect("the project starts");
    let mut tour = Tour { engine, todo };
    const BACK: &[Key] = &[Key::Escape];

    let menu = tour.go(&[]);
    assert_eq!(menu, (1, 1, 0, 9), "four cards, a frame and a picture each, and the highlight");

    // Blocks, chosen to begin with. (An arrow with no card that way: still.)
    let blocks = tour.keys(&[Key::ArrowLeft, Key::ArrowUp, Key::Enter]);
    assert!(blocks.0 == 1 && blocks.2 > 30, "the blocks and their tiles: {blocks:?}");
    assert_eq!(tour.keys(BACK), menu);

    let platformer = tour.keys(&[Key::ArrowRight, Key::Enter]);
    assert!(platformer.0 == 1 && platformer.2 == 0 && platformer.3 > 20, "tiles: {platformer:?}");
    assert_eq!(tour.keys(BACK), menu);

    let csg = tour.keys(&[Key::ArrowRight, Key::ArrowDown, Key::Enter]);
    assert!(csg.0 == 1 && csg.2 > 3 && csg.3 == 0, "the room: {csg:?}");
    assert_eq!(tour.keys(BACK), menu);

    // All the way round, to the maze.
    let maze = tour.keys(&[Key::ArrowRight, Key::ArrowDown, Key::ArrowLeft, Key::ArrowUp, Key::ArrowDown, Key::Space]);
    assert!(maze.0 == 1 && maze.2 > 10 && maze.3 == 0 && maze != csg, "the maze: {maze:?}");
    assert_eq!(tour.keys(BACK), menu);

    // The mouse: a click on the platformer's card, then on none (the
    // picture's corner of the window), then over the CSG room's and Enter.
    assert_eq!(tour.go(&[Move(210.0, 60.0), Click]), platformer);
    assert_eq!(tour.keys(BACK), menu);
    assert_eq!(tour.go(&[Move(3.0, 3.0), Click, Move(210.0, 130.0), Input::Key(Key::Enter)]), csg);
    assert_eq!(tour.keys(BACK), menu);

    // Again: as it was the first time. (The mouse hasn't moved: it's still
    // over the CSG room.)
    assert_eq!(tour.go(&[Move(3.0, 3.0), Input::Key(Key::ArrowUp), Input::Key(Key::ArrowLeft), Input::Key(Key::Enter)]), blocks);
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
        for run in entity.get("Behaviour").and_then(|b| b.get("run")?.as_array()).into_iter().flatten() {
            if run["graph"].as_str() == Some("card") {
                assert!(cards.insert(run["scene"].as_str().unwrap().to_owned()), "twice: {run}");
            }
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
