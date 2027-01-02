//! The maze with two players, each a game (a process) of its own: one digs a wall before the other
//! joins, who digs through another, walks through and pushes the crate behind it. Both games have
//! the same maze, and everything in the same places. (See network.rs, the same for the platformer.)

use std::{
    net::{Ipv4Addr, UdpSocket},
    ops::Range,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use maze::components::{Chase, Falls, Shuttle, Walker};
use okami_core::Key;
use okami_ecs::{Disabled, Entity, PlayedBy, Role, World};
use okami_examples::headless::Headless;
use okami_sim::{CHANGE_SCENE, ChangeScene, KinematicMotion, Prediction, brush::{PaintedVoxels, VoxelGrid}};
use okami_visual::{glam::{IVec3, Vec3}, okami_asset::Transform};

const SIZE: (u32, u32) = (640, 360);

fn start(name: &str, network: String) -> Headless {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    Headless::start_networked(&project, app::game, app::controllers, SIZE, &out, network.parse().unwrap()).unwrap()
}

fn walker(world: &World, number: u32) -> Option<Entity> {
    let mut players = world.storage::<PlayedBy>()?.iter();
    players.find(|(e, p)| p.player == number && world.get::<Walker>(*e).is_some()).map(|(e, _)| e)
}

fn place(game: &Headless, number: u32) -> Vec3 {
    let world = game.sim().world();
    world.get::<Transform>(walker(&world, number).unwrap()).unwrap().translation
}

/// Player `number`'s walker is on, and stands on the floor.
fn stands(game: &Headless, number: u32) -> bool {
    let world = game.sim().world();
    walker(&world, number).is_some_and(|e| {
        world.get::<Disabled>(e).is_none() && world.get::<KinematicMotion>(e).is_some_and(|m| m.grounded)
    })
}

/// The longest a step may take: CI's Windows draws two games on a few processors.
const PATIENCE: Duration = Duration::from_secs(120);

fn until(game: &mut Headless, what: &str, mut done: impl FnMut(&Headless) -> bool) {
    let start = Instant::now();
    while !done(game) {
        if start.elapsed() >= PATIENCE {
            let at = [1, 2].map(|n| place_known(game, n).then(|| place(game, n)));
            panic!("never: {what}; {:?}, players at {at:?}", game.sim().world().role());
        }
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn wait(game: &mut Headless, seconds: f32) {
    let start = Instant::now();
    until(game, "a while", |_| start.elapsed().as_secs_f32() > seconds);
}

/// The camera comes to be over player `number` (it glides after it, and is behind while it walks).
fn watches(game: &mut Headless, number: u32) {
    until(game, "the camera's over its player", |game| {
        let world = game.sim().world();
        let (camera, chase) = world.storage::<Chase>().unwrap().iter().next().unwrap();
        let over = world.get::<Transform>(camera).unwrap().translation - chase.offset;
        over.distance(world.get::<Transform>(walker(&world, number).unwrap()).unwrap().translation) < 0.1
    });
}

/// `OKAMI_SAVE_NETWORK=<folder>`: what each sees, to look at.
fn save(game: &Headless, name: &str) {
    let Some(dir) = std::env::var_os("OKAMI_SAVE_NETWORK") else { return };
    let picture = image::RgbaImage::from_raw(SIZE.0, SIZE.1, game.pixels().unwrap()).unwrap();
    picture.save(PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
}

/// Where the one that joins says where the walkers ended, for it.
fn guests_places() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("network-maze-guest-places.txt")
}

/// The one crate there is, or the elevator.
fn place_of<T: okami_ecs::Component>(game: &Headless) -> Option<Vec3> {
    let world = game.sim().world();
    let (entity, _) = world.storage::<T>()?.iter().next()?;
    Some(world.get::<Transform>(entity)?.translation)
}

/// Whether there's something at `cell` of the maze; and whether something solid is there.
fn wall_at(game: &Headless, cell: IVec3) -> (bool, bool) {
    let world = game.sim().world();
    let (grid, maze) = world.storage::<VoxelGrid>().unwrap().iter().next().unwrap();
    let to_world = world.get::<okami_ecs::WorldTransform>(grid).unwrap().matrix();
    let middle = to_world.transform_point3(maze.centre(cell));
    let solid = world.entities().any(|e| {
        let at = world.get::<okami_ecs::WorldTransform>(e).map(|w| w.matrix().inverse().transform_point3(middle));
        world.get::<okami_sim::Collider>(e).is_some()
            && world.get::<okami_sim::KinematicBody>(e).is_none()
            && at.is_some_and(|at| at.abs().max_element() < 0.5)
    });
    (PaintedVoxels::of(&world, grid).unwrap().kind_at(cell).is_some(), solid)
}

/// Where everything ended, and the maze as it is.
fn places(game: &Headless) -> String {
    let world = game.sim().world();
    let (_, maze) = world.storage::<VoxelGrid>().unwrap().iter().next().unwrap();
    let crates = place_of::<Falls>(game);
    format!("{:?} {:?} {crates:?} {}", place(game, 1), place(game, 2), maze.cells_text())
}

fn press(game: &mut Headless, key: Key) {
    game.key(key, true);
    game.key(key, false);
}

/// `player` walks by `key` until `there`.
fn walk(game: &mut Headless, key: Key, player: u32, there: impl Fn(Vec3) -> bool) {
    game.key(key, true);
    until(game, &format!("walked by {key:?}"), |game| there(place(game, player)));
    game.key(key, false);
    wait(game, 0.3);
}

/// `player` walks to where its x (`axis` 0) or z (2) is in `range`, and stands there. By one key or
/// the other: the host walks it on until it hears the key's up, so a busy machine takes it too far.
fn walk_into(game: &mut Headless, axis: usize, range: Range<f32>, player: u32) {
    let (less, more) = if axis == 0 { (Key::KeyA, Key::KeyD) } else { (Key::KeyW, Key::KeyS) };
    let start = Instant::now();
    loop {
        let at = place(game, player)[axis];
        if range.contains(&at) {
            return;
        }
        assert!(start.elapsed() < PATIENCE, "never in {range:?}, at {at}");
        if at < range.start {
            walk(game, more, player, |at| at[axis] >= range.start);
        } else {
            walk(game, less, player, |at| at[axis] < range.end);
        }
    }
}

/// What the host's player faces where it starts, and what the guest's comes to.
const BY_HOST: IVec3 = IVec3::new(1, 0, 10);
const BY_GUEST: IVec3 = IVec3::new(5, 0, 8);

/// For the test run again as the one that joins: the host's port.
const JOINING: &str = "OKAMI_TEST_JOINING_MAZE";

#[test]
fn two_dig_through_the_maze() {
    match std::env::var(JOINING) {
        Ok(port) => join(&port),
        Err(_) => host(),
    }
}

fn host() {
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut game = start("network-maze-host", format!("host = \"127.0.0.1\"\nport = {port}"));
    until(&mut game, "the menu", |game| !game.sim().world().is_empty());
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/maze.scene.toml")).unwrap();
    until(&mut game, "the first stands", |game| stands(game, 1));
    // Before anybody joins.
    press(&mut game, Key::KeyF);
    until(&mut game, "dug", |game| wall_at(game, BY_HOST) == (false, false));
    let mut guest = Command::new(std::env::current_exe().unwrap())
        .args(["two_dig_through_the_maze", "--exact", "--nocapture"])
        .env(JOINING, port.to_string())
        .spawn()
        .unwrap();
    let mut going = || assert!(guest.try_wait().unwrap().is_none_or(|e| e.success()), "the one that joined failed: its output is above");
    until(&mut game, "the second stands", |game| {
        going();
        stands(game, 2)
    });
    until(&mut game, "the guest dug", |game| {
        going();
        wall_at(game, BY_GUEST) == (false, false)
    });
    // While they walk.
    press(&mut game, Key::KeyG);
    until(&mut game, "built again", |game| wall_at(game, BY_HOST) == (true, true));
    watches(&mut game, 1);
    let mut ended = None;
    until(&mut game, "the guest's done", |_| {
        ended = guest.try_wait().unwrap();
        ended.is_some()
    });
    save(&game, "maze-host");
    assert!(ended.unwrap().success(), "the one that joined failed: its output is above");
    let there = std::fs::read_to_string(guests_places()).unwrap();
    let here = places(&game);
    println!("at the host:  {here}\nat the guest: {there}");
    assert_eq!(here, there, "at the host, and at the guest");
}

fn join(port: &str) {
    let mut game = start("network-maze-guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    until(&mut game, "both stand", |game| [1, 2].iter().all(|&n| place_known(game, n) && stands(game, n)));
    until(&mut game, "the wall that was dug", |game| wall_at(game, BY_HOST) == (false, false));
    let first = place(&game, 1);
    // Before the wall; then through it, to beside the crate.
    walk_into(&mut game, 0, 4.8..5.5, 2);
    walk(&mut game, Key::KeyW, 2, |at| at.z < 8.95);
    assert_eq!(wall_at(&game, BY_GUEST), (true, true));
    press(&mut game, Key::KeyF);
    until(&mut game, "dug", |game| wall_at(game, BY_GUEST) == (false, false));
    walk_into(&mut game, 2, 5.6..6.2, 2);
    let start = place_of::<Falls>(&game).unwrap();
    walk(&mut game, Key::KeyD, 2, |at| at.x > 7.2);
    let end = place_of::<Falls>(&game).unwrap();
    assert!(end.x > start.x + 0.5, "the crate's pushed: from {start} to {end}");
    assert!(place(&game, 1).distance(first) < 1e-3, "its keys walk only its own");
    until(&mut game, "built again", |game| wall_at(game, BY_HOST) == (true, true));
    let low = place_of::<Shuttle>(&game).unwrap().y;
    until(&mut game, "the elevator moves", |game| (place_of::<Shuttle>(game).unwrap().y - low).abs() > 0.3);
    wait(&mut game, 1.5);
    watches(&mut game, 2);
    save(&game, "maze-guest");
    std::fs::write(guests_places(), places(&game)).unwrap();
    let world = game.sim().world();
    let (_, prediction) = world.storage::<Prediction>().unwrap().iter().next().unwrap();
    println!("the guest: {prediction:?}");
    // (Few states on a busy computer: a game too slow for each takes every other. It's how many were right that counts.)
    assert!(prediction.states > 20 && prediction.wrong < prediction.states / 2, "mostly right: {prediction:?}");
}

fn place_known(game: &Headless, number: u32) -> bool {
    walker(&game.sim().world(), number).is_some()
}
