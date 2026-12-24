//! The maze's moving and watching parts: [`Shuttles`] run the elevators,
//! [`Exit`] watches the goal.

use std::collections::{HashMap, HashSet};

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{Entity, ParentQuery, Query, Store, WorldTransform};
use okami_sim::{BodyCommands, KinematicBody, SIM_STEP, SimStep};
use okami_visual::{
    DebugDraw, Transform,
    glam::{Vec3, Vec4},
    static_mesh::MeshDraw,
};

use crate::components::{Goal, Shuttle, Walker};

/// Where a shuttle is in its run.
#[derive(Clone, Copy, Debug)]
struct Run {
    start: Vec3,
    out: bool,
    waiting: f32,
}

/// Each [`Shuttle`]'s velocity: towards the end it's going to, slowing to
/// arrive exactly, waiting there, then back.
/// The velocity sent moves it this step (`BodyCommands`, to the solver).
#[derive(Ports, Default)]
pub struct Shuttles {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub shuttles: In<Query<(Shuttle, KinematicBody, Transform)>>,
    #[output]
    pub commands: Out<BodyCommands>,
    #[state]
    runs: HashMap<Entity, Run>,
}

#[okami_block::block]
impl Block for Shuttles {
    fn process(&mut self, io: &Io) {
        let dt = io.read(self.step).dt;
        let shuttles = io.read(self.shuttles);
        let shuttles = shuttles.view();
        self.runs.retain(|e, _| shuttles.get(*e).is_some());
        let mut commands = io.write(self.commands);
        for (entity, (shuttle, body, transform)) in shuttles.iter() {
            let run = self.runs.entry(entity).or_insert(Run { start: transform.translation, out: true, waiting: shuttle.wait });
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
            commands.add_velocity(entity, velocity - body.velocity);
        }
    }
}

/// Watches each [`Goal`]: a [`Walker`] standing on it gets out. Says so
/// once, with the time it took, and lights the pad; a ring pulses over it
/// until then.
#[derive(Ports, Default)]
pub struct Exit {
    #[input(requests = SIM_STEP)]
    pub step: In<SimStep>,
    #[input]
    pub goals: In<Query<(Goal, WorldTransform, MeshDraw)>>,
    #[input]
    pub walkers: In<Query<(Walker, WorldTransform)>>,
    #[output]
    pub draws: Out<Store<MeshDraw>>,
    /// Which scene each goal is in: its pulse is drawn in its views.
    #[input]
    pub parents: In<ParentQuery>,
    #[output]
    pub draw: Out<DebugDraw>,
    /// When each goal's maze started (scene time), and the goals reached.
    #[state]
    started: HashMap<Entity, f64>,
    #[state]
    reached: HashSet<Entity>,
}

#[okami_block::block]
impl Block for Exit {
    fn process(&mut self, io: &Io) {
        let time = io.read(self.step).time;
        let (goals, walkers) = (io.read(self.goals), io.read(self.walkers));
        let goals = goals.view();
        self.started.retain(|e, _| goals.get(*e).is_some());
        self.reached.retain(|e| goals.get(*e).is_some());
        let (mut draws, mut draw) = (io.write(self.draws), io.write(self.draw));
        for (goal, (_, world, mesh)) in goals.iter() {
            let started = *self.started.entry(goal).or_insert(time);
            let pad = world.matrix().w_axis.truncate();
            if self.reached.contains(&goal) {
                continue;
            }
            let pulse = 0.5 + 0.5 * (time as f32 * 4.0).sin();
            let scene = draw.scene(io.read(self.parents).view().scene_of(goal));
            scene.circle(pad + Vec3::Y * (0.05 + 0.25 * pulse), Vec3::Y, 0.45, Vec4::new(1.0, 0.8, 0.2, 1.0 - 0.6 * pulse));
            let on = walkers.view().iter().any(|(_, (_, w))| {
                let feet = w.matrix().w_axis.truncate();
                let off = feet - pad;
                Vec3::new(off.x, 0.0, off.z).length() < 0.5 && (-0.1..0.5).contains(&off.y)
            });
            if on {
                self.reached.insert(goal);
                log::info!("maze: out in {:.1} s!", time - started);
                draws.set(goal, MeshDraw { color: Vec4::new(0.2, 1.0, 0.4, 1.0), ..mesh.clone() });
            }
        }
    }
}
