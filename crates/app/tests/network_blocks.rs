//! The blocks level with two players, each a game (a process) of its own: one paints a face before
//! the other joins, who then rolls up the pillar and paints on the way. Both games have the same
//! faces painted, and the cubes in the same places. (See network.rs, the same for the platformer.)

use std::{
    collections::HashSet,
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use blocks::{
    controller::CharacterController,
    components::{GoalPulse, Paint, Player, PlayerBody, PlayerState, Tile, TileFace, Way},
    grid::{BlockFace, Face},
    signals::Signal,
    ways,
};
use okami_core::{InputEvent, Modifiers, MouseButton, PointerEvent, PointerEventKind, Timestamp};
use okami_ecs::{Animator, Children, Disabled, Entity, PlayedBy, Role, World, WorldTransform};
use okami_examples::headless::Headless;
use okami_sim::{BehaviourValue, CHANGE_SCENE, ChangeScene, Prediction, SIGNALS, SignalMail};
use okami_visual::{Camera, PlacedCamera, glam::IVec3, okami_asset::Transform, static_mesh::MeshDraw};

const SIZE: (u32, u32) = (640, 360);

fn start(name: &str, network: String) -> Headless {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    Headless::start_networked(&project, app::game, app::controllers, SIZE, &out, network.parse().unwrap()).unwrap()
}

fn player(world: &World, number: u32) -> Option<Entity> {
    let mut players = world.storage::<PlayedBy>()?.iter();
    players.find(|(e, p)| p.player == number && world.get::<Player>(*e).is_some()).map(|(e, _)| e)
}

/// Player `number`'s cell and colour, once it's playing.
fn state(game: &Headless, number: u32) -> Option<PlayerState> {
    let world = game.sim().world();
    let player = player(&world, number).filter(|&e| world.get::<Disabled>(e).is_none())?;
    world.get::<PlayerState>(player).copied()
}

/// Player `number` rests in `cell`: it's drawn there too.
fn rests(game: &Headless, number: u32, cell: IVec3) -> bool {
    let world = game.sim().world();
    let at = player(&world, number).and_then(|e| world.get::<Transform>(e)).map(|t| t.translation);
    drop(world);
    state(game, number).is_some_and(|s| s.cell == cell) && at.is_some_and(|at| at.distance(cell.as_vec3()) < 1e-4)
}

/// How big player `number`'s body is drawn: breathing 1 to 1.04, less on its way.
fn size(game: &Headless, number: u32) -> f32 {
    let world = game.sim().world();
    let children = world.get::<Children>(player(&world, number).unwrap()).unwrap();
    let body = children.iter().find(|&e| world.get::<PlayerBody>(e).is_some()).unwrap();
    world.get::<Transform>(body).unwrap().scale.x
}

/// Player `number`'s state machine says it's on its way.
fn rolling(game: &Headless, number: u32) -> bool {
    let world = game.sim().world();
    let children = world.get::<Children>(player(&world, number).unwrap()).unwrap();
    children.iter().find_map(|e| world.get::<Animator>(e)?.in_state("player", "rolling")).unwrap()
}

/// Every face a cube can stand on, in order.
fn open_faces(game: &Headless) -> Vec<BlockFace> {
    faces(game).into_iter().map(|(at, ..)| at).collect()
}

/// Play for `seconds`, sending player `number`'s cube here and there, as clicks do. At the host, no two cubes
/// are ever on ways that cross. The smallest the other's cube was drawn while its state machine had it rolling
/// (the many rolls of a while: a slow game may draw no frame of a single one).
fn wander(game: &mut Headless, number: u32, seconds: f32) -> f32 {
    let (other, mut smallest) = (3 - number, f32::INFINITY);
    let all = open_faces(game);
    let (mut seed, mut next, mut crossed, mut landed) = (number, 0.0, 0, HashSet::new());
    let start = Instant::now();
    until(game, "wandered", |game| {
        let now = start.elapsed().as_secs_f32();
        if now >= next {
            next = now + 0.2;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let to = player(&game.sim().world(), number).unwrap();
            let face = BehaviourValue::Vec3(all[(seed >> 8) as usize % all.len()].to_point());
            game.send(SIGNALS, SignalMail::to(to, Signal::Move, face, to)).unwrap();
        }
        if rolling(game, other) {
            smallest = smallest.min(size(game, other));
        }
        let world = game.sim().world();
        landed.extend(player(&world, number).and_then(|e| world.get::<PlayerState>(e)).map(|s| s.cell));
        if matches!(world.role(), Role::Host { .. }) {
            let mut taken = HashSet::new();
            let there = [1, 2].map(|n| player(&world, n).unwrap());
            let mut cells = there.iter().flat_map(|&e| ways::cells(world.get(e).unwrap(), world.get::<Way>(e)));
            // (Two that set out at once: known a step later.)
            crossed = if cells.all(|cell| taken.insert(cell)) { 0 } else { crossed + 1 };
            assert!(crossed <= 1, "ways that cross");
        }
        now > seconds
    });
    assert!(landed.len() > 4, "it got about: {landed:?}");
    smallest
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

/// The top of `block`.
fn top(x: i32, y: i32, z: i32) -> BlockFace {
    BlockFace { block: IVec3::new(x, y, z), face: Face::PosY }
}

fn mouse(game: &Headless, kind: PointerEventKind) {
    game.input(InputEvent::Pointer(PointerEvent { time: Timestamp::from_secs_f64(0.0), kind, modifiers: Modifiers::NONE }));
}

/// Point at the middle of `face`, as this game's camera sees it.
fn point_at(game: &Headless, face: BlockFace) {
    let world = game.sim().world();
    let (camera, lens) = world.storage::<Camera>().unwrap().iter().next().unwrap();
    let placed = PlacedCamera::new(*lens, world.get::<WorldTransform>(camera).unwrap().matrix());
    let (width, height) = (SIZE.0 as f32, SIZE.1 as f32);
    let at = placed.view_proj(width / height).project_point3(face.center());
    drop(world);
    mouse(game, PointerEventKind::Moved { x: (at.x + 1.0) / 2.0 * width, y: (1.0 - at.y) / 2.0 * height });
}

fn click(game: &Headless, face: BlockFace) {
    point_at(game, face);
    mouse(game, PointerEventKind::Button { button: MouseButton::Left, pressed: true });
    mouse(game, PointerEventKind::Button { button: MouseButton::Left, pressed: false });
}

/// Every face, its paint and goal and whether it's drawn so, in order.
fn faces(game: &Headless) -> Vec<(BlockFace, Tile, bool)> {
    let world = game.sim().world();
    let Some(tiles) = world.storage::<Tile>() else { return Vec::new() };
    let mut faces: Vec<_> = tiles
        .iter()
        .filter_map(|(e, tile)| {
            let at = world.get::<TileFace>(e)?.at(world.get::<WorldTransform>(e)?);
            Some((at, *tile, world.get::<MeshDraw>(e)?.color == tile.paint.color()))
        })
        .collect();
    faces.sort_by_key(|(at, ..)| (at.block.to_array(), at.face));
    faces
}

fn paint(game: &Headless, face: BlockFace) -> Option<Paint> {
    faces(game).into_iter().find(|(at, ..)| *at == face).map(|(_, tile, _)| tile.paint)
}

/// The players (one who left since too), every face, and how many goals are drawn.
fn everything(game: &Headless) -> String {
    let world = game.sim().world();
    let goals = world.storage::<GoalPulse>().map_or(0, |s| s.iter().count());
    let players = [1, 2, 3, 4].map(|n| player(&world, n).and_then(|e| world.get::<PlayerState>(e)).copied());
    drop(world);
    format!("{players:?} {goals} {:?}", faces(game))
}

/// `OKAMI_SAVE_NETWORK=<folder>`: what each sees, to look at.
fn save(game: &Headless, name: &str) {
    let Some(dir) = std::env::var_os("OKAMI_SAVE_NETWORK") else { return };
    let picture = image::RgbaImage::from_raw(SIZE.0, SIZE.1, game.pixels().unwrap()).unwrap();
    picture.save(PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
}

/// Where the one that joins says how it all ended, for it.
fn guests_end() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("network-blocks-guest-end.txt")
}

/// For the test run again as the one that joins: the host's port.
const JOINING: &str = "OKAMI_TEST_JOINING_BLOCKS";

#[test]
fn two_paint_the_blocks() {
    match std::env::var(JOINING) {
        Ok(port) => join(&port),
        Err(_) => host(),
    }
}

fn host() {
    let port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut game = start("network-blocks-host", format!("host = \"127.0.0.1\"\nport = {port}"));
    until(&mut game, "the menu", |game| !game.sim().world().is_empty());
    game.send(CHANGE_SCENE, ChangeScene::to("scenes/level.scene.toml")).unwrap();
    until(&mut game, "the level", |game| state(game, 1).is_some() && faces(game).len() == 38);
    wait(&mut game, 0.3);
    // Before anybody joins.
    click(&game, top(0, 0, 1));
    until(&mut game, "rolled", |game| rests(game, 1, IVec3::new(0, 1, 1)));
    until(&mut game, "painted", |game| paint(game, top(0, 0, 1)) == Some(Paint::Red));
    let mut guest = Command::new(std::env::current_exe().unwrap())
        .args(["two_paint_the_blocks", "--exact", "--nocapture"])
        .env(JOINING, port.to_string())
        .spawn()
        .unwrap();
    until(&mut game, "the guest's on the pillar", |game| rests(game, 2, IVec3::new(1, 3, -1)));
    // Its own cube, though another was the last to move.
    click(&game, top(1, 0, 1));
    until(&mut game, "rolled again", |game| rests(game, 1, IVec3::new(1, 1, 1)));
    until(&mut game, "the guest wanders", |game| state(game, 2).unwrap().cell != IVec3::new(1, 3, -1));
    wander(&mut game, 1, 4.0);
    let mut ended = None;
    until(&mut game, "the guest's done", |_| {
        ended = guest.try_wait().unwrap();
        ended.is_some()
    });
    save(&game, "blocks-host");
    assert!(ended.unwrap().success(), "the one that joined failed: its output is above");
    let there = std::fs::read_to_string(guests_end()).unwrap();
    assert_eq!(everything(&game), there, "at the host, and at the guest");
}

fn join(port: &str) {
    let mut game = start("network-blocks-guest", format!("join = \"127.0.0.1:{port}\""));
    until(&mut game, "joined", |game| game.sim().world().role() == Role::Client { player: 2 });
    until(&mut game, "both are there", |game| state(game, 1).is_some() && state(game, 2).is_some());
    until(&mut game, "what was painted", |game| paint(game, top(0, 0, 1)) == Some(Paint::Red));
    let first = state(&game, 1).unwrap();
    assert_eq!(faces(&game).len(), 38);
    wait(&mut game, 0.3);
    // The way shown is its own cube's.
    let up = top(1, 2, -1);
    point_at(&game, up);
    let from = IVec3::new(-1, 1, 0);
    until(&mut game, "its way is shown", |game| {
        let world = game.sim().world();
        let mut ways = world.storage::<CharacterController>().into_iter().flat_map(|s| s.iter());
        ways.any(|(_, shows)| shows.way.first().is_some_and(|roll| roll.from == from))
    });
    wait(&mut game, 0.2); // (drawn a few frames later)
    save(&game, "blocks-guest-way");
    click(&game, up);
    until(&mut game, "on the pillar", |game| rests(game, 2, up.cell()));
    until(&mut game, "its goal's met", |game| paint(game, up) == Some(Paint::Blue));
    assert_eq!(state(&game, 1), Some(first), "its clicks move only its own");
    until(&mut game, "the host's cube went on", |game| {
        assert!(!rolling(game, 1) || !rolling(game, 2), "its own doesn't roll with it");
        rests(game, 1, IVec3::new(1, 1, 1))
    });
    // Not where the other is.
    click(&game, top(1, 0, 1));
    wait(&mut game, 0.6);
    assert!(rests(&game, 2, up.cell()));
    let smallest = wander(&mut game, 2, 4.0);
    assert!(smallest < 0.95, "the host's cube rolls, and is drawn squashed: {smallest}");
    // (A whole way may be left of each, then nothing is.)
    wait(&mut game, 4.0);
    assert!(faces(&game).iter().all(|(.., drawn)| *drawn), "each drawn in its paint");
    save(&game, "blocks-guest");
    std::fs::write(guests_end(), everything(&game)).unwrap();
    let world = game.sim().world();
    let (_, prediction) = world.storage::<Prediction>().unwrap().iter().next().unwrap();
    println!("the guest: {prediction:?}");
    // (Few states on a busy computer: a game too slow for each takes every other. It's how many were right that counts.)
    assert!(prediction.states > 20 && prediction.wrong < prediction.states / 2, "mostly right: {prediction:?}");
}
