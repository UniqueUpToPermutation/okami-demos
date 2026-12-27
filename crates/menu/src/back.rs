//! Back to the menu.

use okami_sim::{Cx, MultiplayerRequest, behaviour, okami_behaviour::Key};

/// Esc goes to the menu. In another's game it leaves that first, to host its own: the host
/// chooses the scene for whoever is in.
#[behaviour]
#[derive(Debug)]
pub struct BackToMenu {
    /// The menu's scene.
    pub menu: String,
}

impl Default for BackToMenu {
    fn default() -> Self {
        Self { menu: "scenes/menu.scene.toml".into() }
    }
}

#[behaviour]
impl BackToMenu {
    #[on(key)]
    async fn key(&mut self, cx: &mut Cx, key: Key) {
        if key != Key::Escape {
            return;
        }
        if cx.joined() {
            cx.ask_multiplayer(MultiplayerRequest::Host);
            while cx.joined() {
                cx.wait(0.0).await; // the next step
            }
        }
        cx.load_scene(&self.menu);
    }
}
