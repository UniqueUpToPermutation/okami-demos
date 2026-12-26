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
use okami_sim::{CHANGE_SCENE, ChangeScene};
use okami_visual::{glam::Vec4, sprite::SpriteDraw};
use platformer::components::Runner;

const SIZE: (u32, u32) = (320, 180);

fn start(name: &str, network: String) -> Headless {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let game = |game: &mut okami_sim::Game<'_>| {
        blocks::game(game)?;
        maze::game(game)?;
        platformer::game(game)
    };
    let controllers = |registry: &mut okami_engine::Registry| {
        maze::controllers(registry);
        platformer::controllers(registry);
    };
    Headless::start_networked(&project, game, controllers, SIZE, &out, network.parse().unwrap()).unwrap()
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

/// Run `game` until `done`.
fn until(game: &mut Headless, what: &str, mut done: impl FnMut(&Headless) -> bool) {
    let start = Instant::now();
    while !done(game) {
        assert!(start.elapsed() < Duration::from_secs(40), "never: {what}; {:?}, {:?}", runners(game), game.sim().world().role());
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
    save(&mut game, "host");
    let mut ended = None;
    until(&mut game, "the guest's done", |_| {
        ended = guest.try_wait().unwrap();
        ended.is_some()
    });
    assert!(ended.unwrap().success(), "the one that joined failed: its output is above");
    until(&mut game, "the second player's gone", |game| runners(game)[1] == (2, false));
}

fn join(port: &str) {
    let mut game = start("network-guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    // Its own way out of the menu leads nowhere: the host decides.
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/maze.scene.toml")).unwrap();
    until(&mut game, "both runners at the guest's", has_both);
    save(&mut game, "guest");
}
