//! The level's rules ([`Level`]: coins and the flag; what takes one runner back is its own to
//! say, [`Runner`]). Its solid tiles are the engine's `collider` brushes (each a box the
//! size of its cell).

use okami_ecs::{Entity, WorldTransform};
use okami_sim::brush::{BrushMade, MadeKey, PixelGrid};
use okami_sim::{Cx, Keep, SceneTime, behaviour};
use okami_visual::{
    InstanceValues, Param, Transform,
    glam::{IVec2, Vec2, Vec3},
};
use serde::{Deserialize, Serialize};

use crate::components::{Coin, Goal, Runner};
use crate::signals::Signal;

/// How long the win shows before the level starts again, in seconds.
const CELEBRATE: f32 = 2.5;
/// The entity drawing the win's rings, under the level's: always there, with nothing to see until its
/// material's `began` (`platformer/rings.material.toml`).
pub const RINGS: &str = "rings";
/// A time that never comes, for the rings.
const NEVER: f32 = 1e9;

/// The runner's body, as the rules see it: half its width, its height
/// (its origin at its feet).
const HALF_WIDTH: f32 = 0.35;
const HEIGHT: f32 = 1.0;

/// Whether a runner whose feet are at `feet` touches a box around `at`, `half` its size.
pub fn touches(feet: Vec3, at: Vec3, half: Vec2) -> bool {
    let middle = feet + Vec3::Y * HEIGHT * 0.5;
    (middle.x - at.x).abs() < HALF_WIDTH + half.x && (middle.y - at.y).abs() < HEIGHT * 0.5 + half.y
}

/// A coin taken: what to paint, to put it back.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Taken {
    pub grid: Entity,
    pub cell: IVec2,
    /// Its brush's number.
    pub id: u32,
}

impl Keep for Taken {
    fn map_entities(&mut self, map: &mut dyn FnMut(Entity) -> Entity) {
        self.grid = map(self.grid);
    }
}

/// Its scene is a level, with rules for its [`Runner`]s: a [`Coin`] touched is taken (its cell
/// erased), the [`Goal`] wins: said, celebrated by rings spreading from it, then the level starts again
/// with its coins back. On an entity of its own: that's shared (the host says how the level goes), and the
/// scene's root mustn't be (all under it would).
#[behaviour]
#[derive(Debug, Default)]
pub struct Level {
    /// The coins taken, to put back.
    #[state]
    pub taken: Vec<Taken>,
    /// When the level began, in the scene's time.
    #[state]
    pub began: f64,
    /// It's won, and about to start again.
    #[state]
    pub won: bool,
}

#[behaviour]
impl Level {
    #[on(start)]
    fn begin(&mut self, cx: &mut Cx) {
        self.began = cx.time();
    }

    #[on(tick)]
    async fn tick(&mut self, cx: &mut Cx) {
        if self.won {
            return;
        }
        self.take_coins(cx);
        if !self.reached(cx) {
            return;
        }
        self.won = true;
        cx.wait(CELEBRATE).await;
        self.again(cx);
    }

    /// Every coin a runner touches: erased.
    fn take_coins(&mut self, cx: &mut Cx) {
        let runners = runners(cx);
        let coins: Vec<_> = cx.in_scene::<Coin>().map(|(coin, _)| coin).collect();
        for coin in coins {
            let (Some(made), Some(at)) = (cx.get::<BrushMade>(coin), cx.world(coin)) else { continue };
            let MadeKey::Pixel(cell) = made.key else { continue };
            // (It's there a step longer than its cell is painted.)
            if self.taken.iter().any(|coin| (coin.grid, coin.cell) == (made.grid, cell)) {
                continue;
            }
            if runners.iter().any(|&(_, feet)| touches(feet, at.w_axis.truncate(), Vec2::splat(0.3))) {
                let id = cx.get::<PixelGrid>(made.grid).map_or(0, |grid| grid.get(cell));
                self.taken.push(Taken { grid: made.grid, cell, id });
                cx.paint(made.grid, cell.extend(0), 0);
            }
        }
    }

    /// Whether a runner is at the flag: said, and rings spread from it.
    fn reached(&self, cx: &mut Cx) -> bool {
        let runners = runners(cx);
        let flags = cx.in_scene::<Goal>().filter_map(|(e, _)| cx.get::<WorldTransform>(e)).map(|w| w.matrix().w_axis.truncate());
        let mut flags = flags.filter(|&at| runners.iter().any(|&(_, feet)| touches(feet, at, Vec2::new(0.2, 0.5))));
        let Some(flag) = flags.next() else { return false };
        log::info!("platformer: the flag, in {:.1} s, with {} coins", cx.time() - self.began, self.taken.len());
        // By the scene's clock, as its materials go. It's the last step's still.
        let now = cx.get::<SceneTime>(cx.scene_of(cx.me())).map_or(0.0, |t| t.0) + f64::from(cx.dt());
        // In front of the tiles and the runner.
        rings(cx, now as f32, Some(flag + Vec3::Z));
        true
    }

    /// The level again: every runner to its start, every coin back.
    fn again(&mut self, cx: &mut Cx) {
        self.won = false;
        self.began = cx.time();
        rings(cx, NEVER, None);
        let runners: Vec<Entity> = cx.in_scene::<Runner>().map(|(runner, _)| runner).collect();
        for runner in runners {
            cx.send(runner, Signal::Restart);
        }
        for Taken { grid, cell, id } in self.taken.drain(..) {
            cx.paint(grid, cell.extend(0), id);
        }
    }
}

/// The scene's runners and where their feet are, but those on their way back to the start.
fn runners(cx: &Cx) -> Vec<(Entity, Vec3)> {
    let runners = cx.in_scene::<Runner>().filter(|(_, runner)| !runner.restart);
    runners.filter_map(|(e, _)| Some((e, cx.world(e)?.w_axis.truncate()))).collect()
}

/// The win's rings spread from the time `began`, moved to `at` if it's given. Their material moves them
/// by the scene's time, so they're smooth however seldom the sim steps.
fn rings(cx: &mut Cx, began: f32, at: Option<Vec3>) {
    let Some(rings) = cx.named(RINGS) else { return };
    if let Some(at) = at {
        cx.set(rings, Transform::from_translation(at));
    }
    cx.set(rings, InstanceValues::new().with(Param::<f32>::new("began"), began));
}
