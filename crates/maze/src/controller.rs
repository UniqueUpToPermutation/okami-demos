//! The maze's controller: the window's keys as the game's signals. It runs
//! beside the window, not in the sim (okami's docs/design/multiplayer.md §4),
//! so nothing in the sim knows of keys.

use okami_block::{Block, In, Io, Outbox, Ports};
use okami_core::{InputEvent, Key, KeysHeld};
use okami_engine::input::WINDOW_EVENTS;
use okami_sim::{BehaviourEnum, BehaviourValue, SIGNALS, SignalMail};
use okami_visual::glam::{Vec2, Vec3};

use crate::components::Walker;

/// What a [`Walker`]'s player tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// Walk this way from now on: a direction on the ground, or none.
    Walk,
    /// Jump.
    Jump,
    /// Knock out the wall faced.
    Dig,
    /// Put a wall in the cell faced.
    Build,
}

/// Which way the keys held point, on the ground (x, z): W or ↑ is −z (away
/// from the camera, which looks along −z), D or → is +x. Unit length, or zero.
pub fn direction(held: &KeysHeld) -> Vec2 {
    let x = held.axis(&[Key::KeyA, Key::ArrowLeft], &[Key::KeyD, Key::ArrowRight]);
    let z = held.axis(&[Key::KeyW, Key::ArrowUp], &[Key::KeyS, Key::ArrowDown]);
    Vec2::new(x, z).normalize_or_zero()
}

/// WASD or the arrows held say which way to walk, said when it changes; Space
/// jumps, F digs, G builds, each once a press.
#[derive(Ports, Default)]
pub struct Controller {
    #[input(requests = WINDOW_EVENTS)]
    pub events: In<Vec<InputEvent>>,
    #[outbox(requests = SIGNALS)]
    pub signals: Outbox<SignalMail>,
    held: KeysHeld,
    /// What it said last.
    walk: Vec2,
}

impl okami_engine::Controller for Controller {
    type Controls = Walker;
}

#[okami_block::block]
impl Block for Controller {
    fn process(&mut self, io: &Io) {
        let send = |signal: Signal, value| io.send(self.signals, SignalMail::from_controller::<Self>(signal, value));
        for event in io.read(self.events).iter() {
            self.held.hear(event);
            let walk = direction(&self.held);
            if std::mem::replace(&mut self.walk, walk) != walk {
                send(Signal::Walk, BehaviourValue::Vec3(Vec3::new(walk.x, 0.0, walk.y)));
            }
            let InputEvent::Key(key) = event else { continue };
            let signal = match key.key {
                Key::Space => Signal::Jump,
                Key::KeyF => Signal::Dig,
                Key::KeyG => Signal::Build,
                _ => continue,
            };
            if key.pressed && !key.repeat {
                send(signal, BehaviourValue::None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use okami_core::{KeyEvent, Modifiers, Timestamp};

    #[test]
    fn keys_point_the_way_relative_to_the_camera() {
        let toward = |keys: &[Key]| {
            let mut held = KeysHeld::default();
            for &key in keys {
                let (time, modifiers) = (Timestamp::default(), Modifiers::NONE);
                held.hear(&InputEvent::Key(KeyEvent { time, key, pressed: true, repeat: false, modifiers }));
            }
            direction(&held)
        };
        assert_eq!(toward(&[Key::KeyW]), Vec2::new(0.0, -1.0));
        assert_eq!(toward(&[Key::ArrowRight]), Vec2::new(1.0, 0.0));
        let diagonal = toward(&[Key::KeyW, Key::KeyD]);
        assert!((diagonal.length() - 1.0).abs() < 1e-6 && diagonal.x > 0.0 && diagonal.y < 0.0);
        assert_eq!(toward(&[Key::KeyW, Key::KeyS]), Vec2::ZERO, "opposites cancel");
    }
}
