//! The platformer's scene in the scene editor's helper: a 2D scene, so the
//! view is flat (looking down −Z, orthographic, as tall as the scene's
//! camera sees) and the tiles are drawn. `OKAMI_SAVE_EDITOR=<out.png>`
//! saves the frame, the gizmo on a tile.

use std::path::PathBuf;

/// The tiles' place in the scene file.
const TILES: usize = 8;

/// Where the file's entity `index` is.
fn place_of(session: &okami_editor::Session, index: usize) -> okami_visual::glam::Vec3 {
    let entity = session.entity(index).expect("in the file");
    session.world().get::<okami_ecs::WorldTransform>(entity).unwrap().matrix().w_axis.truncate()
}

#[test]
fn the_scene_opens_flat_in_the_editor() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("editor-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, platformer::game);
    let mut session = okami_editor::Session::start(&project, &registry, Some(&out), Some("scenes/platformer.scene.toml"))
        .expect("the helper starts");
    session.resize(640, 360);
    let text = std::fs::read_to_string(project.join("content/scenes/platformer.scene.toml")).unwrap();
    session.scene(&text).expect("the scene loads");
    // Brush mode on and the tiles' grid selected (csg.md §9: brush mode
    // works on the selected grid, nothing else): its content brush set
    // reaches the palette, each tile an icon cut from the atlas.
    session.set_brush(true);
    session.select(Some(TILES));
    for _ in 0..200 {
        if !session.brush_sets.is_empty() {
            break;
        }
        session.step(true);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let said = session.brush_sets.first().cloned();
    let (sets, icons) = said.expect("the grid's brush sets said");
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].name, platformer::BRUSHES);
    assert_eq!(sets[0].kinds, ["ground", "dirt", "brick", "coin", "spike", "flag"]);
    assert_eq!(icons.len(), 6);
    assert!(icons.iter().all(|i| i.image.ends_with("platformer.png") && i.part.is_some()), "{icons:?}");
    // Nothing selected again for the picture (no outline over the tiles).
    session.set_brush(false);
    session.select(None);
    session.home();
    // Until the tiles are drawn (their material and atlas loaded).
    let sky = |p: &[u8]| p[2] > 200 && p[0] < 200;
    let mut image = session.render().unwrap();
    for _ in 0..200 {
        if image.pixels.chunks(4).filter(|p| !sky(p)).count() > 10_000 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        image = session.render().unwrap();
    }
    let orbit = session.orbit();
    assert!(orbit.flat, "a 2D scene's view is flat");
    assert!((orbit.half_height() - 6.0).abs() < 1e-3, "as tall as the scene's camera sees: {}", orbit.half_height());
    let tiles = image.pixels.chunks(4).filter(|p| !sky(p)).count();
    assert!(tiles > 10_000, "the tiles drawn: {tiles} pixels");
    if let Ok(path) = std::env::var("OKAMI_SAVE_EDITOR") {
        // The tiles' grid selected: the flat gizmo on it.
        session.select(Some(TILES));
        for _ in 0..3 {
            image = session.render().unwrap();
        }
        image::save_buffer(&path, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8).unwrap();
    }
    // The players nobody plays yet are there to be placed: the fourth's cap (red;
    // the rest of it is as blue as the sky).
    let (x, y) = {
        let per_unit = image.height as f32 / (orbit.half_height() * 2.0);
        let at = place_of(&session, 5) + okami_visual::glam::Vec3::Y * 0.9 - orbit.target;
        (image.width as f32 / 2.0 + at.x * per_unit, image.height as f32 / 2.0 - at.y * per_unit)
    };
    let at = (y as usize * image.width as usize + x as usize) * 4;
    let [r, _, b, _] = image.pixels[at..at + 4] else { panic!("off the picture") };
    assert!(r > 100 && b < 100, "player 4 drawn at {x}, {y}: {:?}", &image.pixels[at..at + 4]);
    session.stop();
}
