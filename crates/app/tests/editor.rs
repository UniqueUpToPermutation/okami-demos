//! The menu in the scene editor's helper: what's selected has a box round
//! what it draws. `OKAMI_SAVE_EDITOR=<folder>` saves the pictures.

use std::path::PathBuf;

use okami_editor::{Image, Session};

/// Where the selection's box is drawn (its colour), in pixels: left, top,
/// right, bottom. Only the left half is looked at, where the CSG room's card is:
/// the platformer's coin has the same yellow.
fn outline(image: &Image) -> Option<[u32; 4]> {
    let mut found: Option<[u32; 4]> = None;
    for (i, p) in image.pixels.chunks(4).enumerate() {
        let (x, y) = (i as u32 % image.width, i as u32 / image.width);
        // As it's drawn in this scene: (255, 231, 137).
        if x < image.width / 2 && p[0] > 245 && p[1].abs_diff(231) < 8 && p[2].abs_diff(137) < 12 {
            let [l, t, r, b] = found.unwrap_or([x, y, x, y]);
            found = Some([l.min(x), t.min(y), r.max(x), b.max(y)]);
        }
    }
    found
}

#[test]
fn a_selections_box_is_round_what_it_draws() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("menu-editor-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, app::game);
    let mut session =
        Session::start(&project, &registry, Some(&out), Some("scenes/menu.scene.toml")).expect("the helper starts");
    session.resize(2200, 960);
    let text = std::fs::read_to_string(project.join("content/scenes/menu.scene.toml")).unwrap();
    session.scene(&text).expect("the scene loads");
    session.home();
    let file: toml::Table = toml::from_str(&text).unwrap();
    let entities = file["entity"].as_array().unwrap();
    let index = |name: &str| entities.iter().position(|e| e.get("name").and_then(|n| n.as_str()) == Some(name)).unwrap();

    // `at_least`: wide, in pixels (a text has the marker until its font is there).
    let mut boxed = |name: &str, at_least: u32| {
        session.select(Some(index(name)));
        for _ in 0..500 {
            let image = session.render().unwrap();
            if let Some([l, t, r, b]) = outline(&image)
                && r - l >= at_least
            {
                if let Some(folder) = std::env::var_os("OKAMI_SAVE_EDITOR") {
                    let file = PathBuf::from(folder).join(format!("{name}.png"));
                    let color = image::ColorType::Rgba8;
                    image::save_buffer(file, &image.pixels, image.width, image.height, color).unwrap();
                }
                return [l, t, r, b].map(|v| v as f32);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no box round {name}");
    };
    let shape = |[l, t, r, b]: [f32; 4]| (r - l) / (b - t);

    // The room's picture: 7.8 × 4.3875, hanging from its top.
    let picture = boxed("csg picture", 100);
    assert!((shape(picture) - 7.8 / 4.3875).abs() < 0.03, "{picture:?}");
    // The card: the box round it all, its picture and its texts.
    let card = boxed("csg", 100);
    assert!((shape(card) - 8.0 / 6.0).abs() < 0.03, "{card:?}");
    assert!(card[0] < picture[0] && card[1] < picture[1] && card[2] > picture[2] && card[3] > picture[3] + 20.0);
    // A text: a line of it, under the picture, on the card.
    let line = boxed("csg line", 100);
    assert!(shape(line) > 10.0, "{line:?}");
    assert!(line[0] > card[0] && line[1] > picture[3] && line[2] < card[2] && line[3] < card[3], "{line:?} on {card:?}");
}

/// Properties' settings of a scene's emitters: said once, of every effect its scene uses, its material's
/// parameters too; and again with another's when an edit chooses it.
#[test]
fn the_scenes_effects_say_their_settings() {
    use okami_protocol::scene::SceneEvent;

    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("particles-editor-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, app::game);
    let mut session =
        Session::start(&project, &registry, Some(&out), Some("scenes/particles.scene.toml")).expect("the helper starts");
    let text = std::fs::read_to_string(project.join("content/scenes/particles.scene.toml")).unwrap();
    // Without the wisp; then with it.
    let effect = "particles/wisp.particles.toml";
    let mut said = |text: &str, until: &dyn Fn(usize) -> bool| {
        session.command(okami_protocol::scene::SceneCommand::Scene { text: text.into(), path: None });
        for _ in 0..500 {
            for event in session.step(true) {
                if let SceneEvent::Effects { effects } = event
                    && until(effects.len())
                {
                    return effects;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("nothing said of the effects");
    };
    let effects = said(&text.replace(effect, "particles/smoke.particles.toml"), &|n| n == 4);
    assert!(!effects.contains_key(effect), "{:?}", effects.keys());
    let embers = &effects["particles/embers.particles.toml"];
    assert_eq!(embers.rate, "45.0");
    let heat = embers.values.iter().find(|v| v.field == "heat").expect("a setting of its function's");
    assert_eq!(heat.value, "1.0");
    assert!(embers.values.iter().any(|v| v.field == "color" && v.value == "[1.0, 0.7, 0.25, 1.0]"), "{embers:?}");
    assert!(said(&text, &|n| n == 5).contains_key(effect));
}
