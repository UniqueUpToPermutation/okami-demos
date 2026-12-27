//! Whose cells are whose: a cube has the cell it stands in and, once it sets out, every cell of its way it
//! hasn't left behind. Nobody else's way goes through those.
//!
//! - [`Rolls::Unoccupied`], the game's rule for `find_path`'s `costs`, keeps a way out of the others' cells:
//!   around them, or there's none. The hint shows the way so too.
//! - Two that set out in the same step couldn't know of each other: [`RightOfWay`] stops one before it moves.

use std::collections::HashSet;

use okami_block::{Block, In, Io, Out, Ports};
use okami_ecs::{PlayedBy, Query, Store, TrackControl};
use okami_sim::{BehaviourEnum, BlockContext, NavCosts, NavSearch, StepCost};
use okami_visual::glam::IVec3;

use crate::components::{PlayerState, RollCell, RollEdge, Way};

/// The cells a cube has.
pub fn cells(state: &PlayerState, way: Option<&Way>) -> HashSet<IVec3> {
    let mut cells = HashSet::from([state.cell]);
    if let Some(way) = way {
        let left = way.rolls.iter().position(|roll| roll.to == state.cell).map_or(0, |i| i + 1);
        for roll in &way.rolls[left..] {
            cells.extend([Some(roll.to), roll.through].into_iter().flatten());
        }
    }
    cells
}

/// Whether it has all of its way before it.
fn sets_out(state: &PlayerState, way: Option<&Way>) -> bool {
    way.is_some_and(|way| way.from == state.cell && !way.rolls.is_empty())
}

/// The game's rules for what each roll of a way costs: what the scenes' `find_path` nodes take as `costs`. Add a
/// variant, and what it means below, to have another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Rolls {
    /// Through what no other player's cube is in, or has on its way.
    Unoccupied,
}

impl NavCosts for Rolls {
    fn begin<'a>(self, cx: &BlockContext<'a>, search: &NavSearch) -> StepCost<'a> {
        match self {
            Rolls::Unoccupied => unoccupied(cx, search),
        }
    }
}

fn unoccupied<'a>(cx: &BlockContext<'a>, search: &NavSearch) -> StepCost<'a> {
    let cx = *cx;
    let others = cx.in_scene::<PlayerState>().filter(|(e, _)| *e != search.mover);
    let taken: HashSet<IVec3> = others.flat_map(|(e, state)| cells(state, cx.get::<Way>(e))).collect();
    Box::new(move |step| {
        let to = cx.get::<RollCell>(step.to).map(|node| node.cell);
        let through = cx.get::<RollEdge>(step.edge).and_then(|edge| edge.through);
        let free = to.into_iter().chain(through).all(|cell| !taken.contains(&cell));
        if free { step.cost } else { f32::INFINITY }
    })
}

type PlayerQuery = Query<(PlayerState, Way, Option<PlayedBy>)>;

/// Of cubes that set out in the same step on ways that cross, the one with the lowest player number goes; the
/// others stay where they are.
#[derive(Ports, Default)]
pub struct RightOfWay {
    #[input]
    pub players: In<PlayerQuery>,
    #[output]
    pub ways: Out<Store<Way>>,
    #[output]
    pub control: Out<TrackControl>,
}

#[okami_block::block]
impl Block for RightOfWay {
    fn process(&mut self, io: &Io) {
        for (_, mut players) in io.read(self.players).view().by_scene() {
            // Those on their way already first: whoever set out since went around them.
            players.sort_by_key(|(e, (state, way, by))| (sets_out(state, Some(way)), by.map(|by| by.player), *e));
            let mut taken = HashSet::new();
            for (entity, (state, way, _)) in players {
                let cells = cells(state, Some(way));
                if !sets_out(state, Some(way)) || taken.is_disjoint(&cells) {
                    taken.extend(cells);
                    continue;
                }
                taken.insert(state.cell);
                io.write(self.ways).remove(entity);
                // It was to roll from this step on.
                io.write(self.control).cancel(entity).on(entity).fire("player", "land");
            }
        }
    }
}

/// The nearest of `nodes`' cells to `cell` that isn't `taken` (as near: always the same one).
pub fn nearest_free(cell: IVec3, nodes: impl Iterator<Item = IVec3>, taken: &HashSet<IVec3>) -> Option<IVec3> {
    nodes.filter(|at| !taken.contains(at)).min_by_key(|at| ((*at - cell).length_squared(), at.to_array()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Paint, WayRoll};

    #[test]
    fn a_way_is_ones_own_until_its_left_behind() {
        let at = |x: i32| IVec3::new(x, 0, 0);
        let corner = IVec3::new(2, 1, 0);
        let way = Way {
            from: at(0),
            rolls: vec![WayRoll { through: None, to: at(1) }, WayRoll { through: Some(corner), to: at(2) }],
        };
        let has = |cell: i32| cells(&PlayerState { cell: at(cell), color: Paint::Red }, Some(&way));
        assert_eq!(has(0), HashSet::from([at(0), at(1), corner, at(2)]));
        assert_eq!(has(1), HashSet::from([at(1), corner, at(2)]));
        assert_eq!(has(2), HashSet::from([at(2)]));
        assert_eq!(cells(&PlayerState { cell: at(5), color: Paint::Red }, None), HashSet::from([at(5)]));
    }

    #[test]
    fn the_nearest_free_cell() {
        let nodes = || [0, 1, -1, 2].map(|x| IVec3::new(x, 0, 0)).into_iter();
        let taken = |xs: &[i32]| xs.iter().map(|&x| IVec3::new(x, 0, 0)).collect::<HashSet<_>>();
        assert_eq!(nearest_free(IVec3::ZERO, nodes(), &taken(&[])), Some(IVec3::ZERO));
        assert_eq!(nearest_free(IVec3::ZERO, nodes(), &taken(&[0])), Some(IVec3::NEG_X));
        assert_eq!(nearest_free(IVec3::ZERO, nodes(), &taken(&[0, -1, 1])), Some(IVec3::new(2, 0, 0)));
        assert_eq!(nearest_free(IVec3::ZERO, nodes(), &taken(&[0, -1, 1, 2])), None);
    }
}
