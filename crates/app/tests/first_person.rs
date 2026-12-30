//! okami's first person character with two playing (docs/design/first-person.md in okami):
//! each looks through their own eyes and sees the other's body, and the host sees the guest
//! walk. **Two processes**, as in `network.rs`: a game's registries are the process's.

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use okami_character::{FirstPerson, FirstPersonBody, FirstPersonEyes};
use okami_core::Key;
use okami_ecs::{Entity, Hidden, Parent, PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::Headless;
use okami_sim::ScenePlay;
use okami_visual::View;

/// Which part this process plays, and the port.
const PART: &str = "FIRST_PERSON_PART";
const PORT: &str = "FIRST_PERSON_PORT";
/// Where the scene puts player 2 (z).
const START: f32 = 10.0;
/// The longest a step may take: CI's Windows draws two games on a few processors.
const PATIENCE: Duration = Duration::from_secs(120);

fn until(game: &mut Headless, what: &str, done: impl Fn(&World) -> bool) {
    let start = Instant::now();
    while !done(&game.sim().world()) {
        assert!(start.elapsed() < PATIENCE, "never: {what}");
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// `player`'s character, if it's playing.
fn character(world: &World, player: u32) -> Option<Entity> {
    let mut all = world.storage::<PlayedBy>()?.iter().filter(|(e, by)| by.player == player && world.get::<FirstPerson>(*e).is_some()).map(|(e, _)| e);
    all.next().filter(|&e| !world.is_disabled(e))
}

/// The one whose eyes are looked through is `player`'s, and only its body is hidden.
fn sees_as(world: &World, player: u32) -> bool {
    let Some(own) = character(world, player) else { return false };
    let parent = |e: Entity| world.get::<Parent>(e).map(|p| p.get());
    let eyes: Vec<_> = world.storage::<FirstPersonEyes>().into_iter().flat_map(|s| s.entities().to_vec()).collect();
    let bodies: Vec<_> = world.storage::<FirstPersonBody>().into_iter().flat_map(|s| s.entities().to_vec()).collect();
    eyes.iter().all(|&e| world.get::<View>(e).is_some() == (parent(e) == Some(own)))
        && bodies.iter().all(|&e| world.get::<Hidden>(e).is_some() == (parent(e) == Some(own)))
}

fn walked(world: &World, player: u32) -> f32 {
    character(world, player).and_then(|e| world.get::<WorldTransform>(e)).map_or(0.0, |at| START - at.matrix().w_axis.z)
}

/// It plays the host's scene, not its own from before it joined, and the host hears its input: a key
/// pressed earlier is lost, and is said only once.
fn in_step(world: &World) -> bool {
    world.storage::<ScenePlay>().is_some_and(|plays| plays.iter().any(|(_, play)| play.in_step))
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
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("first-person-{part}"));
    let mut game = Headless::start_networked(&project, app::game, app::controllers, (320, 180), &out, network.parse().unwrap()).unwrap();
    if part == "host" {
        until(&mut game, "it hosts", |world| world.role() == Role::Host { player: 1 } && sees_as(world, 1));
        until(&mut game, "the guest walks here", |world| walked(world, 2) > 2.0);
        assert!(sees_as(&game.sim().world(), 1), "still through one's own eyes");
        assert!(walked(&game.sim().world(), 1).abs() < 0.1, "the guest's keys aren't the host's");
        return;
    }
    until(&mut game, "joined", |world| world.role() == Role::Client { player: 2 } && in_step(world) && sees_as(world, 2));
    game.key(Key::KeyW, true);
    until(&mut game, "it walks", |world| walked(world, 2) > 2.5);
    assert!(walked(&game.sim().world(), 1).abs() < 0.1);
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
fn two_play_each_through_their_own_eyes() {
    if std::env::var(PART).is_ok() {
        return;
    }
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port().to_string();
    let run = |part: &str| {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["part", "--exact", "--nocapture"]).env(PART, part).env(PORT, &port);
        Process(command.env("OKAMI_SCENE", "scenes/first_person.scene.toml").spawn().unwrap())
    };
    let (mut host, mut guest) = (run("host"), run("guest"));
    assert!(host.0.wait().unwrap().success(), "the host");
    assert!(guest.0.wait().unwrap().success(), "the guest");
}
