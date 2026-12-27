//! The row of cards, one for each demo.

use okami_sim::{BehaviourValue, Click, Cx, behaviour, okami_behaviour::Key};
use okami_visual::{
    Transform,
    glam::{Vec3, Vec4},
};

use crate::{AddressField, Signal, on_me, tint};

/// Which card is chosen: on the parent of the cards. The arrow keys choose the ones beside
/// it, and the row goes after it smoothly.
#[behaviour]
#[derive(Debug)]
pub struct CardRow {
    /// From one card's middle to the next one's.
    pub spacing: f32,
    /// How fast the row goes after the card chosen: at 14, most of the way in a tenth of a second.
    pub speed: f32,
    /// The card chosen. It only counts on (card 5 of 4 is card 1), so the row turns the
    /// short way round.
    #[state]
    chosen: f32,
    /// The place in the row that's in the middle now.
    #[state]
    along: f32,
}

impl Default for CardRow {
    fn default() -> Self {
        Self { spacing: 7.7, speed: 14.0, chosen: 0.0, along: 0.0 }
    }
}

#[behaviour]
impl CardRow {
    #[on(key)]
    fn key(&mut self, _cx: &mut Cx, key: Key) {
        match key {
            Key::ArrowLeft => self.chosen -= 1.0,
            Key::ArrowRight => self.chosen += 1.0,
            _ => {}
        }
    }

    #[on(Signal::ChooseCard)]
    fn choose(&mut self, _cx: &mut Cx, by: f32) {
        self.chosen += by;
    }

    #[on(tick)]
    fn follow(&mut self, cx: &mut Cx) {
        let left = self.chosen - self.along;
        // (There at last, rather than ever nearer: then nothing moves, and nothing is sent.)
        self.along = if left.abs() < 1e-4 { self.chosen } else { self.along + left * (cx.dt() * self.speed).min(1.0) };
    }
}

/// How far `place` is from `from`, in cards, the short way round a row of `cards`: from half of
/// them to the left to half to the right.
fn away(place: f32, from: f32, cards: f32) -> f32 {
    let half = cards / 2.0;
    (place - from + half).rem_euclid(cards) - half
}

/// An arrow beside the row: clicked, another card.
#[behaviour]
#[derive(Debug)]
pub struct Step {
    /// How many cards on: -1 is the one to the left.
    pub by: f32,
}

impl Default for Step {
    fn default() -> Self {
        Self { by: 1.0 }
    }
}

#[behaviour]
impl Step {
    #[on(click)]
    fn click(&mut self, cx: &mut Cx, click: Click) {
        if on_me(cx, click) {
            choose(cx, self.by);
        }
    }
}

/// Tell the row to go `by` cards on.
fn choose(cx: &mut Cx, by: f32) {
    if let Some(row) = cx.parent(cx.me()) {
        cx.send_value(row, Signal::ChooseCard, BehaviourValue::Number(by));
    }
}

/// A demo's card. It places itself by how far along the row it is from the middle: smaller to the
/// sides, and gone at the ends, where it changes sides. Clicked in the middle (or chosen, and
/// Enter), it starts its demo; at a side, it's chosen.
#[behaviour]
#[derive(Debug, Default)]
pub struct Card {
    /// The demo's scene.
    pub scene: String,
    /// Its place in the row, from 0.
    pub place: f32,
}

#[behaviour]
impl Card {
    /// How far it is from the card chosen and from the row's middle, in cards; and the row's spacing.
    fn whereabouts(&self, cx: &Cx) -> Option<(f32, f32, f32)> {
        let row = cx.get::<CardRow>(cx.parent(cx.me())?)?;
        let cards = cx.in_scene::<Card>().count() as f32;
        Some((away(self.place, row.chosen, cards), away(self.place, row.along, cards), row.spacing))
    }

    #[on(tick)]
    fn follow(&mut self, cx: &mut Cx) {
        let Some((_, off, spacing)) = self.whereabouts(cx) else { return };
        let Some(&at) = cx.get::<Transform>(cx.me()) else { return };
        let far = off.abs();
        let size = (1.0 - 0.3 * far.min(1.0) - 0.7 * (far - 1.0).max(0.0)).max(0.001);
        let to = Transform {
            translation: Vec3::new(off * spacing, at.translation.y, far * -0.5),
            scale: Vec3::new(size, size, 1.0),
            ..at
        };
        if to != at {
            cx.set(cx.me(), to);
        }
    }

    #[on(click)]
    fn click(&mut self, cx: &mut Cx, click: Click) {
        if !on_me(cx, click) {
            return;
        }
        match self.whereabouts(cx) {
            Some((0.0, ..)) => cx.load_scene(&self.scene),
            Some((from_chosen, ..)) => choose(cx, from_chosen),
            None => {}
        }
    }

    /// (With an address typed, Enter joins instead: `AddressField`. In another's game the host
    /// chooses: loading does nothing.)
    #[on(key)]
    fn key(&mut self, cx: &mut Cx, key: Key) {
        let typing = cx.in_scene::<AddressField>().any(|(_, field)| !field.is_empty());
        if key == Key::Enter && !typing && self.whereabouts(cx).is_some_and(|(from_chosen, ..)| from_chosen == 0.0) {
            cx.load_scene(&self.scene);
        }
    }
}

/// A card's picture: as dark as its card, its parent, is small.
#[behaviour]
#[derive(Debug, Default)]
pub struct CardPicture {}

#[behaviour]
impl CardPicture {
    #[on(tick)]
    fn dim(&mut self, cx: &mut Cx) {
        let Some(card) = cx.parent(cx.me()).and_then(|card| cx.get::<Transform>(card)) else { return };
        let light = (card.scale.x * 2.5 - 1.5).max(0.1);
        tint(cx, Vec4::new(light, light, light, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_the_short_way_round_from_another() {
        assert_eq!(away(1.0, 0.0, 4.0), 1.0);
        assert_eq!(away(3.0, 0.0, 4.0), -1.0);
        assert_eq!(away(0.0, 7.0, 4.0), 1.0, "turned on past the end");
        assert_eq!(away(3.0, -1.0, 4.0), 0.0);
        assert_eq!(away(2.0, 0.5, 4.0), 1.5);
    }
}
