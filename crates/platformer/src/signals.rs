//! The platformer's signals, and what its behaviours can do.

use okami_ecs::Entity;
use okami_engine::ModuleError;
use okami_sim::behaviour_catalogue::OpInfo;
use okami_sim::{BehaviourEnum, BlockArgs, BlockContext, BlockWrites, Game, Messages, SignalMail};

use crate::run::Restart;

/// What the rules tell a runner. A signal, not a component written on it: it
/// says what it's from, which decides whether a client may guess it (okami's
/// docs/design/multiplayer.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// To a runner: back to where you began (it touched spikes, it fell off,
    /// the level starts again).
    Restart,
}

/// `restart` in an exec wire: the behaviour's own runner goes back to where
/// it began ([`Restart`]).
static RESTART: OpInfo =
    OpInfo::action("restart", &[], "Takes this runner back to where it began, standing still.");

fn restart(context: &BlockContext<'_>, _: &BlockArgs<'_>, writes: &mut BlockWrites) {
    writes.set(context.me(), Restart {});
}

pub(crate) fn register(game: &mut Game<'_>) -> Result<(), ModuleError> {
    game.signals::<Signal>();
    game.behaviour_action(&RESTART, restart)?;
    Ok(())
}

/// Sends `runner` back to where it began, `from` what did it.
pub(crate) fn send_back(signals: &mut Messages<SignalMail>, runner: Entity, from: Entity) {
    signals.send(SignalMail { to: runner, signal: Signal::Restart.into(), value: Default::default(), from });
}
