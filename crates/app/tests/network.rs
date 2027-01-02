//! Two games of this project playing together over the network, on one computer: the
//! one that joins follows the host from the menu into the platformer, and both have
//! both runners. **Two processes**, as real players have: assets loaded are the process's
//! ([`okami_visual::okami_asset::registry`]), so two games in one would share them. The
//! test runs itself again as the one that joins.

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use okami_ecs::{Disabled, PlayedBy, Role};
use okami_examples::headless::Headless;
use okami_sim::{CHANGE_SCENE, ChangeScene, Prediction};
use okami_core::Key;
use okami_visual::{glam::{Vec3, Vec4}, okami_asset::Transform, sprite::SpriteDraw};
use platformer::components::{Coin, Level, Runner};

const SIZE: (u32, u32) = (320, 180);

fn start(name: &str, network: String) -> Headless {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    Headless::start_networked(&project, app::game, app::controllers, SIZE, &out, network.parse().unwrap()).unwrap()
}

/// The runners there are, by their players' numbers, and whether each is on.
fn runners(game: &Headless) -> Vec<(u32, bool)> {
    let world = game.sim().world();
    let players = world.storage::<PlayedBy>().into_iter().flat_map(|s| s.iter());
    let mut runners: Vec<(u32, bool)> = players
        .filter(|(e, _)| world.get::<Runner>(*e).is_some())
        .map(|(e, p)| (p.player, world.get::<Disabled>(e).is_none()))
        .collect();
    runners.sort_unstable();
    runners
}

/// Whether `game` has the first two runners on and the others off, and has drawn the
/// second in its own colour.
fn has_both(game: &Headless) -> bool {
    let world = game.scene().world();
    let looks = world.storage::<SpriteDraw>().into_iter().flat_map(|s| s.iter());
    let tinted = looks.filter(|(_, look)| look.color != Vec4::ONE).count();
    runners(game) == [(1, true), (2, true), (3, false), (4, false)] && tinted == 1
}

/// Where the host's runner is.
fn hosts_runner(game: &Headless) -> Option<Vec3> {
    place(game, 1)
}

/// Where player `number`'s runner is.
fn place(game: &Headless, number: u32) -> Option<Vec3> {
    let world = game.sim().world();
    let mut players = world.storage::<PlayedBy>()?.iter().filter(|(e, p)| p.player == number && world.get::<Runner>(*e).is_some());
    world.get::<Transform>(players.next()?.0).map(|t| t.translation)
}

/// How many of the level's coins are taken.
fn taken(game: &Headless) -> usize {
    let world = game.sim().world();
    let levels = world.storage::<Level>().into_iter().flat_map(|s| s.iter());
    levels.map(|(_, level)| level.taken.len()).sum()
}

/// How many coins there are.
fn coins(game: &Headless) -> usize {
    game.sim().world().storage::<Coin>().map_or(0, |s| s.len())
}

/// The longest a step may take: CI's Windows draws two games on a few processors.
const PATIENCE: Duration = Duration::from_secs(120);

/// Run `game` until `done`.
fn until(game: &mut Headless, what: &str, mut done: impl FnMut(&Headless) -> bool) {
    let start = Instant::now();
    while !done(game) {
        assert!(start.elapsed() < PATIENCE, "never: {what}; {:?}, {:?}, {:?}, frame {:?}", runners(game), game.sim().world().role(), hosts_runner(game), game.sim().world().frame());
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// `OKAMI_SAVE_NETWORK=<folder>`: what each sees, to look at.
fn save(game: &mut Headless, name: &str) {
    let Some(dir) = std::env::var_os("OKAMI_SAVE_NETWORK") else { return };
    let start = Instant::now();
    until(game, "a moment more", |_| start.elapsed() > Duration::from_millis(500));
    let picture = image::RgbaImage::from_raw(SIZE.0, SIZE.1, game.pixels().unwrap()).unwrap();
    picture.save(PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
}

/// Where the one that joins says where the runners ended, for it.
fn guests_places() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("network-guest-places.txt")
}

/// There once the one that joins has seen where everybody starts: the host's runner stands still till then.
fn guest_is_ready() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("network-guest-is-ready")
}

/// Where both runners are.
fn places(game: &Headless) -> String {
    format!("{:?} {:?}", place(game, 1).unwrap(), place(game, 2).unwrap())
}

/// `key` held for a while, then let go.
fn hold(game: &mut Headless, key: Key) {
    let pressed = Instant::now();
    game.key(key, true);
    until(game, "a second and a half", |_| pressed.elapsed() > Duration::from_millis(1500));
    game.key(key, false);
}

/// For the test run again as the one that joins: the host's port.
const JOINING: &str = "OKAMI_TEST_JOINING";

#[test]
fn the_second_player_is_in_both_games() {
    match std::env::var(JOINING) {
        Ok(port) => join(&port),
        Err(_) => host(),
    }
}

fn host() {
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut game = start("network-host", format!("host = \"127.0.0.1\"\nport = {port}"));
    let this = std::env::current_exe().unwrap();
    let _ = std::fs::remove_file(guest_is_ready()); // another run's
    let mut guest = Command::new(this)
        .args(["the_second_player_is_in_both_games", "--exact", "--nocapture"])
        .env(JOINING, port.to_string())
        .spawn()
        .unwrap();
    // From the menu, once they're here: they follow.
    let someone = |game: &Headless| !game.sim().world().is_empty();
    until(&mut game, "the menu", someone);
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/platformer.scene.toml")).unwrap();
    until(&mut game, "both runners at the host's", has_both);
    until(&mut game, "the guest's ready", |_| guest_is_ready().exists());
    // It runs to the first coin: the guest sees it go.
    let (start, all) = (hosts_runner(&game).unwrap(), coins(&game));
    // Over the second runner, which stands in the way, onto the bricks: the first coin is there.
    game.key(Key::Space, true);
    game.key(Key::KeyD, true);
    until(&mut game, "above the second runner", |game| hosts_runner(game).unwrap().y > 3.4);
    game.key(Key::Space, false);
    until(&mut game, "the host's runner takes a coin", |game| taken(game) > 0 && coins(game) < all);
    game.key(Key::KeyD, false);
    assert!(hosts_runner(&game).unwrap().x > start.x + 1.0);
    save(&mut game, "host");
    // The guest's goes left, by its own keys, and stands where it does over there.
    let start = place(&game, 2).unwrap();
    // (Less far than over there, if the press came too late for its tick: the guest is put right.)
    until(&mut game, "the guest's runner goes", |game| place(game, 2).unwrap().x < start.x - 0.5);
    // Into one another: each guesses what the other does, and the host says what's so.
    hold(&mut game, Key::KeyA);
    let mut ended = None;
    until(&mut game, "the guest's done", |_| {
        ended = guest.try_wait().unwrap();
        ended.is_some()
    });
    assert!(ended.unwrap().success(), "the one that joined failed: its output is above");
    until(&mut game, "the second player's gone", |game| runners(game)[1] == (2, false));
    let there = std::fs::read_to_string(guests_places()).unwrap();
    let here = places(&game);
    println!("the runners at the host:  {here}\nthe runners at the guest: {there}");
    assert_eq!(here, there, "at the host, and at the guest");
}

fn join(port: &str) {
    let mut game = start("network-guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    // Its own way out of the menu leads nowhere: the host decides.
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/maze.scene.toml")).unwrap();
    until(&mut game, "both runners at the guest's", has_both);
    // Where the scene puts it, with all the level's there.
    until(&mut game, "the coins", |game| coins(game) > 0);
    let (start, all) = (hosts_runner(&game).unwrap(), coins(&game));
    let mut seen = vec![start.x];
    std::fs::write(guest_is_ready(), "").unwrap();
    until(&mut game, "the host's runner goes, and takes a coin", |game| {
        let x = hosts_runner(game).unwrap().x;
        if seen.last() != Some(&x) {
            seen.push(x);
        }
        taken(game) > 0 && x > start.x + 1.0
    });
    assert!(seen.len() > 5, "step by step, not at once: {seen:?}");
    until(&mut game, "the coin's gone here too", |game| coins(game) < all);
    save(&mut game, "guest");
    let start = place(&game, 2).unwrap();
    game.key(Key::KeyA, true);
    until(&mut game, "its own runner goes", |game| place(game, 2).unwrap().x < start.x - 1.0);
    game.key(Key::KeyA, false);
    let let_go = Instant::now();
    until(&mut game, "it stands", |_| let_go.elapsed() > Duration::from_millis(500));
    // Into the host's, and long enough after for all to be said.
    hold(&mut game, Key::KeyD);
    let let_go = Instant::now();
    until(&mut game, "both stand", |_| let_go.elapsed() > Duration::from_secs(3));
    std::fs::write(guests_places(), places(&game)).unwrap();
    let world = game.sim().world();
    let (_, prediction) = world.storage::<Prediction>().unwrap().iter().next().unwrap();
    println!("the guest: {prediction:?}");
    // (Few states on a busy computer: a game too slow for each takes every other. It's how many were right that counts.)
    assert!(prediction.states > 20 && prediction.wrong < prediction.states / 2, "mostly right: {prediction:?}");
}
