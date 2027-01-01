//! The platformer won, in the scene editor's helper (▶): the runner put
//! beside the flag, rings spread from it, and a little later the level
//! starts again without them. `OKAMI_SAVE_WIN=<folder>` saves a few frames.

use std::{path::PathBuf, thread, time::Duration};

use okami_ecs::{Component, Entity, Name, WorldTransform};
use okami_editor::{Image, Session};
use okami_visual::{
    Camera,
    glam::{IVec2, Vec3, ivec2, vec2},
};
use platformer::{
    components::{Follow, Goal, Level},
    level::RINGS,
};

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

/// How many pixels aren't the sky's in a piece of it the rings spread over, right of the flag and above
/// what it stands on. Nothing else is ever drawn there, wherever the camera's got to: the runner comes
/// down on the flag, and the coins (as yellow as the rings) are far to its left.
fn in_the_sky(session: &Session, image: &Image, flag: Vec3) -> usize {
    let camera = session.all::<Follow>()[0];
    let pixels_per_unit = image.height as f32 / session.world().get::<Camera>(camera).unwrap().height;
    let from_middle = (flag - place(session, camera)).truncate() * pixels_per_unit;
    let middle = vec2(image.width as f32, image.height as f32) * 0.5;
    // (A picture's rows go down.)
    let at = |right: f32, up: f32| (middle + vec2(from_middle.x + right * pixels_per_unit, -from_middle.y - up * pixels_per_unit)).as_ivec2();
    let (low, high) = (at(0.9, 1.5), at(1.9, 0.0));
    let size = ivec2(image.width as i32, image.height as i32);
    assert!(low.cmpge(IVec2::ZERO).all() && high.cmplt(size).all(), "in the picture: {low} to {high}");
    let pixel = |x: i32, y: i32| &image.pixels[((y * size.x + x) * 4) as usize..][..3];
    let sky = pixel(size.x - 1, 0);
    let differs = |p: &[u8]| p.iter().zip(sky).any(|(a, b)| a.abs_diff(*b) > 8);
    (low.y..high.y).flat_map(|y| (low.x..high.x).map(move |x| (x, y))).filter(|&(x, y)| differs(pixel(x, y))).count()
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
        most = most.max(in_the_sky(&session, &image, flag));
        if let Ok(folder) = std::env::var("OKAMI_SAVE_WIN") {
            let path = PathBuf::from(folder).join(format!("win{i}.png"));
            image::save_buffer(path, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8).unwrap();
        }
    }
    let rings = rings(&session).filter(|_| won(&session)).expect("still celebrating");
    assert!(place(&session, rings).truncate().distance(flag.truncate()) < 1e-3, "on the flag");
    assert!(most > 50, "the rings are drawn: {most} pixels");

    assert!(until(&mut session, 5.0, |s| !won(s)), "until the level starts again");
    let image = session.render().unwrap();
    assert_eq!(in_the_sky(&session, &image, flag), 0, "then they're gone (there were {most} pixels)");
    session.stop_play();
    session.stop();
}
