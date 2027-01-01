//! Two players who touch, over a network that takes its time and loses some: one stands on the other's
//! head while that one runs and jumps, then the other way round, and they run into each other. In the
//! window of **each**, whoever stands on somebody is drawn on their head all the while, and nobody is in
//! anybody (okami's docs/design/multiplayer.md §6, "Players who touch").
//!
//! Two processes, as in `network.rs`: the test runs itself again as the one that joins.

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use okami_core::Key;
use okami_ecs::{Disabled, Entity, PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::Headless;
use okami_sim::{CHANGE_SCENE, ChangeScene, KinematicMotion};
use okami_visual::{glam::Vec3, okami_asset::Transform};
use platformer::components::Runner;

/// The longest anything may take: CI's Windows draws two games on a few processors.
const PATIENCE: Duration = Duration::from_secs(120);

/// How high a runner's feet are over those of the one whose head it's on.
const ON_THE_HEAD: f32 = 1.01;

fn tmp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("network-players-{name}"))
}

fn start(name: &str, network: String) -> Headless {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Both ways: a round trip takes 100 to 120 ms.
    let network = format!("{network}\n[pretend]\ndelay = 50.0\njitter = 10.0\nloss = 2.0");
    Headless::start_networked(&project, app::game, app::controllers, (64, 36), &tmp(name), network.parse().unwrap()).unwrap()
}

/// Player `number`'s runner.
fn runner(world: &World, number: u32) -> Option<Entity> {
    let mut players = world.storage::<PlayedBy>()?.iter();
    players.find(|(e, p)| p.player == number && world.get::<Runner>(*e).is_some()).map(|(e, _)| e)
}

/// Whether `up`'s runner stands on `down`'s head, as this program's sim has it.
fn stands_on(game: &Headless, up: u32, down: u32) -> bool {
    let world = game.sim().world();
    let (up, down) = (runner(&world, up), runner(&world, down));
    up.and_then(|up| world.get::<KinematicMotion>(up)).is_some_and(|m| m.ground.is_some() && m.ground == down)
}

/// Where player `number`'s runner is drawn, in the picture there is now.
fn drawn(game: &Headless, number: u32) -> Vec3 {
    let runner = runner(&game.sim().world(), number).unwrap();
    game.scene().world().shown::<WorldTransform>(runner).unwrap().matrix().w_axis.truncate()
}

/// Run `game` until `done`.
fn until(game: &mut Headless, what: &str, mut done: impl FnMut(&Headless) -> bool) {
    let start = Instant::now();
    while !done(game) {
        assert!(start.elapsed() < PATIENCE, "never: {what}");
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn wait(game: &mut Headless, seconds: f32, each: &mut dyn FnMut(&Headless)) {
    let start = Instant::now();
    until(game, "a while", |game| {
        each(game);
        start.elapsed().as_secs_f32() > seconds
    });
}

fn hold(game: &mut Headless, key: Key, seconds: f32, each: &mut dyn FnMut(&Headless)) {
    game.key(key, true);
    wait(game, seconds, each);
    game.key(key, false);
    wait(game, 0.3, each);
}

/// Something one program has done, for the other.
fn say(what: &str) {
    std::fs::write(tmp(what), "").unwrap();
}

fn is_said(what: &str) -> bool {
    tmp(what).exists()
}

/// What's drawn of one runner on another's head.
struct Ride {
    /// The one on top, and the one under them.
    players: (u32, u32),
    pictures: usize,
    /// The furthest it was drawn from standing there, and how high and far along the other got.
    off: Vec3,
    highest: f32,
    along: (f32, f32),
}

impl Ride {
    fn new(up: u32, down: u32) -> Self {
        Self { players: (up, down), pictures: 0, off: Vec3::ZERO, highest: f32::MIN, along: (f32::MAX, f32::MIN) }
    }

    fn look(&mut self, game: &Headless) {
        let (up, down) = (drawn(game, self.players.0), drawn(game, self.players.1));
        self.pictures += 1;
        self.off = self.off.max((up - down - Vec3::Y * ON_THE_HEAD).abs());
        self.highest = self.highest.max(down.y);
        self.along = (self.along.0.min(down.x), self.along.1.max(down.x));
    }

    /// It was on their head in every picture, though they ran and jumped.
    fn check(&self, window: &str) {
        let Self { players: (up, down), pictures, off, highest, along } = self;
        println!("{window}: {up} on {down}: {pictures} pictures, off by {off} at most; up to {highest}, from {} to {}", along.0, along.1);
        assert!(*highest > 3.2 && along.1 - along.0 > 1.0, "{window}: player {down} didn't jump and run");
        assert!(off.x < 0.35 && off.y < 0.35, "{window}: player {up} was drawn {off} off player {down}'s head");
    }
}

/// For the test run again as the one that joins: the host's port.
const JOINING: &str = "OKAMI_TEST_JOINING_PLAYERS";

#[test]
fn players_who_touch_are_drawn_touching() {
    match std::env::var(JOINING) {
        Ok(port) => join(&port),
        Err(_) => host(),
    }
}

/// Runs and jumps, somebody on its head: to the right, back, and up.
fn run_and_jump(game: &mut Headless, each: &mut dyn FnMut(&Headless)) {
    hold(game, Key::KeyD, 0.3, each);
    hold(game, Key::KeyA, 0.3, each);
    hold(game, Key::Space, 0.3, each);
    wait(game, 0.8, each);
}

/// Player `up` put on player `down`'s head, by the host.
fn put(game: &mut Headless, up: u32, down: u32) {
    {
        let mut world = game.sim().world_mut();
        let (up, down) = (runner(&world, up).unwrap(), runner(&world, down).unwrap());
        let at = world.get::<Transform>(down).unwrap().translation + Vec3::Y * (ON_THE_HEAD + 0.05);
        world.get_mut::<Transform>(up).unwrap().translation = at;
    }
    until(game, "one on the other's head", |game| stands_on(game, up, down));
}

/// The nearest the two are drawn to each other, while at the same height.
fn apart(game: &Headless, nearest: &mut f32) {
    let gap = drawn(game, 1) - drawn(game, 2);
    if gap.y.abs() < 0.2 {
        *nearest = nearest.min(gap.x.abs());
    }
}

fn host() {
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut game = start("host", format!("host = \"127.0.0.1\"\nport = {port}"));
    for another_runs in ["guest-is-ready", "host-is-up", "guest-has-jumped", "guest-is-up", "guest-is-ready-again", "host-has-jumped", "host-is-beside", "guest-has-pushed"] {
        let _ = std::fs::remove_file(tmp(another_runs));
    }
    let mut guest = Command::new(std::env::current_exe().unwrap())
        .args(["players_who_touch_are_drawn_touching", "--exact", "--nocapture"])
        .env(JOINING, port.to_string())
        .spawn()
        .unwrap();
    let mut guest_said = |game: &mut Headless, what: &str, each: &mut dyn FnMut(&Headless)| {
        until(game, what, |game| {
            each(game);
            assert!(!guest.try_wait().unwrap().is_some_and(|ended| !ended.success()), "the one that joined failed: its output is above");
            is_said(what)
        });
    };
    until(&mut game, "the menu", |game| !game.sim().world().is_empty());
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/platformer.scene.toml")).unwrap();
    guest_said(&mut game, "guest-is-ready", &mut |_| ());

    // The host's on the guest's head.
    put(&mut game, 1, 2);
    say("host-is-up");
    let mut ride = Ride::new(1, 2);
    guest_said(&mut game, "guest-has-jumped", &mut |game| ride.look(game));
    ride.check("the host's window");

    // The guest's on the host's.
    put(&mut game, 2, 1);
    say("guest-is-up");
    guest_said(&mut game, "guest-is-ready-again", &mut |_| ());
    let mut ride = Ride::new(2, 1);
    run_and_jump(&mut game, &mut |game| ride.look(game));
    say("host-has-jumped");
    ride.check("the host's window");

    // Side by side: the guest runs into the host.
    {
        let mut world = game.sim().world_mut();
        for (number, x) in [(1, 3.5), (2, 1.5)] {
            let runner = runner(&world, number).unwrap();
            world.get_mut::<Transform>(runner).unwrap().translation = Vec3::new(x, 2.02, 0.0);
        }
    }
    say("host-is-beside");
    let mut nearest = f32::MAX;
    guest_said(&mut game, "guest-has-pushed", &mut |game| apart(game, &mut nearest));
    println!("the host's window: {nearest} apart");
    assert!(nearest > 0.5, "the host's window: in one another, {nearest} apart");
    until(&mut game, "the guest's done", |_| guest.try_wait().unwrap().is_some());
    assert!(guest.wait().unwrap().success(), "the one that joined failed: its output is above");
}

fn join(port: &str) {
    let mut game = start("guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    until(&mut game, "both runners", |game| {
        let world = game.sim().world();
        runner(&world, 2).is_some_and(|e| world.get::<Disabled>(e).is_none() && world.get::<KinematicMotion>(e).is_some())
    });
    say("guest-is-ready");

    until(&mut game, "the host's runner is put up", |_| is_said("host-is-up"));
    until(&mut game, "the host's runner on its head", |game| stands_on(game, 1, 2));
    wait(&mut game, 0.5, &mut |_| ());
    let mut ride = Ride::new(1, 2);
    run_and_jump(&mut game, &mut |game| ride.look(game));
    ride.check("the guest's window");
    say("guest-has-jumped");

    until(&mut game, "it's put up", |_| is_said("guest-is-up"));
    until(&mut game, "on the host's runner's head", |game| stands_on(game, 2, 1));
    wait(&mut game, 0.5, &mut |_| ());
    say("guest-is-ready-again");
    let mut ride = Ride::new(2, 1);
    until(&mut game, "the host's has jumped", |game| {
        ride.look(game);
        is_said("host-has-jumped")
    });
    ride.check("the guest's window");

    until(&mut game, "beside each other", |_| is_said("host-is-beside"));
    wait(&mut game, 1.0, &mut |_| ());
    let (from, mut nearest) = (drawn(&game, 1).x, f32::MAX);
    hold(&mut game, Key::KeyD, 0.5, &mut |game| apart(game, &mut nearest));
    let to = drawn(&game, 1).x;
    println!("the guest's window: {nearest} apart, pushed from {from} to {to}");
    assert!(nearest < 0.9, "it never got there: {nearest} apart");
    assert!(nearest > 0.5, "the guest's window: in one another, {nearest} apart");
    say("guest-has-pushed");
}
