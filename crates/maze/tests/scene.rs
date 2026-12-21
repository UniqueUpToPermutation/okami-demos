//! The maze scene (content/scenes/maze.scene.toml) can be played: its maze
//! reads, the player stands on its `S`, and the goal can be reached.

use std::collections::{HashSet, VecDeque};

use maze::components::Maze;

fn scene() -> toml::Table {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/scenes/maze.scene.toml");
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

fn entity<'a>(scene: &'a toml::Table, name: &str) -> &'a toml::Table {
    let entities = scene["entity"].as_array().unwrap();
    entities.iter().map(|e| e.as_table().unwrap()).find(|e| e["name"].as_str() == Some(name)).unwrap()
}

#[test]
fn the_player_starts_on_s_and_the_goal_can_be_reached() {
    let scene = scene();
    let maze: Maze = entity(&scene, "maze")["Maze"].clone().try_into().unwrap();
    let grid: Vec<Vec<char>> = maze.rows.iter().map(|r| r.chars().collect()).collect();
    let find = |ch: char| {
        let found = grid.iter().enumerate().find_map(|(r, row)| row.iter().position(|&c| c == ch).map(|c| (c, r)));
        found.unwrap_or_else(|| panic!("no {ch:?} in the maze"))
    };
    let start = find('S');
    let at = entity(&scene, "player")["Transform"]["translation"].as_array().unwrap();
    let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).unwrap();
    let (x, z) = (number(&at[0]), number(&at[2]));
    assert_eq!((x as usize, z as usize), start, "the player stands on S");

    // Walking (crates pushed, curbs stepped, ledges jumped) reaches the elevator...
    let cell = |(c, r): (usize, usize)| grid.get(r).and_then(|row| row.get(c)).copied().unwrap_or('#');
    let flood = |from: (usize, usize), through: &dyn Fn(char) -> bool| {
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some((c, r)) = queue.pop_front() {
            for next in [(c + 1, r), (c.wrapping_sub(1), r), (c, r + 1), (c, r.wrapping_sub(1))] {
                if through(cell(next)) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    };
    let walked = flood(start, &|ch| !"#HG".contains(ch));
    let elevator = find('E');
    assert!(walked.contains(&elevator), "the elevator can be walked to");
    // ...which rises beside the plateau the goal is on.
    let (c, r) = elevator;
    let beside = [(c + 1, r), (c - 1, r), (c, r + 1), (c, r - 1)].into_iter().find(|&n| "HG".contains(cell(n))).unwrap();
    assert!(flood(beside, &|ch| "HG".contains(ch)).contains(&find('G')), "the goal is on that plateau");
}
