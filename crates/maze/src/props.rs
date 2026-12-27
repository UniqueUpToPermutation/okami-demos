//! The maze's moving and watching parts: [`Shuttles`] run the elevators,
//! [`Exit`] watches the goal.

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Component, Query, Store, WorldTransform};
use okami_sim::{BodyCommands, KinematicBody, SIM_STEP, SimStep};
use okami_visual::{
    DebugDraw, Transform,
    glam::{Vec3, Vec4},
    static_mesh::MeshDraw,
};

use serde::{Deserialize, Serialize};

use crate::components::{Goal, GoalRun, Shuttle, Walker};

/// Where a [`Shuttle`] is in its run: made when it's first stepped.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShuttleRun {
    pub start: Vec3,
    /// Going to the far end, or back.
    pub out: bool,
    /// How much longer it stands where it is.
    pub waiting: f32,
}

impl Component for ShuttleRun {}

/// Each shuttle, its body, where it is, and how its run goes.
pub type ShuttleQuery = Query<(Shuttle, KinematicBody, Transform, Option<ShuttleRun>)>;

/// Each [`Shuttle`]'s velocity: towards the end it's going to, slowing to
/// arrive exactly, waiting there, then back.
/// The velocity sent moves it this step (`BodyCommands`, to the solver).
#[derive(Ports, Default)]
pub struct Shuttles {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub shuttles: In<ShuttleQuery>,
    #[output]
    pub commands: Out<BodyCommands>,
    #[output(name = "runs")]
    pub set_runs: Out<Store<ShuttleRun>>,
}

#[okami_block::block]
impl Block for Shuttles {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let shuttles = io.read(self.shuttles);
        let shuttles = shuttles.view();
        let (mut commands, mut runs) = (io.write(self.commands), io.write(self.set_runs));
        for (entity, (shuttle, body, transform, before)) in shuttles.iter() {
            let mut run = before.copied().unwrap_or(ShuttleRun { start: transform.translation, out: true, waiting: shuttle.wait });
            if dt <= 0.0 {
                continue;
            }
            let velocity = if run.waiting > 0.0 {
                run.waiting -= dt;
                Vec3::ZERO
            } else {
                let end = if run.out { run.start + shuttle.to } else { run.start };
                let gap = end - transform.translation;
                if gap.length() < 1e-4 {
                    run.out = !run.out;
                    run.waiting = shuttle.wait;
                    Vec3::ZERO
                } else {
                    gap.normalize() * shuttle.speed.min(gap.length() / dt)
                }
            };
            if before != Some(&run) {
                runs.set(entity, run);
            }
            commands.add_velocity(entity, velocity - body.velocity);
        }
    }
}

/// Each goal, where it is, its look and how its run goes.
pub type GoalQuery = Query<(Goal, WorldTransform, MeshDraw, Option<GoalRun>)>;

/// Watches each [`Goal`]: a [`Walker`] of its own scene standing on it gets
/// out. Says so once, with the time it took, and lights the pad; a ring
/// pulses over it until then.
#[derive(Ports, Default)]
pub struct Exit {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    /// Each goal, and how its run goes ([`GoalRun`]: none until seen).
    #[input]
    pub goals: In<GoalQuery>,
    #[input]
    pub walkers: In<Query<(Walker, WorldTransform)>>,
    #[output]
    pub draws: Out<Store<MeshDraw>>,
    #[output]
    pub runs: Out<Store<GoalRun>>,
    #[output]
    pub draw: Out<DebugDraw>,
}

#[okami_block::block]
impl Block for Exit {
    fn process(&mut self, io: &Io) {
        let time = io.read(self.step).time;
        let (goals, walkers) = (io.read(self.goals), io.read(self.walkers));
        let (goals, walkers) = (goals.view(), walkers.view());
        let (mut draws, mut runs, mut draw) = (io.write(self.draws), io.write(self.runs), io.write(self.draw));
        for (goal, (_, world, mesh, run)) in goals.iter() {
            // (On a client the host says who's out.)
            let followed = goals.world().is_some_and(|w| w.is_followed(goal));
            let Some(&GoalRun { started, reached }) = run else {
                runs.set(goal, GoalRun { started: time, reached: false });
                continue;
            };
            if reached {
                continue;
            }
            let pad = world.matrix().w_axis.truncate();
            let pulse = 0.5 + 0.5 * (time as f32 * 4.0).sin();
            let scene = goals.scene_of(goal);
            draw.scene(scene).circle(pad + Vec3::Y * (0.05 + 0.25 * pulse), Vec3::Y, 0.45, Vec4::new(1.0, 0.8, 0.2, 1.0 - 0.6 * pulse));
            // Its own scene's walkers.
            let on = walkers.in_scene(scene).any(|(_, (_, w))| {
                let feet = w.matrix().w_axis.truncate();
                let off = feet - pad;
                Vec3::new(off.x, 0.0, off.z).length() < 0.5 && (-0.1..0.5).contains(&off.y)
            });
            if on && !followed {
                runs.set(goal, GoalRun { started, reached: true });
                log::info!("maze: out in {:.1} s!", time - started);
                draws.set(goal, MeshDraw { color: Vec4::new(0.2, 1.0, 0.4, 1.0), ..mesh.clone() });
            }
        }
    }
}
