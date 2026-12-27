//! The menu's switch between playing alone and with others, by hand: one game hosts, another types
//! its address and joins it, follows it into a demo, and Esc takes it back to its own menu. **Two processes**, as in
//! `network.rs`. `OKAMI_SAVE_NETWORK=<folder>` saves what each sees.

use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use okami_core::{InputEvent, Key, TextEvent, Timestamp};
use okami_ecs::Role;
use okami_examples::headless::Headless;
use okami_visual::TextString;
use platformer::components::Runner;

const SIZE: (u32, u32) = (1280, 720);
/// A slow network that loses some: a guest is told things while it steps again.
const PRETEND: &str = "pretend = { delay = 60, jitter = 20, loss = 5 }";
const GUEST: &str = "MENU_GUEST_PORT";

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

/// Everything written on the screen.
fn words(game: &Headless) -> Vec<String> {
    let world = game.sim().world();
    world.storage::<TextString>().into_iter().flat_map(|s| s.iter()).map(|(_, t)| t.as_str().to_owned()).collect()
}

fn says(game: &Headless, what: &str) -> bool {
    words(game).iter().any(|line| line.contains(what))
}

fn role(game: &Headless) -> Role {
    game.sim().world().role()
}

fn in_platformer(game: &Headless) -> bool {
    game.sim().world().storage::<Runner>().is_some_and(|s| !s.is_empty())
}

/// Run `game` until `done`.
fn until(game: &mut Headless, what: &str, done: impl Fn(&Headless) -> bool) {
    let start = Instant::now();
    while !done(game) {
        assert!(start.elapsed() < Duration::from_secs(40), "never: {what}; {:?}; {:?}", role(game), words(game));
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn press(game: &mut Headless, key: Key) {
    for pressed in [true, false] {
        game.key(key, pressed);
    }
    game.round().unwrap();
}

fn save(game: &mut Headless, name: &str) {
    let Some(dir) = std::env::var_os("OKAMI_SAVE_NETWORK") else { return };
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2500) {
        game.round().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
    let picture = image::RgbaImage::from_raw(SIZE.0, SIZE.1, game.pixels().unwrap()).unwrap();
    picture.save(PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
}

/// The one that joins (run by the test below, in a process of its own).
#[test]
fn guest() {
    let Ok(port) = std::env::var(GUEST) else { return };
    let mut game = start("menu-guest", PRETEND.into());
    until(&mut game, "the menu", |game| says(game, "Singleplayer") && !says(game, "desktop version"));
    assert_eq!(role(&game), Role::Alone);
    save(&mut game, "1 alone");
    // A slip corrected: typed, taken back.
    press(&mut game, Key::Tab);
    until(&mut game, "with others", |game| says(game, "Type an IP address"));
    for text in ["127", ".0.0.1x"] {
        game.input(InputEvent::Text(TextEvent { time: Timestamp::default(), text: text.into() }));
        game.round().unwrap();
    }
    until(&mut game, "what's typed", |game| says(game, "Join: 127.0.0.1x_"));
    press(&mut game, Key::Backspace);
    until(&mut game, "it's taken back", |game| says(game, "Join: 127.0.0.1_"));
    game.input(InputEvent::Text(TextEvent { time: Timestamp::default(), text: format!(":{port}") }));
    until(&mut game, "what's typed", |game| says(game, &format!("Join: 127.0.0.1:{port}_")));
    save(&mut game, "2 typed");
    // Enter joins, and starts no demo.
    press(&mut game, Key::Enter);
    until(&mut game, "joined", |game| role(game) == Role::Client { player: 2 });
    // The host goes into the platformer, once we're here.
    until(&mut game, "the host's demo", in_platformer);
    (0..60).for_each(|_| game.round().unwrap());
    // Esc: our own menu, hosting again (or trying to: the port may be anybody's).
    press(&mut game, Key::Escape);
    until(&mut game, "our own menu", |game| !in_platformer(game) && says(game, "Singleplayer") && !matches!(role(game), Role::Client { .. }));
    // And alone.
    until(&mut game, "with others still", |game| says(game, "Type an IP address"));
    press(&mut game, Key::Tab);
    until(&mut game, "alone", |game| role(game) == Role::Alone && !says(game, "Type an IP address"));
}

#[test]
fn one_hosts_and_another_types_its_address() {
    if std::env::var(GUEST).is_ok() {
        return;
    }
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    // (Hosting on this computer's own network only, from the start: the switch turns it off and on.)
    let mut game = start("menu-host", format!("host = \"127.0.0.1\"\nport = {port}\n{PRETEND}"));
    until(&mut game, "it hosts", |game| says(game, "others join at 127.0.0.1  ·  playing: 1"));
    press(&mut game, Key::Tab);
    until(&mut game, "alone", |game| role(game) == Role::Alone && !says(game, "others join"));
    press(&mut game, Key::Tab);
    until(&mut game, "it hosts again", |game| role(game) == Role::Host { player: 1 } && says(game, "others join at"));
    let mut guest = Command::new(std::env::current_exe().unwrap())
        .args(["guest", "--exact", "--nocapture"])
        .env(GUEST, port.to_string())
        .spawn()
        .unwrap();
    until(&mut game, "somebody joins", |game| says(game, "playing: 2"));
    save(&mut game, "3 host");
    press(&mut game, Key::ArrowRight);
    // A tick for it: the card is chosen in one, and started in a later one.
    let start = Instant::now();
    until(&mut game, "a moment", |_| start.elapsed() > Duration::from_millis(500));
    press(&mut game, Key::Enter);
    until(&mut game, "the platformer", in_platformer);
    let start = Instant::now();
    let done = loop {
        game.round().unwrap();
        if let Some(done) = guest.try_wait().unwrap() {
            break done;
        }
        assert!(start.elapsed() < Duration::from_secs(90), "the guest goes on");
        std::thread::sleep(Duration::from_millis(4));
    };
    assert!(done.success());
    // It left: only we play. Back in the menu, still hosting.
    press(&mut game, Key::Escape);
    until(&mut game, "hosting, alone", |game| says(game, "playing: 1"));
}
