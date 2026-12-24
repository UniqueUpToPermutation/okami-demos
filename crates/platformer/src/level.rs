//! The level's rules ([`Rules`]: coins, spikes, falling off, the flag).
//! Its solid tiles are the engine's `collider` brushes (each a box the
//! size of its cell).

use okami_block::{Block, In, Io, Out, Outbox, Ports};
use okami_ecs::{Entity, ParentQuery, Query, Store, WorldTransform};
use okami_sim::voxel::{BrushMade, MadeKey, PIXEL_EDITS, PixelGrid, SetPixels};
use okami_sim::{SIM_STEP, SimStep};
use okami_visual::{
    DebugDraw,
    glam::{IVec2, Vec2, Vec3, Vec4},
};

use crate::components::{Coin, Goal, Hazard, Runner};
use crate::run::Restart;

/// Below this, a runner has fallen off the level.
const FALLEN: f32 = -12.0;
/// How long the win shows before the level starts again, in seconds.
const CELEBRATE: f64 = 2.5;

/// The runner's body, as the rules see it: half its width, its height
/// (its origin at its feet).
const HALF_WIDTH: f32 = 0.35;
const HEIGHT: f32 = 1.0;

/// The level's rules, for every [`Runner`]: a [`Coin`] touched is taken
/// (its cell erased: `SetPixels`), [`Hazard`]s or falling off start it
/// again ([`Restart`]), the [`Goal`] wins: said, celebrated, then the level
/// starts again with its coins back.
#[derive(Ports, Default)]
pub struct Rules {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub runners: In<Query<(Runner, WorldTransform, Option<Restart>)>>,
    #[input]
    pub coins: In<Query<(Coin, BrushMade, WorldTransform)>>,
    #[input]
    pub hazards: In<Query<(Hazard, WorldTransform)>>,
    #[input]
    pub goals: In<Query<(Goal, WorldTransform)>>,
    #[input]
    pub grids: In<Query<(PixelGrid,)>>,
    #[outbox(requests = PIXEL_EDITS)]
    pub edits: Outbox<SetPixels>,
    #[output]
    pub restart: Out<Store<Restart>>,
    /// Which scene the flag is in: the celebration is drawn in its views.
    #[input]
    pub parents: In<ParentQuery>,
    #[output]
    pub draw: Out<DebugDraw>,
    /// The coins taken (grid, cell, palette number), to put back.
    #[state]
    taken: Vec<(Entity, IVec2, u32)>,
    /// When the level began (scene time), and when it was won (where the
    /// flag is, and its scene).
    #[state]
    began: Option<f64>,
    #[state]
    won: Option<(f64, Vec3, Entity)>,
}

impl Rules {
    /// The level again: every runner to its start, every coin back.
    fn again(&mut self, io: &Io, runners: &[Entity]) {
        let mut restart = io.write(self.restart);
        for &runner in runners {
            restart.set(runner, Restart {});
        }
        let mut by_grid: Vec<(Entity, Vec<(IVec2, u32)>)> = Vec::new();
        for (grid, cell, id) in self.taken.drain(..) {
            match by_grid.iter_mut().find(|(g, _)| *g == grid) {
                Some((_, cells)) => cells.push((cell, id)),
                None => by_grid.push((grid, vec![(cell, id)])),
            }
        }
        for (grid, cells) in by_grid {
            io.send(self.edits, SetPixels { grid, cells });
        }
    }
}

#[okami_block::block]
impl Block for Rules {
    fn process(&mut self, io: &Io) {
        let time = io.read(self.step).time;
        let began = *self.began.get_or_insert(time);
        let runners = io.read(self.runners);
        let runners: Vec<(Entity, Vec3, bool)> =
            runners.view().iter().map(|(e, (_, w, restarting))| (e, w.matrix().w_axis.truncate(), restarting.is_some())).collect();
        let all: Vec<Entity> = runners.iter().map(|r| r.0).collect();

        // Won: celebrated, then the level again.
        if let Some((at, flag, scene)) = self.won {
            let t = (time - at) as f32;
            let mut draw = io.write(self.draw);
            let draw = draw.scene(scene);
            for k in 0..3 {
                let r = (t * 3.0 + k as f32 * 0.7) % 2.1;
                draw.on_top.circle(flag, Vec3::Z, r, Vec4::new(1.0, 0.85, 0.2, 1.0 - r / 2.1));
            }
            if time - at >= CELEBRATE {
                self.won = None;
                self.began = Some(time);
                self.again(io, &all);
            }
            return;
        }

        let (coins, hazards, goals, grids) = (io.read(self.coins), io.read(self.hazards), io.read(self.goals), io.read(self.grids));
        let mut taking: Vec<(Entity, IVec2, u32)> = Vec::new();
        let mut fallen: Vec<Entity> = Vec::new();
        for &(runner, feet, restarting) in &runners {
            if restarting {
                continue;
            }
            let middle = feet + Vec3::Y * HEIGHT * 0.5;
            let touches = |at: Vec3, half: Vec2| {
                (middle.x - at.x).abs() < HALF_WIDTH + half.x && (middle.y - at.y).abs() < HEIGHT * 0.5 + half.y
            };
            for (_, (_, made, world)) in coins.view().iter() {
                let MadeKey::Pixel(cell) = made.key else { continue };
                let gone = self.taken.iter().chain(&taking).any(|&(g, c, _)| g == made.grid && c == cell);
                if !gone && touches(world.matrix().w_axis.truncate(), Vec2::splat(0.3)) {
                    let id = grids.view().get(made.grid).map_or(0, |(g,)| g.get(cell));
                    taking.push((made.grid, cell, id));
                }
            }
            // Spikes: their lower part.
            let spiked = hazards.view().iter().any(|(_, (_, w))| touches(w.matrix().w_axis.truncate() - Vec3::Y * 0.2, Vec2::new(0.35, 0.25)));
            if spiked || feet.y < FALLEN {
                log::info!("platformer: {} — back to the start", if spiked { "spiked" } else { "fell off" });
                fallen.push(runner);
            }
            if let Some((goal, (_, w))) = goals.view().iter().find(|(_, (_, w))| touches(w.matrix().w_axis.truncate(), Vec2::new(0.2, 0.5))) {
                let flag = w.matrix().w_axis.truncate();
                log::info!("platformer: the flag, in {:.1} s, with {} coins", time - began, self.taken.len() + taking.len());
                self.won = Some((time, flag, io.read(self.parents).view().scene_of(goal)));
            }
        }
        for &(grid, cell, _) in &taking {
            io.send(self.edits, SetPixels { grid, cells: vec![(cell, 0)] });
        }
        self.taken.extend(taking);
        if !fallen.is_empty() {
            let mut restart = io.write(self.restart);
            for runner in fallen {
                restart.set(runner, Restart {});
            }
        }
    }
}
