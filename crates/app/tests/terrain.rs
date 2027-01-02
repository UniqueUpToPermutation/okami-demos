//! The terrain demo (content/scenes/terrain.scene.toml) walked over, in the whole project without a window:
//! okami's first person character on a heightmap (its docs/design/terrain.md §6).

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use okami_character::FirstPersonState;
use okami_core::Key;
use okami_ecs::{Entity, WorldTransform};
use okami_examples::headless::{Headless, Pace, STEP};
use okami_sim::{
    CHANGE_SCENE, ChangeScene, KinematicMotion,
    brush::{BrushMade, MadeKey},
};
use okami_visual::{
    GroundCover, Light, TextureCollection, Transform,
    glam::{Vec2, Vec3},
    static_mesh::MeshDraw,
    terrain::Terrain,
};

/// One game at a time: okami's asset registry is the process's, and two games
/// in one would wait for each other's assets for ever.
fn alone() -> MutexGuard<'static, ()> {
    static RUNNING: Mutex<()> = Mutex::new(());
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()) // a test that failed before is no matter
}

struct Walk {
    game: Headless,
    player: Entity,
    /// Given back last: fields are dropped in order, the game first.
    _alone: MutexGuard<'static, ()>,
}

impl Walk {
    fn start(name: &str, size: (u32, u32)) -> Self {
        let alone = alone();
        let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let pace = Pace::Rounds { step: STEP, deltas: 2 };
        let mut game = Headless::start_at(&project, app::game, app::controllers, size, &out, pace).expect("the project starts");
        for _ in 0..60 {
            game.round().unwrap();
        }
        game.send(CHANGE_SCENE, ChangeScene::to("scenes/terrain.scene.toml")).unwrap();
        // By the clock: it's read from files meanwhile, however many rounds go by.
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(120) {
            game.round().unwrap();
            let player = game.sim().world().storage::<FirstPersonState>().and_then(|s| s.entities().first().copied());
            if let Some(player) = player {
                let mut walk = Self { game, player, _alone: alone };
                walk.rounds(30);
                return walk;
            }
        }
        panic!("nobody to play");
    }

    /// No shadows or grass: most of a step's time without a graphics card, and nobody's looking.
    fn unlit(mut self) -> Self {
        {
            let mut world = self.game.sim().world_mut();
            let (sun, light) = world.storage::<Light>().unwrap().iter().map(|(e, l)| (e, *l)).next().unwrap();
            world.insert(sun, Light { shadows: false, ..light });
            let land = world.storage::<Terrain>().unwrap().iter().next().unwrap().0;
            world.insert(land, GroundCover::default());
        }
        self.rounds(1);
        self
    }

    fn rounds(&mut self, n: usize) {
        for _ in 0..n {
            self.game.round().unwrap();
        }
    }

    fn feet(&self) -> Vec3 {
        self.game.sim().world().get::<WorldTransform>(self.player).unwrap().matrix().w_axis.truncate()
    }

    /// How high the land is under `at`, from its heights as they are now.
    fn land(&self, at: Vec3) -> f32 {
        let world = self.game.sim().world();
        let (land, terrain) = world.storage::<Terrain>().unwrap().iter().next().unwrap();
        let heights = world.get::<TextureCollection>(land).unwrap().heights().unwrap();
        heights.between((Vec2::new(at.x, at.z) / terrain.size + 0.5) * (heights.size() - 1).as_vec2()) * terrain.height
    }

    /// Puts it at `at`, looking `yaw` radians to the left of straight ahead.
    fn put(&mut self, at: Vec2, yaw: f32) {
        let mut translation = Vec3::new(at.x, 0.0, at.y);
        translation.y = self.land(translation) + 0.3;
        let mut world = self.game.sim().world_mut();
        let transform = *world.get::<Transform>(self.player).unwrap();
        world.insert(self.player, Transform { translation, ..transform });
        let state = *world.get::<FirstPersonState>(self.player).unwrap();
        world.insert(self.player, FirstPersonState { yaw, ..state });
    }

    fn grounded(&self) -> bool {
        self.game.sim().world().get::<KinematicMotion>(self.player).is_some_and(|m| m.grounded)
    }

    /// A round, its feet on the land after it.
    fn step(&mut self) {
        self.rounds(1);
        let feet = self.feet();
        let over = feet.y - self.land(feet);
        assert!((-0.1..0.4).contains(&over), "{feet} is {over} over the land");
    }
}

#[test]
fn one_walks_up_to_the_stones() {
    let mut walk = Walk::start("terrain-content", (64, 36)).unlit();
    let start = walk.feet();
    assert!(start.distance(Vec3::new(0.0, 16.0, 60.0)) < 0.5 && walk.grounded(), "{start}");
    walk.game.key(Key::KeyW, true);
    let mut flying = 0;
    for _ in 0..14 * 60 {
        walk.step();
        flying += usize::from(!walk.grounded());
    }
    walk.game.key(Key::KeyW, false);
    let feet = walk.feet();
    assert!(feet.z < -25.0 && feet.y > 25.0, "up the hill to the stones: {feet}");
    assert!(flying < 20, "on the ground all the way, but for {flying} steps");
}

/// A crater dug where one stands: one falls to its bottom, and walks out of it.
#[test]
fn the_ground_can_be_dug_away() {
    let mut walk = Walk::start("terrain-crater-content", (64, 36)).unlit();
    let start = walk.feet();
    {
        let mut world = walk.game.sim().world_mut();
        let land = world.storage::<Terrain>().unwrap().iter().next().unwrap().0;
        // A sample a metre, the first at -256; 4 m deep in the middle, white being 90 m.
        let middle = Vec2::new(start.x, start.z) + 256.0;
        let (from, to) = ((middle - 16.0).as_uvec2(), (middle + 16.0).as_uvec2());
        let dug = world.get_mut::<TextureCollection>(land).unwrap().edit_heights(from, to, |at, was| {
            let out = (at.as_vec2().distance(middle) / 14.0).min(1.0);
            was - ((1.0 - out * out).powi(2) * 4.0 / 90.0 * 65535.0) as u16
        });
        assert!(dug);
    }
    walk.rounds(120);
    let fell = start.y - walk.feet().y;
    assert!((3.5..4.3).contains(&fell) && walk.grounded(), "{fell}");
    walk.game.key(Key::KeyW, true);
    for _ in 0..4 * 60 {
        walk.step();
    }
    walk.game.key(Key::KeyW, false);
    let feet = walk.feet();
    assert!(feet.z < start.z - 16.0, "out of it: {feet}");
}

/// The pines and boulders placed on the land stand on it, and go down with it when it's dug away under them;
/// one walks into a trunk, not through it.
#[test]
fn trees_stand_on_the_land() {
    let mut walk = Walk::start("terrain-trees-content", (64, 36)).unlit();
    let placed = |walk: &Walk, name: &str| -> Vec<(Entity, Vec3)> {
        let world = walk.game.sim().world();
        let made = world.storage::<BrushMade>().into_iter().flat_map(|made| made.iter());
        let named = made.filter(|(_, made)| matches!(made.key, MadeKey::PointId { .. }) && made.name == name);
        named.map(|(e, _)| (e, world.get::<Transform>(e).unwrap().translation)).collect()
    };
    let (pines, boulders) = (placed(&walk, "pine"), placed(&walk, "boulder"));
    assert!(pines.len() > 200 && boulders.len() == 14, "{} pines, {} boulders", pines.len(), boulders.len());
    assert!(pines.iter().all(|(_, at)| (at.y - walk.land(*at)).abs() < 0.01));
    let drawn = walk.game.sim().world().storage::<MeshDraw>().map_or(0, |s| s.len());
    assert!(drawn > pines.len() * 4, "a trunk and branches each: {drawn}");

    // From two metres before the nearest: into its trunk, and stopped there.
    let start = walk.feet();
    let (pine, at) = *pines.iter().min_by(|a, b| a.1.distance(start).total_cmp(&b.1.distance(start))).unwrap();
    walk.put(Vec2::new(at.x, at.z + 2.0), 0.0);
    walk.rounds(30);
    walk.game.key(Key::KeyW, true);
    walk.rounds(15);
    let near = walk.feet();
    assert!(near.z > at.z + 0.3 && near.z < at.z + 1.5, "{near}, the trunk {at}");
    walk.game.key(Key::KeyW, false);

    {
        let mut world = walk.game.sim().world_mut();
        let land = world.storage::<Terrain>().unwrap().iter().next().unwrap().0;
        let middle = Vec2::new(at.x, at.z) + 256.0;
        let (from, to) = ((middle - 6.0).as_uvec2(), (middle + 6.0).as_uvec2());
        let down = (3.0 / 90.0 * 65535.0) as u16;
        assert!(world.get_mut::<TextureCollection>(land).unwrap().edit_heights(from, to, |_, was| was - down));
    }
    walk.rounds(5);
    let now = placed(&walk, "pine").into_iter().find(|(e, _)| *e == pine).expect("the same tree").1;
    assert!((at.y - now.y - 3.0).abs() < 0.02 && (now.y - walk.land(now)).abs() < 0.01, "{at} {now}");
}

/// The mountains are all there is to keep one in: nobody gets over them, whichever side.
#[test]
fn nobody_climbs_out() {
    let mut walk = Walk::start("terrain-edge-content", (64, 36)).unlit();
    for (at, key) in [
        (Vec2::new(0.0, -192.0), Key::KeyW),
        (Vec2::new(-192.0, 20.0), Key::KeyA),
        (Vec2::new(192.0, 20.0), Key::KeyD),
        (Vec2::new(40.0, 192.0), Key::KeyS),
    ] {
        walk.put(at, 0.0);
        walk.rounds(30);
        assert!(walk.grounded());
        walk.game.key(key, true);
        for _ in 0..4 * 60 {
            walk.step();
        }
        walk.game.key(key, false);
        walk.rounds(20);
        let feet = walk.feet();
        let out = feet.x.abs().max(feet.z.abs());
        assert!((185.0..235.0).contains(&out), "{key:?} from {at}: {feet}");
    }
}

/// Pictures to look at: `OKAMI_PICTURES=<folder> cargo test --test terrain pictures`.
#[test]
fn pictures() {
    let Some(folder) = std::env::var_os("OKAMI_PICTURES").map(PathBuf::from) else { return };
    let size = (1280, 720);
    let mut walk = Walk::start("terrain-pictures-content", size);
    let save = |walk: &Walk, name: &str| {
        let pixels = walk.game.pixels().unwrap();
        image::save_buffer(folder.join(format!("terrain-{name}.png")), &pixels, size.0, size.1, image::ColorType::Rgba8).unwrap();
    };
    save(&walk, "start");
    for (name, x, z, yaw) in [
        ("hill", 0.0, -22.0, 0.0),
        ("stones", 6.0, -35.0, 0.5),
        ("valley", -5.0, -52.0, 0.7),
        ("mountains", -40.0, 40.0, 0.9),
        ("wood", 22.0, 38.0, -0.9),
        ("boulder", 59.0, 93.0, 0.1),
        ("far-stones", 0.0, 90.0, 0.0), // seen through the air
    ] {
        walk.put(Vec2::new(x, z), yaw);
        walk.rounds(20);
        save(&walk, name);
    }
}
