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

use okami_core::Key;
use okami_ecs::WorldTransform;
use okami_examples::headless::Headless;
use okami_sim::KinematicMotion;

/// When the first key goes down.
const START: f64 = 0.5;

/// Presses and releases the keys, and prints where the walkers are.
struct Script {
    trace: bool,
    printed: f64,
    holds: Vec<(Vec<Key>, f64)>,
    /// The hold now (its keys are down), and when it ends.
    current: Option<(usize, f64)>,
    next: usize,
}

impl Script {
    /// Before the step after `time`.
    fn play(&mut self, headless: &Headless, time: f64) {
        if self.trace && time >= self.printed + 0.5 {
            self.printed = time;
            let world = headless.sim().world();
            for walker in world.entities().filter(|&e| world.get::<maze::components::Walker>(e).is_some()) {
                let Some(at) = world.get::<WorldTransform>(walker) else { continue };
                let at = at.matrix().w_axis.truncate();
                let grounded = world.get::<KinematicMotion>(walker).is_some_and(|m| m.grounded);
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
                headless.key(key, false);
            }
            self.current = None;
        }
        if let Some((keys, seconds)) = self.holds.get(self.next) {
            for &key in keys {
                headless.key(key, true);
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
    let mut script = Script { trace, printed: f64::NEG_INFINITY, holds, current: None, next: 0 };
    let image = okami_examples::headless::play_project(
        &project,
        maze::game,
        maze::controllers,
        time,
        (960, 540),
        &content,
        |headless, time| script.play(headless, time),
    )?;
    image::save_buffer(&out, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    println!("wrote {}", out.display());
    Ok(())
}
