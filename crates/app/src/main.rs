//! The project's binary. `cargo run -p app` (from anywhere in the project)
//! starts the engine with the modules listed in `config/engine.toml`.
//! Started by VS Code's scene editor (`OKAMI_EDITOR` set), it is the editor's
//! helper instead: the scene being edited, drawn with this project's
//! components and content (okami-editor). Downloaded, it runs the project
//! packed beside it (`okami.bundle`).
//!
//! The registry is what config can ask for: okami's built-in modules (the
//! engine's `audio`, okami-ui's `winit` window, okami-content's `content`,
//! okami-visual's `render`, okami-sim's `sim`, okami-net's `network`) plus this project's own. Add
//! a module crate to the workspace (`crates/`), depend on it here, and
//! register it. A game's own blocks and controllers go in `lib.rs`.

fn main() -> std::process::ExitCode {
    let mut registry = okami_engine::Registry::builtin();
    okami_ui::register(&mut registry);
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    // The games: lib.rs.
    okami_sim::register_with_game(&mut registry, app::game);
    app::controllers(&mut registry);
    // Playing together: the menu's switch asks for it, or OKAMI_HOST=1 hosts, OKAMI_JOIN=<address> joins.
    okami_net::register(&mut registry);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(bundle) = beside_the_program() {
        return run_download(&bundle, &registry);
    }
    okami_editor::main(registry)
}

/// The project packed in a file beside the program, if there is one: only a
/// download has it (`.github/workflows/release.yml`), never `target/`.
#[cfg(not(target_arch = "wasm32"))]
fn beside_the_program() -> Option<std::path::PathBuf> {
    let program = std::env::current_exe().ok()?;
    // Resolved: started through a link, the file is beside what it links to.
    let bundle = program.canonicalize().unwrap_or(program).with_file_name("okami.bundle");
    bundle.is_file().then_some(bundle)
}

/// Run the project packed in `bundle`, wherever it was started from: a
/// double-click starts a program in any folder at all.
#[cfg(not(target_arch = "wasm32"))]
fn run_download(bundle: &std::path::Path, registry: &okami_engine::Registry) -> std::process::ExitCode {
    let project = || -> Result<okami_engine::Project, String> {
        let bundle = okami_engine::Bundle::from_bytes(std::fs::read(bundle).map_err(|err| err.to_string())?)?;
        let project = okami_engine::Project::from_bundle(bundle).map_err(|err| err.to_string())?;
        match std::env::var_os(okami_engine::SCENE_VAR).filter(|scene| !scene.is_empty()) {
            Some(scene) => project.with_scene(std::path::Path::new(&scene)).map_err(|err| err.to_string()),
            None => Ok(project),
        }
    };
    match project() {
        Ok(project) => okami_engine::run(project.without_vscode(), registry),
        Err(err) => {
            eprintln!("error: {}: {err}", bundle.display());
            std::process::ExitCode::FAILURE
        }
    }
}
