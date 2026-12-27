//! The platformer's signals: what its rules say to a runner, and what its
//! player does; and what its behaviours can do.

use okami_ecs::Entity;
use okami_engine::ModuleError;
use okami_sim::behaviour_catalogue::OpInfo;
use okami_sim::{BehaviourEnum, BlockArgs, BlockContext, BlockWrites, Game, Messages, SignalMail};

use crate::run::Restart;

/// What a runner is told. Signals, not components written on it: one says
/// what it's from, which decides whether a client may guess it (okami's
/// docs/design/multiplayer.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// To a runner: back to where you began (it touched spikes, it fell off,
    /// the level starts again).
    Restart,
    /// From its player: run this way from now on: −1 left, 0 not at all, 1 right.
    Run,
    /// From its player: jump (true), and let go of it (false: a jump let go
    /// early is cut short).
    Jump,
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
    signals.send(SignalMail::to(runner, Signal::Restart, Default::default(), from));
}
