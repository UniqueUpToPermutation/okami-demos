//! The level's rules ([`Rules`]: coins, spikes, falling off, the flag).
//! Its solid tiles are the engine's `collider` brushes (each a box the
//! size of its cell).

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Component, Despawn, Entity, Parent, Query, Spawn, Store, WorldTransform};
use okami_sim::voxel::{BrushMade, MadeKey, PixelGrid, SetPixels};
use okami_sim::{Messages, SIM_STEP, SceneTime, SignalMail, SimStep};
use okami_visual::{
    InstanceValues, Param, Transform,
    glam::{IVec2, Vec2, Vec3},
    okami_asset::{Material, Resource},
    sprite::SpriteDraw,
};

use serde::{Deserialize, Serialize};

use crate::components::{Coin, Goal, Hazard, Level, Runner};
use crate::run::Restart;
use crate::signals::send_back;

/// Below this, a runner has fallen off the level.
const FALLEN: f32 = -12.0;
/// How long the win shows before the level starts again, in seconds.
const CELEBRATE: f64 = 2.5;
/// The win's rings: a square this wide round the flag, so they reach 2.1
/// units out (`platformer.gen.toml`'s `rings` has the same `size`).
const RINGS: f32 = 4.2;

/// The runner's body, as the rules see it: half its width, its height
/// (its origin at its feet).
const HALF_WIDTH: f32 = 0.35;
const HEIGHT: f32 = 1.0;

/// How a scene's level goes, on its [`Level`] ([`Rules`]). Not in scene files
/// (it names entities): made when the level is first played.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelState {
    /// The coins taken (grid, cell, palette number), to put back.
    pub taken: Vec<(Entity, IVec2, u32)>,
    /// When the level began (scene time).
    pub began: f64,
    /// When it was won.
    pub won: Option<f64>,
}

impl Component for LevelState {
    fn map_entities(&mut self, map: &mut dyn FnMut(Entity) -> Entity) {
        for (grid, ..) in &mut self.taken {
            *grid = map(*grid);
        }
    }
}

/// The rings spreading from a flag that was reached, under it until the
/// level starts again. Their material moves them by the scene's time, so
/// they're smooth however seldom the sim steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rings {}

impl Component for Rings {}

/// Each scene's level's rules, for its [`Runner`]s against its own coins,
/// spikes and flag: a [`Coin`] touched is taken (its cell erased:
/// `SetPixels`), [`Hazard`]s or falling off send it back to its start (the
/// signal `restart`, which its behaviour answers),
/// the [`Goal`] wins: said, celebrated, then the level starts again with
/// its coins back. How each level goes is a [`LevelState`] on its [`Level`]
/// entity; a scene without one has no rules.
#[derive(Ports)]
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
    #[output]
    pub edits: Out<Messages<SetPixels>>,
    #[output]
    pub signals: Out<Messages<SignalMail>>,
    #[input]
    pub levels: In<Query<(Level, Option<LevelState>)>>,
    #[output]
    pub set_levels: Out<Store<LevelState>>,
    /// How long the scenes have run: their materials' time.
    #[input]
    pub clocks: In<Query<(SceneTime,)>>,
    #[input]
    pub rings: In<Query<(Rings,)>>,
    #[output]
    pub spawn: Out<Spawn>,
    #[output]
    pub despawn: Out<Despawn>,
    #[output]
    pub parents: Out<Store<Parent>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
    #[output]
    pub marks: Out<Store<Rings>>,
    #[output]
    pub sprites: Out<Store<SpriteDraw>>,
    #[output]
    pub values: Out<Store<InstanceValues>>,
    material: Resource<Material>,
    /// The material's: when they began.
    began: Param<f32>,
}

impl Rules {
    /// The rules, the win's rings drawn with `material`.
    pub fn new(material: Resource<Material>) -> Self {
        Self {
            step: In::default(),
            runners: In::default(),
            coins: In::default(),
            hazards: In::default(),
            goals: In::default(),
            grids: In::default(),
            edits: Out::default(),
            signals: Out::default(),
            levels: In::default(),
            set_levels: Out::default(),
            clocks: In::default(),
            rings: In::default(),
            spawn: Out::default(),
            despawn: Out::default(),
            parents: Out::default(),
            transforms: Out::default(),
            marks: Out::default(),
            sprites: Out::default(),
            values: Out::default(),
            material,
            began: Param::new("began"),
        }
    }

    /// Rings from now on, spreading from `flag`.
    fn celebrate(&self, io: &Io, scene: Entity, flag: Entity) {
        // The scene's clock is the last step's still.
        let clocks = io.read(self.clocks);
        let now = clocks.view().get(scene).map_or(0.0, |(t,)| t.0) + f64::from(io.read(self.step).dt);
        let rings = io.write(self.spawn).spawn();
        io.write(self.parents).set(rings, Parent::new(flag));
        // In front of the tiles and the runner.
        io.write(self.transforms).set(rings, Transform::from_translation(Vec3::Z));
        io.write(self.marks).set(rings, Rings {});
        io.write(self.sprites).set(rings, SpriteDraw { size: Vec2::splat(RINGS), ..SpriteDraw::new(self.material.clone()) });
        io.write(self.values).set(rings, InstanceValues::new().with(self.began, now as f32));
    }

    /// The level again: every runner to its start, every coin back.
    fn again(&self, io: &Io, scene: Entity, level: &mut LevelState, runners: &[Entity]) {
        let mut signals = io.write(self.signals);
        for &runner in runners {
            send_back(&mut signals, runner, scene);
        }
        let mut by_grid: Vec<(Entity, Vec<(IVec2, u32)>)> = Vec::new();
        for (grid, cell, id) in level.taken.drain(..) {
            match by_grid.iter_mut().find(|(g, _)| *g == grid) {
                Some((_, cells)) => cells.push((cell, id)),
                None => by_grid.push((grid, vec![(cell, id)])),
            }
        }
        for (grid, cells) in by_grid {
            io.write(self.edits).send(SetPixels { grid, cells });
        }
    }
}

#[okami_block::block]
impl Block for Rules {
    fn process(&mut self, io: &Io) {
        let time = io.read(self.step).time;
        let (runners, levels) = (io.read(self.runners), io.read(self.levels));
        let levels = levels.view();
        let (coins, hazards, goals, grids) = (io.read(self.coins), io.read(self.hazards), io.read(self.goals), io.read(self.grids));
        let (coins, hazards, goals, grids) = (coins.view(), hazards.view(), goals.view(), grids.view());
        for (scene, runners) in runners.view().by_scene() {
            let Some((at, (_, before))) = levels.in_scene(scene).next() else { continue };
            let before = before.cloned();
            let mut level = before.clone().unwrap_or(LevelState { began: time, ..LevelState::default() });
            // (On a client, others' runners are the host's to send back.)
            let here = |e: Entity| !levels.world().is_some_and(|w| w.is_followed(e));
            let runners: Vec<(Entity, Vec3, bool)> =
                runners.iter().filter(|(e, _)| here(*e)).map(|(e, (_, w, restarting))| (*e, w.matrix().w_axis.truncate(), restarting.is_some())).collect();
            let followed = levels.world().is_some_and(|w| w.is_followed(at));
            self.level(io, scene, followed, &mut level, &runners, time, (&coins, &hazards, &goals, &grids));
            if !followed && before.as_ref() != Some(&level) {
                io.write(self.set_levels).set(at, level);
            }
        }
    }
}

/// What a level's rules look at: its coins, spikes, flags and grids.
type Things<'a, 'b> = (
    &'a okami_ecs::QueryView<'b, (Coin, BrushMade, WorldTransform)>,
    &'a okami_ecs::QueryView<'b, (Hazard, WorldTransform)>,
    &'a okami_ecs::QueryView<'b, (Goal, WorldTransform)>,
    &'a okami_ecs::QueryView<'b, (PixelGrid,)>,
);

impl Rules {
    /// One scene's level for a step: its runners (entity, feet, restarting)
    /// against its own things. `followed`: the host says how the level goes.
    #[allow(clippy::too_many_arguments)]
    fn level(&self, io: &Io, scene: Entity, followed: bool, level: &mut LevelState, runners: &[(Entity, Vec3, bool)], time: f64, things: Things<'_, '_>) {
        let (coins, hazards, goals, grids) = things;
        let all: Vec<Entity> = runners.iter().map(|r| r.0).collect();

        // Won: celebrated, then the level again.
        if let Some(at) = level.won.filter(|_| !followed) {
            if time - at >= CELEBRATE {
                for (rings, _) in io.read(self.rings).view().in_scene(scene) {
                    io.write(self.despawn).despawn(rings);
                }
                level.won = None;
                level.began = time;
                self.again(io, scene, level, &all);
            }
            return;
        }

        let mut taking: Vec<(Entity, IVec2, u32)> = Vec::new();
        // Each runner sent back, and what did it.
        let mut fallen: Vec<(Entity, Entity)> = Vec::new();
        for &(runner, feet, restarting) in runners {
            if restarting {
                continue;
            }
            let middle = feet + Vec3::Y * HEIGHT * 0.5;
            let touches = |at: Vec3, half: Vec2| {
                (middle.x - at.x).abs() < HALF_WIDTH + half.x && (middle.y - at.y).abs() < HEIGHT * 0.5 + half.y
            };
            // (On a client the coins and the flag are the host's to say.)
            for (_, (_, made, world)) in coins.in_scene(scene).filter(|_| !followed) {
                let MadeKey::Pixel(cell) = made.key else { continue };
                let gone = level.taken.iter().chain(&taking).any(|&(g, c, _)| g == made.grid && c == cell);
                if !gone && touches(world.matrix().w_axis.truncate(), Vec2::splat(0.3)) {
                    let id = grids.get(made.grid).map_or(0, |(g,)| g.get(cell));
                    taking.push((made.grid, cell, id));
                }
            }
            // Spikes: their lower part.
            let spikes = hazards.in_scene(scene).find(|(_, (_, w))| touches(w.matrix().w_axis.truncate() - Vec3::Y * 0.2, Vec2::new(0.35, 0.25)));
            if spikes.is_some() || feet.y < FALLEN {
                log::info!("platformer: {} — back to the start", if spikes.is_some() { "spiked" } else { "fell off" });
                fallen.push((runner, spikes.map_or(scene, |(spikes, _)| spikes)));
            }
            if let Some((flag, _)) = goals.in_scene(scene).filter(|_| !followed).find(|(_, (_, w))| touches(w.matrix().w_axis.truncate(), Vec2::new(0.2, 0.5))) {
                log::info!("platformer: the flag, in {:.1} s, with {} coins", time - level.began, level.taken.len() + taking.len());
                level.won = Some(time);
                self.celebrate(io, scene, flag);
                // One win, whoever else is there too.
                break;
            }
        }
        for &(grid, cell, _) in &taking {
            io.write(self.edits).send(SetPixels { grid, cells: vec![(cell, 0)] });
        }
        level.taken.extend(taking);
        if !fallen.is_empty() {
            let mut signals = io.write(self.signals);
            for (runner, from) in fallen {
                send_back(&mut signals, runner, from);
            }
        }
    }
}
