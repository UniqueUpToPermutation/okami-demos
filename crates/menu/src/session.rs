//! Alone or with others.

use std::sync::Arc;

use okami_sim::{Click, Cx, MultiplayerMode, MultiplayerRequest, behaviour, okami_behaviour::Key};
use okami_visual::{
    Transform,
    glam::{Vec2, Vec3, Vec4},
};

use crate::{on_me, say, tint};

const LIT: Vec4 = Vec4::new(0.9, 0.35, 0.08, 1.0);
const UNLIT: Vec4 = Vec4::new(0.05, 0.06, 0.12, 1.0);
const GREYED_OUT: Vec4 = Vec4::new(0.015, 0.018, 0.03, 1.0);

/// One side of the switch: lit while it's so; a click or Tab makes it so. With others, this
/// program hosts (until an address is typed: `AddressField`); alone, the game steps once a frame.
#[behaviour]
#[derive(Debug, Default)]
pub struct ModeSwitch {
    /// Which side it is: with others, or alone.
    pub others: bool,
}

#[behaviour]
impl ModeSwitch {
    fn is_lit(&self, cx: &Cx) -> bool {
        self.others == (cx.multiplayer().doing != MultiplayerMode::Alone)
    }

    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        let color = match self.is_lit(cx) {
            true => LIT,
            false if cx.multiplayer().available => UNLIT,
            false => GREYED_OUT, // in a web page
        };
        tint(cx, color);
    }

    #[on(click)]
    fn click(&mut self, cx: &mut Cx, click: Click) {
        if on_me(cx, click) {
            self.switch(cx);
        }
    }

    #[on(key)]
    fn key(&mut self, cx: &mut Cx, key: Key) {
        if key == Key::Tab {
            self.switch(cx);
        }
    }

    fn switch(&self, cx: &mut Cx) {
        if !self.is_lit(cx) {
            cx.ask_multiplayer(if self.others { MultiplayerRequest::Host } else { MultiplayerRequest::Leave });
        }
    }
}

/// How playing with others goes, in words: on the text that says it.
#[behaviour]
#[derive(Debug, Default)]
pub struct SessionStatus {}

#[behaviour]
impl SessionStatus {
    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        let now = cx.multiplayer();
        let (address, players, problem) = (&now.address, now.players, &now.problem);
        let line = match now.doing {
            MultiplayerMode::Alone if now.available => String::new(),
            MultiplayerMode::Alone => "Multiplayer needs the desktop version".into(),
            MultiplayerMode::Hosting if !problem.is_empty() => problem.clone(),
            MultiplayerMode::Hosting if address.is_empty() => "Starting to host…".into(),
            MultiplayerMode::Hosting => format!("Hosting: others join at {address}  ·  playing: {players}"),
            MultiplayerMode::Joining if cx.joined() => {
                format!("In the game at {address}  ·  playing: {players}  ·  the host chooses")
            }
            MultiplayerMode::Joining if problem.is_empty() => format!("Joining {address}…"),
            MultiplayerMode::Joining => format!("Joining {address}: {problem}"),
        };
        say(cx, line);
    }
}

/// The address to join, typed whenever it's played with others: on the text that
/// shows it. Enter joins; Esc clears it, and with nothing typed leaves the
/// game joined: this program hosts again.
#[behaviour]
#[derive(Debug)]
pub struct AddressField {
    /// The longest address, in characters.
    pub longest: u32,
    #[state]
    typed: String,
}

impl Default for AddressField {
    fn default() -> Self {
        Self { longest: 40, typed: String::new() }
    }
}

#[behaviour]
impl AddressField {
    /// Nothing is typed.
    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }

    #[on(text)]
    fn text(&mut self, cx: &mut Cx, text: Arc<str>) {
        if cx.multiplayer().doing != MultiplayerMode::Alone {
            let free = (self.longest as usize).saturating_sub(self.typed.chars().count());
            self.typed.extend(text.chars().filter(|c| !c.is_whitespace()).take(free));
        }
    }

    #[on(key)]
    fn key(&mut self, cx: &mut Cx, key: Key) {
        let doing = cx.multiplayer().doing;
        match key {
            Key::Backspace => drop(self.typed.pop()),
            Key::Enter if doing != MultiplayerMode::Alone && !self.typed.is_empty() => {
                cx.ask_multiplayer(MultiplayerRequest::Join(std::mem::take(&mut self.typed)));
            }
            Key::Escape if !self.typed.is_empty() => self.typed.clear(),
            Key::Escape if doing == MultiplayerMode::Joining => cx.ask_multiplayer(MultiplayerRequest::Host),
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
        say(cx, line);
    }
}

/// Who's playing, a figure each (`PlayerFigure`, its children), in the window's top right
/// corner, whatever its shape.
#[behaviour]
#[derive(Debug)]
pub struct PlayersCorner {
    /// From the corner to the last figure's middle, across and down.
    pub margin: f32,
    /// From one figure to the next.
    pub apart: f32,
}

impl Default for PlayersCorner {
    fn default() -> Self {
        Self { margin: 0.6, apart: 0.55 }
    }
}

#[behaviour]
impl PlayersCorner {
    #[on(tick)]
    fn follow(&mut self, cx: &mut Cx) {
        let Some((corner, _)) = cx.view_ray(Vec2::new(1.0, 0.0)) else { return };
        let Some(&at) = cx.get::<Transform>(cx.me()) else { return };
        // The last ones aren't there if the game takes fewer.
        let limit = cx.multiplayer().limit;
        let missing = cx.in_scene::<PlayerFigure>().filter(|(_, figure)| figure.number > limit).count() as f32;
        let translation = Vec3::new(corner.x - self.margin + missing * self.apart, corner.y - self.margin, 0.0);
        if translation != at.translation {
            cx.set(cx.me(), Transform { translation, ..at });
        }
    }
}

/// One player's figure: bright if that many are playing, faint if not. None for more than the game
/// takes (Project Settings: Maximum players), and none at all alone.
#[behaviour]
#[derive(Debug)]
pub struct PlayerFigure {
    /// Which player's, from 1.
    pub number: u32,
}

impl Default for PlayerFigure {
    fn default() -> Self {
        Self { number: 1 }
    }
}

#[behaviour]
impl PlayerFigure {
    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        let now = cx.multiplayer();
        let light = match self.number {
            number if now.doing == MultiplayerMode::Alone || number > now.limit => 0.0,
            number if number <= now.players => 1.0,
            _ => 0.18,
        };
        tint(cx, Vec4::new(1.0, 1.0, 1.0, light));
    }
}

/// How many are here beyond those with a figure: they only watch. On the text that says it.
#[behaviour]
#[derive(Debug, Default)]
pub struct Watching {}

#[behaviour]
impl Watching {
    #[on(tick)]
    fn show(&mut self, cx: &mut Cx) {
        let now = cx.multiplayer();
        let figures = cx.in_scene::<PlayerFigure>().count() as u32;
        let more = now.players.saturating_sub(figures);
        let some = now.doing != MultiplayerMode::Alone && more > 0;
        say(cx, if some { format!("{more} watching") } else { String::new() });
    }
}
