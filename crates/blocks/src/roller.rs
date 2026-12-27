//! How a player gets about: a behaviour in Rust (okami's docs/design/rust-behaviours.md).

use okami_sim::{Cx, NavAlgorithm, NavCosts, NavSearch, NewTimeline, behaviour};
use okami_visual::glam::{IVec3, Vec3};

use crate::{
    behaviours::{poses, rolls, solid},
    components::{Standing, Way, WayRoll},
    grid::{self, BlockFace},
    signals::Signal,
    ways::Rolls,
};

/// Rolls to the faces it's told to go to. Asked to go where it can't, or while
/// it's on its way, it does nothing: its scene's state machine, `player`, is what knows whether
/// it is (`idle` or not), and whoever wants to know looks at that.
#[behaviour]
#[derive(Debug)]
pub struct Roller {
    /// Seconds, each roll.
    pub roll_time: f32,
}

impl Default for Roller {
    fn default() -> Self {
        Self { roll_time: 0.28 }
    }
}

#[behaviour]
impl Roller {
    /// `to`: a face, as a point ([`BlockFace::to_point`]).
    #[on(Signal::Move)]
    async fn go(&mut self, cx: &mut Cx, to: Vec3) {
        if cx.in_state("player", "idle") != Some(true) {
            return;
        }
        let Some(way) = self.way(cx, to) else { return };
        cx.fire("player", "roll");
        cx.play(way).await;
        cx.fire("player", "land");
    }

    /// The way there, through the level's navigation graph (on the entity tagged
    /// `navigation`) and around the other cubes and their ways
    /// ([`Rolls::Unoccupied`]): one timeline, in the level, that rolls it all
    /// along it and says each face it lands on as it goes (the game paints them).
    fn way(&self, cx: &Cx, to: Vec3) -> Option<NewTimeline> {
        let me = cx.me();
        let level = cx.parent(me)?;
        let (_, turned, at) = cx.world(me)?.to_scale_rotation_translation();
        let costs = Rolls::Unoccupied.begin(cx, &NavSearch { mover: me });
        let (path, _) = cx.find_path(cx.child(level, "navigation")?, at, to, NavAlgorithm::AStar, costs)?;
        let path: Vec<IVec3> = path.iter().map(|&p| grid::cell_at(p)).collect::<Option<_>>()?;
        // (`None` too if it's there already.)
        let rolls = rolls(grid::cell_at(at)?, &path, BlockFace::from_point(to), solid(cx.scene_collision()))?;

        let time = self.roll_time.max(0.01);
        let way = Way {
            from: rolls[0].from,
            rolls: rolls.iter().map(|m| WayRoll { through: m.through(), to: m.to }).collect(),
        };
        let mut timeline = NewTimeline::new(me, level, poses(&rolls, turned, time)).set(0.0, way);
        let faces: Vec<BlockFace> = rolls.iter().map(|m| m.onto()).collect();
        for landed in 1..=faces.len() {
            timeline = timeline.set(time * landed as f32, Standing { landed: faces[..landed].into() });
        }
        Some(timeline)
    }
}
