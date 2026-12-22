//! The platformer's scene rendered offscreen, as a PNG: to look at it
//! without a window.
//!
//! ```sh
//! cargo run -p platformer --example snapshot -- <out.png>
//! ```

use std::path::PathBuf;

fn main() -> Result<(), String> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("usage: snapshot <out.png>")?);
    if std::env::var_os(okami_engine::SCENE_VAR).is_none_or(|s| s.is_empty()) {
        // SAFETY: no other thread exists yet to read the environment at the same time.
        unsafe { std::env::set_var(okami_engine::SCENE_VAR, "scenes/platformer.scene.toml") };
    }
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = project.join("target/snapshot-content");
    let image = okami_examples::headless::render_project(&project, platformer::game, 0.5, (960, 540), &content)?;
    image::save_buffer(&out, &image.pixels, image.width, image.height, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    println!("wrote {}", out.display());
    Ok(())
}
