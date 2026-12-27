//! The main menu's behaviours written in Rust (okami's
//! docs/design/rust-behaviours.md). The rest of the menu is graphs, in its
//! scene (`content/scenes/menu.scene.toml`).

use std::sync::Arc;

use okami_engine::ModuleError;
use okami_sim::{Cx, Game, MultiplayerMode, MultiplayerRequest, behaviour, okami_behaviour::Key};
use okami_visual::{TextString, Transform};

/// What the sim runs of it.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    game.behaviour::<AddressField>("AddressField")?;
    Ok(())
}

/// The address to join, typed whenever it's played with others: on the text that
/// shows it. Enter joins; Esc clears it, and with nothing typed leaves the
/// game joined: this program hosts again.
#[behaviour]
#[derive(Debug)]
pub struct AddressField {
    /// The longest address, in characters.
    pub longest: u32,
    /// The entity whose x says how many are typed, for the scene's graphs.
    pub tells: String,
    #[state]
    typed: String,
}

impl Default for AddressField {
    fn default() -> Self {
        Self { longest: 40, tells: "typed".into(), typed: String::new() }
    }
}

#[behaviour]
impl AddressField {
    #[on(text)]
    fn text(&mut self, cx: &mut Cx, text: Arc<str>) {
        if cx.multiplayer().doing != MultiplayerMode::Alone {
            let free = (self.longest as usize).saturating_sub(self.typed.chars().count());
            self.typed.extend(text.chars().filter(|c| !c.is_whitespace()).take(free));
        }
    }

    #[on(key)]
    fn key(&mut self, cx: &mut Cx, key: Key) {
        let now = cx.multiplayer();
        match key {
            Key::Backspace => drop(self.typed.pop()),
            Key::Enter if now.doing != MultiplayerMode::Alone && !self.typed.is_empty() => {
                cx.ask_multiplayer(MultiplayerRequest::Join(std::mem::take(&mut self.typed)));
            }
            Key::Escape if !self.typed.is_empty() => self.typed.clear(),
            Key::Escape if now.doing == MultiplayerMode::Joining => cx.ask_multiplayer(MultiplayerRequest::Host),
            _ => {}
        }
    }

    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        let line = match (cx.multiplayer().doing, self.typed.is_empty()) {
            (MultiplayerMode::Alone, _) => {
                self.typed.clear(); // nothing to join
                String::new()
            }
            (_, false) => format!("Join: {}_", self.typed),
            (MultiplayerMode::Hosting, true) => "Type an IP address to join a game".into(),
            (MultiplayerMode::Joining, true) => "Esc hosts your own again".into(),
        };
        let line = TextString::new(line);
        if cx.get::<TextString>(cx.me()) != Some(&line) {
            cx.set(cx.me(), line);
        }
        if let Some(tells) = cx.named(&self.tells)
            && let Some(&at) = cx.get::<Transform>(tells)
        {
            let x = self.typed.chars().count() as f32;
            if at.translation.x != x {
                cx.set(tells, Transform { translation: at.translation.with_x(x), ..at });
            }
        }
    }
}
