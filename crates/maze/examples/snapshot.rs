//! The maze demo rendered offscreen at a moment, as a PNG: to look at it
//! without a window.
//!
//! ```sh
//! cargo run -p maze --example snapshot -- <seconds> <out.png> [holds] [--trace]
//! ```
//!
//! `holds`: keys held one after another from 0.5 s, each for its seconds,
//! e.g. `KeyD:1.2,KeyW:0.8,Space:0.1` (several at once with `+`:
//! `KeyW+KeyD:0.5`). `--trace` prints where the walker's feet are every
//! half second. `OKAMI_SCENE=scenes/<a dump>.scene.toml` starts from
//! another scene than the maze (a dump the scene editor saved).

use std::path::PathBuf;

use okami_block::{Block, In, Io, Outbox, Ports};
use okami_core::{Key, KeyEvent, Modifiers, Timestamp};
use okami_ecs::{Query, WorldTransform};
use okami_engine::input::KEY_INPUT;
use okami_sim::{KinematicMotion, SIM_STEP, SimStep};

/// When the first key goes down.
const START: f64 = 0.5;

/// Presses and releases the keys, as a window would.
#[derive(Ports)]
struct Script {
    #[input(requests = SIM_STEP)]
    step: In<SimStep>,
    #[outbox(provides = KEY_INPUT)]
    key_input: Outbox<KeyEvent>,
    /// The walker, printed every half second with `--trace`.
    #[input]
    walkers: In<Query<(maze::components::Walker, WorldTransform, Option<KinematicMotion>)>>,
    trace: bool,
    printed: f64,
    holds: Vec<(Vec<Key>, f64)>,
    /// The hold now (its keys are down), and when it ends.
    current: Option<(usize, f64)>,
    next: usize,
}

impl Script {
    fn send(&self, io: &Io, key: Key, pressed: bool) {
        let event = KeyEvent { time: Timestamp::default(), key, pressed, repeat: false, modifiers: Modifiers::default() };
        io.send(self.key_input, event);
    }
}

#[okami_block::block]
impl Block for Script {
    fn process(&mut self, io: &Io) {
        let time = io.read(self.step).time;
        if self.trace && time >= self.printed + 0.5 {
            self.printed = time;
            for (_, (_, world, motion)) in io.read(self.walkers).view().iter() {
                let at = world.matrix().w_axis.truncate();
                let grounded = motion.is_some_and(|m| m.grounded);
                println!("{time:5.1} s: feet {:5.2} {:5.2} {:5.2}{}", at.x, at.y, at.z, if grounded { "" } else { " (in the air)" });
            }
        }
        if time < START {
            return;
        }
        if let Some((i, until)) = self.current {
            if time < until {
                return;
            }
            for &key in &self.holds[i].0 {
                self.send(io, key, false);
            }
            self.current = None;
        }
        if let Some((keys, seconds)) = self.holds.get(self.next) {
            for &key in keys {
                self.send(io, key, true);
            }
            self.current = Some((self.next, time + seconds));
            self.next += 1;
        }
    }
}

fn parse_holds(text: &str) -> Result<Vec<(Vec<Key>, f64)>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|hold| {
            let (keys, seconds) = hold.split_once(':').ok_or(format!("{hold:?}: keys:seconds"))?;
            let keys = keys.split('+').map(|k| Key::from_name(k.trim()).ok_or(format!("no key is named {k:?}")));
            Ok((keys.collect::<Result<_, _>>()?, seconds.parse().map_err(|e| format!("{seconds:?}: {e}"))?))
        })
        .collect()
}

fn main() -> Result<(), String> {
    let usage = "usage: snapshot <seconds> <out.png> [holds]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let time: f64 = args.first().ok_or(usage)?.parse().map_err(|e| format!("{e}"))?;
    let out = PathBuf::from(args.get(1).ok_or(usage)?);
    let holds = parse_holds(args.get(2).map_or("", String::as_str))?;
    let trace = args.iter().any(|a| a == "--trace");

    // The maze, unless another scene is asked for (a dump, to see a bug again).
    if std::env::var_os(okami_engine::SCENE_VAR).is_none_or(|s| s.is_empty()) {
        // SAFETY: no other thread exists yet to read the environment at the same time.
        unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/maze.scene.toml") };
    }
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = project.join("target/snapshot-content");
    let image = okami_examples::headless::render_project(
        &project,
        move |game| {
            maze::game(game)?;
            let holds = holds.clone();
            let script = move || Script {
                step: In::default(),
                key_input: Outbox::default(),
                walkers: In::default(),
                trace,
                printed: f64::NEG_INFINITY,
                holds: holds.clone(),
                current: None,
                next: 0,
            };
            game.add("script", script);
            Ok(())
        },
        time,
        (960, 540),
        &content,
    )?;
    image::save_buffer(&out, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    println!("wrote {}", out.display());
    Ok(())
}
