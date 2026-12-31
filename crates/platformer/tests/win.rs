//! The platformer won, in the scene editor's helper (▶): the runner put
//! beside the flag, rings spread from it, and a little later the level
//! starts again without them. `OKAMI_SAVE_WIN=<folder>` saves a few frames.

use std::{path::PathBuf, thread, time::Duration};

use okami_ecs::{Component, Entity, Name, WorldTransform};
use okami_editor::Session;
use okami_visual::glam::Vec3;
use platformer::{components::{Goal, Level}, level::RINGS};

fn find<T: Component>(session: &Session) -> Option<Entity> {
    session.all::<T>().first().copied()
}

fn won(session: &Session) -> bool {
    find::<Level>(session).is_some_and(|e| session.world().get::<Level>(e).unwrap().won)
}

fn rings(session: &Session) -> Option<Entity> {
    session.all::<Name>().into_iter().find(|&e| session.world().get::<Name>(e).unwrap().as_str() == RINGS)
}

fn place(session: &Session, entity: Entity) -> Vec3 {
    session.world().get::<WorldTransform>(entity).unwrap().matrix().w_axis.truncate()
}

/// Frames until `done`; whether it came within `seconds`.
fn until(session: &mut Session, seconds: f32, mut done: impl FnMut(&Session) -> bool) -> bool {
    (0..(seconds * 100.0) as usize).any(|_| {
        thread::sleep(Duration::from_millis(10));
        session.render().unwrap();
        done(session)
    })
}

/// How much of the picture is the rings' yellow.
fn yellow(pixels: &[u8]) -> usize {
    pixels.chunks(4).filter(|p| p[0] > 180 && p[1] > 150 && p[2] < 140).count()
}

#[test]
fn reaching_the_flag_spreads_rings_until_the_level_starts_again() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("win-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, platformer::game);
    let mut session =
        Session::start(&project, &registry, Some(&out), Some("scenes/platformer.scene.toml")).expect("the helper starts");
    session.resize(640, 360);
    let text = std::fs::read_to_string(project.join("content/scenes/platformer.scene.toml")).unwrap();
    session.scene(&text).expect("the scene loads");
    assert!(until(&mut session, 10.0, |s| find::<Goal>(s).is_some()), "the flag's made");
    let flag = place(&session, find::<Goal>(&session).unwrap());

    // Begun over the flag, it drops onto it: won at once.
    let from = "translation = [1.5, 2.02, 0]";
    assert_eq!(text.matches(from).count(), 1);
    let at = format!("translation = [{}, {}, 0]", flag.x, flag.y + 1.2);
    session.scene(&text.replace(from, &at)).expect("the scene loads");
    assert!(session.play(), "it plays");
    assert!(until(&mut session, 5.0, won), "won");

    // They're drawn, on the flag, and move.
    let mut most = 0;
    for i in 0..8 {
        thread::sleep(Duration::from_millis(60));
        let image = session.render().unwrap();
        most = most.max(yellow(&image.pixels));
        if let Ok(folder) = std::env::var("OKAMI_SAVE_WIN") {
            let path = PathBuf::from(folder).join(format!("win{i}.png"));
            image::save_buffer(path, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8).unwrap();
        }
    }
    let rings = rings(&session).filter(|_| won(&session)).expect("still celebrating");
    assert!(place(&session, rings).truncate().distance(flag.truncate()) < 1e-3, "on the flag");
    assert!(most > 300, "the rings are drawn: {most} yellow pixels");

    assert!(until(&mut session, 5.0, |s| !won(s)), "until the level starts again");
    let image = session.render().unwrap();
    assert!(yellow(&image.pixels) * 2 < most, "then they're gone: {} of {most} yellow pixels", yellow(&image.pixels));
    session.stop_play();
    session.stop();
}
