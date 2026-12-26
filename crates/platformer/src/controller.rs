//! The platformer's controller: the window's keys as the game's signals.
//! It runs beside the window, not in the sim (okami's
//! docs/design/multiplayer.md §4), so nothing in the sim knows of keys.

use okami_block::{Block, In, Io, Outbox, Ports};
use okami_core::{InputEvent, Key, KeysHeld};
use okami_engine::input::WINDOW_EVENTS;
use okami_sim::{BehaviourValue, SIGNALS, SignalMail};

use crate::{components::Runner, signals::Signal};

const LEFT: [Key; 2] = [Key::KeyA, Key::ArrowLeft];
const RIGHT: [Key; 2] = [Key::KeyD, Key::ArrowRight];
const JUMP: [Key; 3] = [Key::Space, Key::KeyW, Key::ArrowUp];

/// A/D or ←/→ held say which way to run ([`Signal::Run`]); Space, W or ↑ jump
/// for as long as they're held ([`Signal::Jump`]). Each said when it changes.
#[derive(Ports, Default)]
pub struct Controller {
    #[input(requests = WINDOW_EVENTS)]
    pub events: In<Vec<InputEvent>>,
    #[outbox(requests = SIGNALS)]
    pub signals: Outbox<SignalMail>,
    held: KeysHeld,
    /// What it said last.
    run: f32,
    jump: bool,
}

impl okami_engine::Controller for Controller {
    type Controls = Runner;
}

#[okami_block::block]
impl Block for Controller {
    fn process(&mut self, io: &Io) {
        let send = |signal: Signal, value| io.send(self.signals, SignalMail::from_controller::<Self>(signal, value));
        // One by one: a key pressed and let go within a step still jumps.
        for event in io.read(self.events).iter() {
            self.held.hear(event);
            let run = self.held.axis(&LEFT, &RIGHT);
            if std::mem::replace(&mut self.run, run) != run {
                send(Signal::Run, BehaviourValue::Number(run));
            }
            let jump = self.held.any(&JUMP);
            if std::mem::replace(&mut self.jump, jump) != jump {
                send(Signal::Jump, BehaviourValue::Bool(jump));
            }
        }
    }
}
