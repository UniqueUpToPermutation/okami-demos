//! The maze's moving and watching parts: a [`Shuttle`] is an elevator, a [`Goal`]
//! the way out.

use okami_sim::{Cx, KinematicBody, behaviour};
use okami_visual::{
    Transform,
    glam::{Vec3, Vec4},
    static_mesh::MeshDraw,
};

use crate::components::Walker;

/// Moves its `KinematicBody` (of infinite mass: an elevator) from where it
/// starts to `to` further and back, at `speed`, slowing to arrive exactly, waiting `wait` seconds at
/// each end.
#[behaviour]
#[derive(Copy, Debug)]
pub struct Shuttle {
    pub to: Vec3,
    pub speed: f32,
    pub wait: f32,
    /// Where it began; none until its first step.
    #[state]
    pub start: Option<Vec3>,
    /// Going back, from the far end.
    #[state]
    pub back: bool,
    /// How much longer it stands where it is.
    #[state]
    pub waiting: f32,
}

impl Default for Shuttle {
    fn default() -> Self {
        Self { to: Vec3::Y, speed: 1.0, wait: 1.5, start: None, back: false, waiting: 0.0 }
    }
}

#[behaviour]
impl Shuttle {
    #[on(tick)]
    fn tick(&mut self, cx: &mut Cx) {
        let (me, dt) = (cx.me(), cx.dt());
        let (Some(body), Some(place)) = (cx.get::<KinematicBody>(me), cx.get::<Transform>(me)) else { return };
        if dt <= 0.0 {
            return;
        }
        let start = match self.start {
            Some(start) => start,
            None => {
                (self.start, self.waiting) = (Some(place.translation), self.wait);
                place.translation
            }
        };
        let velocity = if self.waiting > 0.0 {
            self.waiting -= dt;
            Vec3::ZERO
        } else {
            let end = if self.back { start } else { start + self.to };
            let gap = end - place.translation;
            if gap.length() < 1e-4 {
                self.back = !self.back;
                self.waiting = self.wait;
                Vec3::ZERO
            } else {
                gap.normalize() * self.speed.min(gap.length() / dt)
            }
        };
        cx.add_velocity(me, velocity - body.velocity);
    }
}

/// The maze's goal: a pad a [`Walker`] of its scene stands on to get out. Says so once, with the time it
/// took, and lights up. (Played with others, the host says who's out.)
#[behaviour]
#[derive(Copy, Debug, Default)]
pub struct Goal {
    /// When its maze began, in the scene's time.
    #[state]
    pub began: f64,
    /// Whether somebody got out.
    #[state]
    pub reached: bool,
}

#[behaviour]
impl Goal {
    #[on(start)]
    fn begin(&mut self, cx: &mut Cx) {
        self.began = cx.time();
    }

    #[on(tick)]
    fn watch(&mut self, cx: &mut Cx) {
        let me = cx.me();
        if self.reached {
            return;
        }
        let Some(pad) = cx.world(me).map(|w| w.w_axis.truncate()) else { return };
        let on = cx.in_scene::<Walker>().filter_map(|(e, _)| cx.world(e)).any(|w| {
            let off = w.w_axis.truncate() - pad;
            Vec3::new(off.x, 0.0, off.z).length() < 0.5 && (-0.1..0.5).contains(&off.y)
        });
        if on {
            self.reached = true;
            log::info!("maze: out in {:.1} s!", cx.time() - self.began);
            if let Some(mesh) = cx.get::<MeshDraw>(me) {
                cx.set(me, MeshDraw { color: Vec4::new(0.2, 1.0, 0.4, 1.0), ..mesh.clone() });
            }
        }
    }
}

/// Under a [`Goal`]: a ring pulsing over it until it's reached. An entity of its own, each player's
/// (`Client`): the goal is the host's, whose behaviours don't run at the others'.
#[behaviour]
#[derive(Copy, Debug, Default)]
pub struct GoalRing {}

#[behaviour]
impl GoalRing {
    #[on(tick)]
    fn pulse(&mut self, cx: &mut Cx) {
        let Some(goal) = cx.parent(cx.me()) else { return };
        if cx.get::<Goal>(goal).is_none_or(|goal| goal.reached) {
            return;
        }
        let Some(pad) = cx.world(goal).map(|w| w.w_axis.truncate()) else { return };
        let pulse = 0.5 + 0.5 * (cx.time() as f32 * 4.0).sin();
        let color = Vec4::new(1.0, 0.8, 0.2, 1.0 - 0.6 * pulse);
        cx.draw().circle(pad + Vec3::Y * (0.05 + 0.25 * pulse), Vec3::Y, 0.45, color);
    }
}
