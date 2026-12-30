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

/// An emitter in the editor has an icon, which a click picks; and an edit of its settings, though it places
/// the scene again, goes on with the particles there are: also when its rate needs more room for them.
#[test]
fn an_emitter_has_an_icon_and_keeps_its_particles() {
    use okami_protocol::scene::{ComponentEdit, Pointer, PointerButton, PointerKind, SceneCommand};

    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("emitter-editor-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, app::game);
    let mut session =
        Session::start(&project, &registry, Some(&out), Some("scenes/particles.scene.toml")).expect("the helper starts");
    session.resize(640, 480);
    let scene = |rate: &str, values: &str| {
        format!(
            "[[entity]]\nname = \"camera\"\n[entity.Transform]\ntranslation = [0, 1, 6]\n[entity.Camera]\n\n\
             [[entity]]\nname = \"smoke\"\n[entity.Transform]\n[entity.ParticleEmitter]\n\
             particles = \"particles/smoke.particles.toml\"\nrate = {rate}\nvalues = {{ {values} }}\n"
        )
    };
    session.scene(&scene("0.0", "")).expect("the scene loads");
    session.home();
    let save = |name: &str, image: &Image| {
        if let Some(folder) = std::env::var_os("OKAMI_SAVE_EDITOR") {
            let file = PathBuf::from(folder).join(format!("{name}.png"));
            image::save_buffer(file, &image.pixels, image.width, image.height, image::ColorType::Rgba8).unwrap();
        }
    };
    // What isn't the background (its corner), above the emitter's icon.
    let smoke = |image: &Image| {
        let above = image.pixels.chunks(4).take((image.width * image.height * 2 / 5) as usize);
        above.filter(|p| p[..3].iter().zip(&image.pixels[..3]).any(|(a, b)| a.abs_diff(*b) > 6)).count()
    };
    let wait = |session: &mut Session, seconds: f32| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs_f32(seconds);
        let mut image = session.render().unwrap();
        while std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
            image = session.render().unwrap();
        }
        image
    };

    // Giving nothing off, it's only its icon: a click there picks it.
    let sparks = |image: &Image| {
        let lit = image.pixels.chunks(4).enumerate().filter(|(_, p)| p[0] > 200 && p[2] < 160);
        lit.map(|(i, _)| (i as u32 % image.width, i as u32 / image.width)).collect::<Vec<_>>()
    };
    let found = (0..500).find_map(|_| {
        let image = wait(&mut session, 0.01);
        let found = sparks(&image);
        (found.len() > 50).then_some((found, image))
    });
    let (found, image) = found.expect("an icon");
    save("icon", &image);
    let middle = |of: &dyn Fn(&(u32, u32)) -> u32| found.iter().map(of).sum::<u32>() as f32 / found.len() as f32;
    let (x, y) = (middle(&|p| p.0), middle(&|p| p.1));
    for kind in [PointerKind::Down, PointerKind::Up] {
        let button = PointerButton::Left;
        session.pointer(Pointer { kind, x, y, button, shift: false, ctrl: false, space: false, alt: false, delta: 0.0 });
    }
    wait(&mut session, 0.1);
    assert_eq!(session.picks, [Some(1)], "the emitter, picked by its icon");
    session.select(None);

    session.scene(&scene("12.0", "")).expect("the scene loads");
    let mut before = wait(&mut session, 5.0);
    save("emitter", &before);
    assert!(smoke(&before) > 500, "{} pixels of smoke", smoke(&before));

    for (what, text) in [("a value", scene("12.0", "color = [1.0, 0.4, 0.4, 0.5]")), ("the rate", scene("400.0", ""))] {
        // Frames are drawn while its new scene is being made, as in VS Code.
        session.command(SceneCommand::Scene { text, path: None });
        // A few frames on, it's shown; far less than it takes to rise that high.
        let after = wait(&mut session, 0.25);
        save(what, &after);
        assert!(smoke(&after) * 2 > smoke(&before), "{what}: {} pixels of smoke, {} before", smoke(&after), smoke(&before));
        before = after;
    }
    // A value dragged: an edit each frame or two, longer than the smoke takes to come back.
    for i in 0..60 {
        let text = scene("400.0", &format!("color = [1.0, 0.4, 0.4, {:.2}]", 0.5 + i as f32 / 200.0));
        session.command(SceneCommand::Scene { text, path: None });
        let image = wait(&mut session, if i % 2 == 0 { 0.0 } else { 0.02 });
        assert!(smoke(&image) * 2 > smoke(&before), "edit {i}: {} pixels of smoke, {} before", smoke(&image), smoke(&before));
    }
    // The same by its component alone, as VS Code sends it: the emitter there is, changed.
    let emitter = session.entity(1);
    for i in 0..60 {
        let own = format!("rate = {}.0\nvalues = {{ color = [0.4, 0.4, 1.0, 0.6] }}", 400 + i * 20);
        let value = format!("particles = \"particles/smoke.particles.toml\"\n{own}");
        let edit = ComponentEdit { entity: 1, component: "ParticleEmitter".into(), value: Some(value) };
        let text = scene(&format!("{}.0", 400 + i * 20), "color = [0.4, 0.4, 1.0, 0.6]");
        session.command(SceneCommand::Components { text, components: vec![edit] });
        let image = wait(&mut session, 0.0);
        assert!(smoke(&image) * 2 > smoke(&before), "{i}: {} pixels of smoke, {} before", smoke(&image), smoke(&before));
        assert_eq!(session.entity(1), emitter, "the same entity");
    }
    // Played and stopped: the edited scene stood aside, and its smoke goes on.
    assert!(session.play(), "it plays");
    wait(&mut session, 0.1);
    assert_ne!(session.entity(1), emitter, "a copy plays");
    session.stop_play();
    let image = wait(&mut session, 0.0);
    save("stopped", &image);
    assert_eq!(session.entity(1), emitter, "the edited one again");
    assert!(smoke(&image) * 2 > smoke(&before), "after ■: {} pixels of smoke, {} before", smoke(&image), smoke(&before));
    // Smoke this thick doesn't cover the icon.
    assert!(sparks(&before).len() * 10 > found.len() * 9, "{} of {} pixels", sparks(&before).len(), found.len());
}
