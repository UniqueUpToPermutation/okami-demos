//! Where the player can roll to, as okami's navigation graph: what the
//! player's behaviour (`find_path`) and the place under the mouse
//! ([`controller`](crate::controller)) find their way through.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use okami_block::{Block as OkamiBlock, In, Io, Out, Ports};
use okami_ecs::{Despawn, Entity, Parent, Query, Spawn, Store, WorldTransform};
use okami_sim::{NavEdge, NavGraph, NavNode};
use okami_visual::{
    Transform,
    glam::{IVec3, Mat4},
};

use crate::{
    components::{Block, RollCell, RollCells, RollEdge, RollGraph},
    grid::{self, Face},
    level::cell_of,
};

/// Makes each [`RollGraph`]'s entity a [`NavGraph`] of every way to roll over its own scene's blocks
/// ([`roll_graph`]), its nodes and edges entities under it. When a block comes, goes or moves, those that
/// changed are made or taken away; the others stay as they are, with whatever is on them. The cells a scene's
/// graphs were made from are a [`RollCells`] on its root.
#[derive(Ports, Default)]
pub struct Navigation {
    #[input]
    pub blocks: In<Query<(Block, WorldTransform)>>,
    #[input]
    pub graphs: In<Query<(RollGraph, Option<WorldTransform>)>>,
    #[input]
    pub nodes: In<Query<(RollCell,)>>,
    #[input]
    pub edges: In<Query<(RollEdge,)>>,
    #[input]
    pub made: In<Query<(RollCells,)>>,
    // (Worked out from the blocks: each program its own, made whenever they're heard of.)
    #[output(initial = Spawn::derived())]
    pub spawn: Out<Spawn>,
    #[output(initial = Despawn::derived())]
    pub despawn: Out<Despawn>,
    #[output(initial = Store::derived())]
    pub parents: Out<Store<Parent>>,
    #[output(initial = Store::derived())]
    pub transforms: Out<Store<Transform>>,
    #[output(initial = Store::derived())]
    pub set_graphs: Out<Store<NavGraph>>,
    #[output(initial = Store::derived())]
    pub set_nodes: Out<Store<NavNode>>,
    #[output(initial = Store::derived())]
    pub set_edges: Out<Store<NavEdge>>,
    #[output(initial = Store::derived())]
    pub set_cells: Out<Store<RollCell>>,
    #[output(initial = Store::derived())]
    pub set_rolls: Out<Store<RollEdge>>,
    #[output(initial = Store::derived())]
    pub set_made: Out<Store<RollCells>>,
}

#[okami_block::block]
impl OkamiBlock for Navigation {
    fn process(&mut self, io: &Io) {
        let (blocks, graphs, made) = (io.read(self.blocks), io.read(self.graphs), io.read(self.made));
        let (nodes, edges) = (io.read(self.nodes), io.read(self.edges));
        let (blocks, made) = (blocks.view(), made.view());
        let have: HashSet<Entity> = nodes.view().iter().map(|(_, (node,))| node.graph).collect();
        for (scene, graphs) in graphs.view().by_scene() {
            let cells: BTreeSet<[i32; 3]> = blocks.in_scene(scene).map(|(_, (_, world))| cell_of(world).to_array()).collect();
            let changed = made.get(scene).is_none_or(|(m,)| m.cells != cells);
            for (graph, (_, placed)) in graphs {
                // (A dump saves the cells it was made from, not what was made.)
                if changed || (!cells.is_empty() && !have.contains(&graph)) {
                    let had_nodes = nodes.view().iter().filter(|(_, (n,))| n.graph == graph).map(|(e, (n,))| (n.cell.to_array(), e)).collect();
                    let had_edges = edges.view().iter().filter(|(_, (r,))| r.graph == graph).map(|(e, (r,))| (r.cells.map(|c| c.to_array()), e)).collect();
                    let placed = placed.map_or(Mat4::IDENTITY, |w| w.matrix());
                    self.make(io, graph, placed, &roll_graph(&cells), had_nodes, had_edges);
                }
            }
            if changed {
                io.write(self.set_made).set(scene, RollCells { cells });
            }
        }
    }
}

impl Navigation {
    /// Make `graph` (at `placed`) what `rolls` says, from the nodes and edges it has.
    fn make(
        &self,
        io: &Io,
        graph: Entity,
        placed: Mat4,
        rolls: &RollMap,
        mut had_nodes: HashMap<[i32; 3], Entity>,
        mut had_edges: HashMap<[[i32; 3]; 2], Entity>,
    ) {
        let back = placed.inverse();
        let spawn = || {
            let entity = io.write(self.spawn).spawn();
            io.write(self.parents).set(entity, Parent::new(graph));
            entity
        };
        io.write(self.set_graphs).set(graph, NavGraph {});
        let mut nodes = HashMap::new();
        for &cell in &rolls.cells {
            let node = had_nodes.remove(&cell).unwrap_or_else(|| {
                let node = spawn();
                let at = back.transform_point3(IVec3::from(cell).as_vec3());
                io.write(self.transforms).set(node, Transform::from_translation(at));
                io.write(self.set_nodes).set(node, NavNode {});
                io.write(self.set_cells).set(node, RollCell { graph, cell: cell.into() });
                node
            });
            nodes.insert(cell, node);
        }
        for (&cells, &through) in &rolls.joined {
            if had_edges.remove(&cells).is_none() {
                let edge = spawn();
                io.write(self.set_edges).set(edge, NavEdge { a: nodes[&cells[0]], b: nodes[&cells[1]], cost: Some(1.0) });
                io.write(self.set_rolls).set(edge, RollEdge { graph, cells: cells.map(IVec3::from), through });
            }
        }
        for gone in had_nodes.into_values().chain(had_edges.into_values()) {
            io.write(self.despawn).despawn(gone);
        }
    }
}

/// Every way to roll over some blocks ([`roll_graph`]).
#[derive(Debug, Default, PartialEq)]
pub struct RollMap {
    /// The empty cells beside a block.
    pub cells: BTreeSet<[i32; 3]>,
    /// Those a roll apart (the lesser first), and the empty cell it swings through, if any: the same both ways.
    pub joined: BTreeMap<[[i32; 3]; 2], Option<IVec3>>,
}

/// Every way to roll over blocks at `blocks`: each empty cell beside a block, joined to those a roll away.
/// Every roll costs 1, over an edge too (its cells are further apart): the shortest way is the fewest rolls.
pub fn roll_graph(blocks: &BTreeSet<[i32; 3]>) -> RollMap {
    let solid = |cell: IVec3| blocks.contains(&cell.to_array());
    let beside = blocks.iter().flat_map(|&b| Face::ALL.map(|face| IVec3::from(b) + face.normal()));
    let cells: BTreeSet<[i32; 3]> = beside.filter(|&cell| !solid(cell)).map(|cell| cell.to_array()).collect();
    let mut joined = BTreeMap::new();
    for &from in &cells {
        for m in grid::moves(from.into(), solid) {
            // Back is the same roll the other way: one edge for both.
            let to = m.to.to_array();
            if from < to && cells.contains(&to) {
                joined.insert([from, to], m.through());
            }
        }
    }
    RollMap { cells, joined }
}

#[cfg(test)]
mod tests {
    use super::*;
    use okami_ecs::World;
    use okami_sim::NavIndex;
    use okami_visual::glam::Vec3;

    /// A 3×1×3 floor at y = 0, and a wall block at (1, 1, 0).
    fn level() -> BTreeSet<[i32; 3]> {
        let floor = (-1..=1).flat_map(|x| (-1..=1).map(move |z| [x, 0, z]));
        floor.chain([[1, 1, 0]]).collect()
    }

    /// The graph as it's searched.
    fn index(blocks: &BTreeSet<[i32; 3]>) -> NavIndex {
        let (mut world, map) = (World::new(), roll_graph(blocks));
        let nodes: HashMap<[i32; 3], Entity> = map.cells.iter().map(|&cell| (cell, world.spawn())).collect();
        let edges = map.joined.keys().map(|c| (world.spawn(), NavEdge { a: nodes[&c[0]], b: nodes[&c[1]], cost: Some(1.0) }));
        NavIndex::new(nodes.iter().map(|(&cell, &e)| (e, IVec3::from(cell).as_vec3())), edges)
    }

    fn way(from: Vec3, to: Vec3) -> Vec<Vec3> {
        let graph = index(&level());
        let way = graph.find_path(Mat4::IDENTITY, from, to, okami_sim::NavAlgorithm::AStar, |step| step.cost).unwrap();
        assert_eq!(way.cost, way.nodes.len() as f32 - 1.0, "each roll costs 1");
        way.nodes.iter().map(|&n| graph.nodes()[n].1).collect()
    }

    #[test]
    fn the_shortest_way_goes_around_corners() {
        let (from, under) = (Vec3::new(-1.0, 1.0, 0.0), Vec3::new(-1.0, -1.0, 0.0));
        // Over the edge to the side, then over the next to underneath.
        assert_eq!(way(from, under), [from, Vec3::new(-2.0, 0.0, 0.0), under]);
        assert_eq!(way(from, from), [from]);
    }

    #[test]
    fn a_face_leads_to_the_cell_against_it() {
        // Every cell's faces, as `face_at` gives them.
        let blocks = level();
        let graph = index(&blocks);
        for &(_, node) in graph.nodes() {
            for face in grid::contacts(node.as_ivec3(), |c| blocks.contains(&c.to_array())) {
                let nearest = graph.nearest(Mat4::IDENTITY, face.to_point()).unwrap();
                assert_eq!(graph.nodes()[nearest].1, node, "{face:?}");
            }
        }
    }

    #[test]
    fn its_edges_are_the_rolls_both_ways() {
        let blocks = level();
        let solid = |c: IVec3| blocks.contains(&c.to_array());
        let graph = index(&blocks);
        let cell = |n: usize| graph.nodes()[n].1.as_ivec3();
        let rolls = |from: IVec3, to: IVec3| grid::moves(from, solid).iter().any(|m| m.to == to);
        for a in 0..graph.nodes().len() {
            for b in (0..graph.nodes().len()).filter(|&b| b != a) {
                let one = graph.path_between(a, b, okami_sim::NavAlgorithm::AStar, |step| step.cost).is_some_and(|w| w.cost == 1.0);
                assert_eq!(one, rolls(cell(a), cell(b)), "{} to {}", cell(a), cell(b));
            }
        }
    }

    #[test]
    fn a_roll_over_an_edge_swings_through_the_corner_either_way() {
        let map = roll_graph(&level());
        assert_eq!(map.joined[&[[-2, 0, 0], [-1, 1, 0]]], Some(IVec3::new(-2, 1, 0)));
        assert_eq!(map.joined[&[[-1, 1, 0], [-1, 1, 1]]], None);
        // The same cell, whichever way it goes.
        let blocks = level();
        for (cells, through) in &map.joined {
            let [from, to] = cells.map(IVec3::from);
            for (from, to) in [(from, to), (to, from)] {
                let moves = grid::moves(from, |c| blocks.contains(&c.to_array()));
                assert!(moves.iter().filter(|m| m.to == to).all(|m| m.through() == *through), "{from} to {to}");
            }
        }
    }
}
