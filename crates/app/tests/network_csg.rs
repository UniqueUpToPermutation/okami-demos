//! The CSG courtyard with two players, each a game (a process) of its own: both walk, one falls
//! into the pit, they push each other, and both games have them in the same places.
//! (See network.rs, the same for the platformer.)

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use maze::components::{Chase, Walker};
use okami_core::Key;
use okami_ecs::{Disabled, Entity, PlayedBy, Role, World};
use okami_examples::headless::Headless;
use okami_sim::{CHANGE_SCENE, ChangeScene, KinematicMotion, Prediction};
use okami_visual::{glam::Vec3, okami_asset::Transform};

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

/// Player `number`'s walker is on, and stands on the courtyard.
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
        assert!(start.elapsed() < PATIENCE, "never: {what}; {:?}", game.sim().world().role());
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn wait(game: &mut Headless, seconds: f32) {
    let start = Instant::now();
    until(game, "a while", |_| start.elapsed().as_secs_f32() > seconds);
}

/// `key` held for a while, then let go.
fn hold(game: &mut Headless, key: Key, seconds: f32) {
    game.key(key, true);
    wait(game, seconds);
    game.key(key, false);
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
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("network-csg-guest-places.txt")
}

fn places(game: &Headless) -> String {
    format!("{:?} {:?}", place(game, 1), place(game, 2))
}

/// For the test run again as the one that joins: the host's port.
const JOINING: &str = "OKAMI_TEST_JOINING_CSG";

#[test]
fn two_walk_the_courtyard() {
    match std::env::var(JOINING) {
        Ok(port) => join(&port),
        Err(_) => host(),
    }
}

fn host() {
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut game = start("network-csg-host", format!("host = \"127.0.0.1\"\nport = {port}"));
    until(&mut game, "the menu", |game| !game.sim().world().is_empty());
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/csg.scene.toml")).unwrap();
    until(&mut game, "the first stands", |game| stands(game, 1));
    let mut guest = Command::new(std::env::current_exe().unwrap())
        .args(["two_walk_the_courtyard", "--exact", "--nocapture"])
        .env(JOINING, port.to_string())
        .spawn()
        .unwrap();
    until(&mut game, "the second stands", |game| stands(game, 2));
    // Into the pit, by the guest's own keys, and out again.
    until(&mut game, "the second's in the pit", |game| place(game, 2).y < -0.5);
    until(&mut game, "the second's out", |game| place(game, 2).y > -0.05 && place(game, 2).x < 2.0);
    // Into one another.
    hold(&mut game, Key::KeyD, 1.2);
    watches(&mut game, 1);
    let mut ended = None;
    until(&mut game, "the guest's done", |_| {
        ended = guest.try_wait().unwrap();
        ended.is_some()
    });
    save(&game, "csg-host");
    assert!(ended.unwrap().success(), "the one that joined failed: its output is above");
    let there = std::fs::read_to_string(guests_places()).unwrap();
    let here = places(&game);
    println!("the walkers at the host:  {here}\nthe walkers at the guest: {there}");
    assert_eq!(here, there, "at the host, and at the guest");
}

fn join(port: &str) {
    let mut game = start("network-csg-guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    until(&mut game, "both stand", |game| [1, 2].iter().all(|&n| place_known(game, n) && stands(game, n)));
    wait(&mut game, 0.5);
    let first = place(&game, 1);
    game.key(Key::KeyD, true);
    until(&mut game, "in the pit", |game| place(game, 2).y < -0.5);
    game.key(Key::KeyD, false);
    assert!(place(&game, 1).distance(first) < 1e-3, "its keys walk only its own");
    wait(&mut game, 0.3);
    // Out again: a jump, and left, up to the first.
    game.key(Key::KeyA, true);
    let mut pressed = false;
    until(&mut game, "out of the pit", |game| {
        // Again whenever it's on the pit's floor.
        pressed = !pressed && stands(game, 2) && place(game, 2).y < -0.5;
        game.key(Key::Space, pressed);
        place(game, 2).y > -0.05 && place(game, 2).x < 1.8
    });
    game.key(Key::KeyA, false);
    hold(&mut game, Key::KeyA, 1.2);
    wait(&mut game, 2.5);
    watches(&mut game, 2);
    save(&game, "csg-guest");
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
