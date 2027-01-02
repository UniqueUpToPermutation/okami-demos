//! The third person demo with two playing: the guest runs to a crystal and takes it, and on both
//! screens it's taken, and the guest's character is where it went. **Two processes**, as in
//! `network.rs`: a game's registries are the process's.

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use okami_character::ThirdPerson;
use okami_core::Key;
use okami_ecs::{PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::Headless;
use okami_sim::{KinematicMotion, ScenePlay};
use okami_visual::glam::Vec3;
use ruins::{Beacon, Crystal};

/// Which part this process plays, and the port.
const PART: &str = "THIRD_PERSON_PART";
const PORT: &str = "THIRD_PERSON_PORT";
/// The longest a step may take: CI's Windows draws two games on a few processors.
const PATIENCE: Duration = Duration::from_secs(120);

fn until(game: &mut Headless, what: &str, done: impl Fn(&World) -> bool) {
    let start = Instant::now();
    while !done(&game.sim().world()) {
        assert!(start.elapsed() < PATIENCE, "never: {what}; the guest is at {}", feet(&game.sim().world(), 2));
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// Where `player`'s character stands; nowhere (far down) if it isn't playing.
fn feet(world: &World, player: u32) -> Vec3 {
    let all = world.storage::<PlayedBy>().into_iter().flat_map(|all| all.iter());
    let mut all = all.filter(|(e, by)| by.player == player && world.get::<ThirdPerson>(*e).is_some() && !world.is_disabled(*e));
    all.find_map(|(e, _)| world.get::<WorldTransform>(e)).map_or(Vec3::NEG_Y * 1e3, |at| at.matrix().w_axis.truncate())
}

/// Holds the key `way` says for where the guest stands, until it says none.
fn steer(game: &mut Headless, way: impl Fn(Vec3) -> Option<Key>) {
    let start = Instant::now();
    let mut held = None;
    loop {
        let at = feet(&game.sim().world(), 2);
        let key = way(at);
        if key != held {
            held.into_iter().for_each(|key| game.key(key, false));
            key.into_iter().for_each(|key| game.key(key, true));
            held = key;
        }
        if key.is_none() {
            return;
        }
        assert!(start.elapsed() < PATIENCE, "never there; the guest is at {at}");
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// The second crystal, among the columns: taken, and come to the beacon.
fn at_the_beacon(world: &World) -> bool {
    let crystals = world.storage::<Crystal>().into_iter().flat_map(|all| all.iter());
    let mut taken = crystals.filter(|(_, c)| c.taken);
    let Some((crystal, which)) = taken.next() else { return false };
    assert!(which.place == 1.0 && taken.next().is_none(), "another: {which:?}");
    let at = world.get::<WorldTransform>(crystal).unwrap().matrix().w_axis.truncate();
    at.with_y(0.0).length() < 2.5 && world.storage::<Beacon>().is_some_and(|all| all.iter().any(|(_, beacon)| beacon.lit > 0.02))
}

/// A game of its own (run by the test below).
#[test]
fn part() {
    let (Ok(part), Ok(port)) = (std::env::var(PART), std::env::var(PORT)) else { return };
    let network = match part.as_str() {
        "host" => format!("host = \"127.0.0.1\"\nport = {port}"),
        _ => format!("join = \"127.0.0.1:{port}\"\npretend = {{ delay = 40, jitter = 10, loss = 2 }}"),
    };
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("third-person-{part}"));
    let mut game = Headless::start_networked(&project, app::game, app::controllers, (160, 90), &out, network.parse().unwrap()).unwrap();
    if part == "host" {
        until(&mut game, "it hosts", |world| world.role() == Role::Host { player: 1 } && feet(world, 1).y > -1.0);
        until(&mut game, "the guest's crystal", at_the_beacon);
        let world = game.sim().world();
        assert!(feet(&world, 2).distance(Vec3::new(11.5, 0.0, 13.0)) < 2.0, "{}", feet(&world, 2));
        assert!(feet(&world, 1).distance(Vec3::new(0.0, 0.1, 16.0)) < 0.2, "the guest's keys aren't the host's");
        return;
    }
    // It plays the host's scene, and the host hears its input.
    let in_step = |world: &World| world.storage::<ScenePlay>().is_some_and(|plays| plays.iter().any(|(_, play)| play.in_step));
    until(&mut game, "joined", |world| world.role() == Role::Client { player: 2 } && in_step(world) && feet(world, 2).y > -1.0);
    until(&mut game, "it stands", |world| world.storage::<KinematicMotion>().is_some_and(|all| all.iter().any(|(_, m)| m.grounded)));
    // Between the columns' rows, then across to it. Steered as a player does, back again if it went
    // too far: how far it runs before a key let go is heard depends on the computer's speed.
    steer(&mut game, |at| match at {
        at if at.z > 13.6 && at.x < 9.2 => Some(Key::KeyD),
        at if at.z > 13.6 && at.x > 10.3 => Some(Key::KeyA),
        at if at.z > 13.6 => Some(Key::KeyW),
        at if at.z < 12.4 => Some(Key::KeyS),
        at if at.x < 10.6 => Some(Key::KeyD),
        _ => None,
    });
    until(&mut game, "its crystal", at_the_beacon);
    // Until the host has seen it.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// Ended with the test, whatever happens.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_guest_takes_a_crystal_and_both_see_it() {
    if std::env::var(PART).is_ok() {
        return;
    }
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port().to_string();
    let run = |part: &str| {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["part", "--exact", "--nocapture"]).env(PART, part).env(PORT, &port);
        Process(command.env("OKAMI_SCENE", "scenes/third_person.scene.toml").spawn().unwrap())
    };
    let (mut host, mut guest) = (run("host"), run("guest"));
    assert!(host.0.wait().unwrap().success(), "the host");
    assert!(guest.0.wait().unwrap().success(), "the guest");
}
