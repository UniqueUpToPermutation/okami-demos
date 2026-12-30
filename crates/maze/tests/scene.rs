//! The maze scene (content/scenes/maze.scene.toml) can be played: its grid
//! reads, the players stand on floor inside it, and the goal can be
//! reached.

use std::collections::{HashSet, VecDeque};

use okami_sim::brush::{BrushSets, PaintedVoxels, VoxelGrid};
use okami_visual::glam::IVec3;

fn scene() -> toml::Table {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/scenes/maze.scene.toml");
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

fn entity<'a>(scene: &'a toml::Table, name: &str) -> &'a toml::Table {
    let entities = scene["entity"].as_array().unwrap();
    entities.iter().map(|e| e.as_table().unwrap()).find(|e| e["name"].as_str() == Some(name)).unwrap()
}

#[test]
fn the_players_start_on_the_floor_and_the_goal_can_be_reached() {
    let scene = scene();
    let maze = entity(&scene, "maze");
    let grid: VoxelGrid = maze["VoxelGrid"].clone().try_into().unwrap();
    let brushes: BrushSets = maze["BrushSets"].clone().try_into().unwrap();
    let grid = PaintedVoxels::new(&grid, Some(&brushes));
    assert!(maze.contains_key("Maze"), "the chunk generator's settings");
    let kind = |(x, z): (i32, i32)| grid.kind_at(IVec3::new(x, 0, z)).map(|k| k.to_string());
    let find = |name: &str| {
        let found = grid.cells.painted().find(|(_, id)| brushes.palette.kind(*id).is_some_and(|k| &**k == name));
        let (cell, _) = found.unwrap_or_else(|| panic!("no {name} in the maze"));
        (cell.x, cell.z)
    };
    // The grid is half a cell back: a cell is centred on its coordinates.
    let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).unwrap();
    let starts = [1, 2, 3, 4].map(|n| {
        let at = entity(&scene, &format!("player {n}"))["Transform"]["translation"].as_array().unwrap();
        (number(&at[0]).round() as i32, number(&at[2]).round() as i32)
    });
    assert_eq!(starts.map(kind), [None, None, None, None], "the players stand on floor");
    assert_eq!(HashSet::from(starts).len(), 4, "each on their own");
    let start = starts[0];

    // Walking (crates pushed, curbs stepped, ledges jumped) reaches the
    // elevator, never leaving the maze (walls all round)...
    let (lo, hi) = grid.cells.painted().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), (c, _)| (lo.min(c), hi.max(c)));
    let flood = |from: (i32, i32), through: &dyn Fn(Option<String>) -> bool| {
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some((x, z)) = queue.pop_front() {
            assert!((lo.x..=hi.x).contains(&x) && (lo.z..=hi.z).contains(&z), "walked out of the maze at {x}, {z}");
            for next in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if through(kind(next)) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    };
    let high = |k: &Option<String>| matches!(k.as_deref(), Some("wall" | "plateau" | "goal"));
    let walked = flood(start, &|k| !high(&k));
    let elevator = find("elevator");
    assert!(starts.iter().all(|s| walked.contains(s)), "each gets to the others");
    assert!(walked.contains(&elevator), "the elevator can be walked to");
    // ...which rises beside the plateau the goal is on.
    let (x, z) = elevator;
    let plateau = |k: &Option<String>| matches!(k.as_deref(), Some("plateau" | "goal"));
    let beside = [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)].into_iter().find(|&n| plateau(&kind(n))).unwrap();
    assert!(flood(beside, &|k| plateau(&k)).contains(&find("goal")), "the goal is on that plateau");
}
