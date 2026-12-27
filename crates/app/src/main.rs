//! The project's binary. `cargo run -p app` (from anywhere in the project)
//! starts the engine with the modules listed in `config/engine.toml`.
//! Started by VS Code's scene editor (`OKAMI_EDITOR` set), it is the editor's
//! helper instead: the scene being edited, drawn with this project's
//! components and content (okami-editor).
//!
//! The registry is what config can ask for: okami's built-in modules (the
//! engine's `audio`, okami-ui's `winit` window, okami-content's `content`,
//! okami-visual's `render`, okami-sim's `sim`, okami-net's `network`) plus this project's own. Add
//! a module crate to the workspace (`crates/`), depend on it here, and
//! register it.

fn main() -> std::process::ExitCode {
    let mut registry = okami_engine::Registry::builtin();
    okami_ui::register(&mut registry);
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    // The sim, with the games' blocks: the blocks puzzle (crates/blocks),
    // the maze demo (crates/maze) and the 2D demo (crates/platformer). Each
    // acts only on its own components, so the scene decides which one plays.
    okami_sim::register_with_game(&mut registry, |game| {
        blocks::game(game)?;
        maze::game(game)?;
        platformer::game(game)
    });
    // What turns the window's keys into the games' signals. They all run,
    // each with signals of its own: those nothing in the scene uses are ignored.
    maze::controllers(&mut registry);
    platformer::controllers(&mut registry);
    // Playing together: the menu's switch asks for it, or OKAMI_HOST=1 hosts, OKAMI_JOIN=<address> joins.
    okami_net::register(&mut registry);
    okami_editor::main(registry)
}
