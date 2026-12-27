//! Several cubes in one level: no two ever in the same cell, nor on ways that cross. Around each other if there's
//! a way, or not at all; of two that set out in the same step, one goes; who joins where another is starts beside.

use std::{collections::HashSet, path::PathBuf};

use blocks::{
    components::{Player, PlayerState, RollEdge, RollGraph, Way},
    grid::{BlockFace, Face},
    signals::Signal,
    ways,
};
use okami_ecs::{Disabled, Entity, PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_sim::{BehaviourValue, NavIndex, PLAYERS, PlayerChange, ROLE, SIGNALS, SignalMail, TimelineEnd};
use okami_visual::glam::{IVec3, Vec3};

fn player(world: &World, number: u32) -> Entity {
    let mut players = world.storage::<PlayedBy>().unwrap().iter();
    players.find(|(e, p)| p.player == number && world.get::<Player>(*e).is_some()).unwrap().0
}

fn cell(headless: &Headless, number: u32) -> IVec3 {
    let world = headless.sim().world();
    world.get::<PlayerState>(player(&world, number)).unwrap().cell
}

fn at(headless: &Headless, number: u32) -> Vec3 {
    let world = headless.sim().world();
    world.get::<WorldTransform>(player(&world, number)).unwrap().matrix().w_axis.truncate()
}

/// Send a player's cube to stand on a face, as its click would.
fn go(headless: &Headless, number: u32, face: BlockFace) {
    let to = player(&headless.sim().world(), number);
    headless.send(SIGNALS, SignalMail::to(to, Signal::Move, BehaviourValue::Vec3(face.to_point()), to)).unwrap();
}

fn top(x: i32, z: i32) -> BlockFace {
    BlockFace { block: IVec3::new(x, 0, z), face: Face::PosY }
}

/// The players in the game: whose cells two have at once, and how near the nearest two are.
fn meeting(headless: &Headless) -> (Vec<IVec3>, f32) {
    let world = headless.sim().world();
    let there = [1, 2, 3, 4].map(|n| player(&world, n)).into_iter().filter(|&e| world.get::<Disabled>(e).is_none());
    let mut taken = HashSet::new();
    let mut twice = Vec::new();
    let mut places: Vec<Vec3> = Vec::new();
    let mut nearest = f32::INFINITY;
    for e in there {
        let Some(state) = world.get::<PlayerState>(e) else { continue };
        twice.extend(ways::cells(state, world.get::<Way>(e)).into_iter().filter(|&cell| !taken.insert(cell)));
        let place = world.get::<WorldTransform>(e).unwrap().matrix().w_axis.truncate();
        nearest = places.iter().map(|p| p.distance(place)).fold(nearest, f32::min);
        places.push(place);
    }
    (twice, nearest)
}

/// Step on, nobody ever in another's way.
fn steps(headless: &mut Headless, count: usize) {
    let mut crossed = 0;
    for _ in 0..count {
        headless.round().unwrap();
        let (twice, nearest) = meeting(headless);
        // (Two that set out at once: known a step later.)
        crossed = if twice.is_empty() { 0 } else { crossed + 1 };
        assert!(crossed <= 1, "two in {twice:?}");
        // (Turning in cells side by side, their corners may pass a little closer than their cells are.)
        assert!(nearest > 0.75, "{nearest} apart");
    }
}

#[test]
fn no_two_cubes_share_a_cell() {
    // SAFETY: the only test here, and nothing else runs yet that could read
    // the environment.
    unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/level.scene.toml") };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ways-content");
    let pace = Pace::Rounds { step: STEP, deltas: 2 };
    let mut headless = Headless::start_at(&project, blocks::game, |_| {}, (64, 36), &out, pace).unwrap();
    (0..60).for_each(|_| headless.round().unwrap());
    headless.send(ROLE, Role::Host { player: 1 }).unwrap();
    headless.send(PLAYERS, PlayerChange::Joined(2)).unwrap();
    steps(&mut headless, 20);
    let (one, two) = (IVec3::new(0, 1, 0), IVec3::new(-1, 1, 0));
    assert_eq!((cell(&headless, 1), cell(&headless, 2)), (one, two));

    // Not onto another's cell.
    go(&headless, 1, top(-1, 0));
    steps(&mut headless, 40);
    assert_eq!(cell(&headless, 1), one);
    // Two ways that cross, chosen in the same step: the first player's goes, the second stays and isn't stuck.
    go(&headless, 1, top(-1, 1));
    go(&headless, 2, top(0, 1));
    steps(&mut headless, 60);
    assert_eq!((cell(&headless, 1), cell(&headless, 2)), (top(-1, 1).cell(), two));
    assert!(at(&headless, 2).distance(two.as_vec3()) < 1e-4);
    // Again: around the first, by where it was.
    go(&headless, 2, top(0, 1));
    steps(&mut headless, 5);
    {
        let world = headless.sim().world();
        let way = world.get::<Way>(player(&world, 2)).unwrap();
        assert_eq!(way.rolls.iter().map(|r| r.to).collect::<Vec<_>>(), [one, top(0, 1).cell()]);
    }
    steps(&mut headless, 60);
    assert_eq!(cell(&headless, 2), top(0, 1).cell());

    // The third joins where the first is by now: on the nearest cell that's free, and plays on from there.
    go(&headless, 1, top(1, 0));
    steps(&mut headless, 120);
    assert_eq!(cell(&headless, 1), top(1, 0).cell());
    headless.send(PLAYERS, PlayerChange::Joined(3)).unwrap();
    steps(&mut headless, 20);
    assert_eq!(cell(&headless, 3), one);
    assert!(at(&headless, 3).distance(one.as_vec3()) < 1e-4);

    // All four, everywhere at once.
    headless.send(PLAYERS, PlayerChange::Joined(4)).unwrap();
    steps(&mut headless, 20);
    let faces: Vec<BlockFace> = {
        let world = headless.sim().world();
        let graph = world.storage::<RollGraph>().unwrap().entities()[0];
        let index = world.get::<NavIndex>(graph).unwrap();
        assert_eq!(index.edges().len(), world.storage::<RollEdge>().unwrap().len());
        let blocks: HashSet<IVec3> =
            world.storage::<blocks::components::Block>().unwrap().iter().map(|(e, _)| blocks::level::cell_of(world.get(e).unwrap())).collect();
        blocks.iter().flat_map(|&block| Face::ALL.map(|face| BlockFace { block, face })).filter(|f| !blocks.contains(&f.cell())).collect()
    };
    let mut faces = faces;
    faces.sort_by_key(|f| (f.block.to_array(), f.face));
    let mut seed = 7u32;
    let mut landed = [0; 4];
    let mut before = [1, 2, 3, 4].map(|n| cell(&headless, n));
    for _ in 0..400 {
        for number in 1..=4 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            go(&headless, number, faces[(seed >> 8) as usize % faces.len()]);
        }
        steps(&mut headless, 7);
        let now = [1, 2, 3, 4].map(|n| cell(&headless, n));
        (0..4).filter(|&i| now[i] != before[i]).for_each(|i| landed[i] += 1);
        before = now;
    }
    assert!(landed.iter().all(|&n| n > 40), "each got about: {landed:?}");
    // Every timeline ended: nobody's stuck.
    steps(&mut headless, 240);
    let world = headless.sim().world();
    assert_eq!(world.storage::<TimelineEnd>().map_or(0, |s| s.len()), 0);
}
