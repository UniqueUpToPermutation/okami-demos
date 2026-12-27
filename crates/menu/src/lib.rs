//! The main menu's behaviours, in Rust (okami's docs/design/rust-behaviours.md): its
//! scene, `content/scenes/menu.scene.toml`, says which entity has which.
//!
//! - `cards`: the row of demos, and choosing one.
//! - `session`: alone or with others: the switch, how it goes, the address, who's playing.
//! - `back`: Esc in a demo, back to the menu (`content/prefabs/back_to_menu.prefab.toml`).

mod back;
mod cards;
mod session;

use okami_engine::ModuleError;
use okami_sim::{BehaviourEnum, Click, Cx, Game, okami_behaviour::Button};
use okami_visual::{TextString, glam::Vec4, sprite::SpriteDraw};

pub use back::BackToMenu;
pub use cards::{Card, CardPicture, CardRow, Step};
pub use session::{AddressField, ModeSwitch, PlayerFigure, PlayersCorner, SessionStatus, Watching};

/// What the menu's behaviours say to one another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// To the row: choose the card so many further on (its value; back, if less than 0).
    ChooseCard,
}

/// What the sim runs of it.
pub fn game(game: &mut Game<'_>) -> Result<(), ModuleError> {
    game.signals::<Signal>();
    game.behaviour::<CardRow>("CardRow")?
        .behaviour::<Step>("Step")?
        .behaviour::<Card>("Card")?
        .behaviour::<CardPicture>("CardPicture")?
        .behaviour::<ModeSwitch>("ModeSwitch")?
        .behaviour::<SessionStatus>("SessionStatus")?
        .behaviour::<AddressField>("AddressField")?
        .behaviour::<PlayersCorner>("PlayersCorner")?
        .behaviour::<PlayerFigure>("PlayerFigure")?
        .behaviour::<Watching>("Watching")?
        .behaviour::<BackToMenu>("BackToMenu")?;
    Ok(())
}

/// `click` is the left button's, on this entity.
fn on_me(cx: &Cx, click: Click) -> bool {
    click.button == Button::Left && cx.clicked(&click) == Some(cx.me())
}

/// This entity's text is `text` from now on. (Written only if it isn't: what's written is sent
/// to the renderer.)
fn say(cx: &mut Cx, text: String) {
    let text = TextString::new(text);
    if cx.get::<TextString>(cx.me()) != Some(&text) {
        cx.set(cx.me(), text);
    }
}

/// This entity's sprite is `color` from now on.
fn tint(cx: &mut Cx, color: Vec4) {
    if let Some(sprite) = cx.get::<SpriteDraw>(cx.me())
        && sprite.color != color
    {
        cx.set(cx.me(), SpriteDraw { color, ..sprite.clone() });
    }
}
