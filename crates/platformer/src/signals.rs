//! The platformer's signals: what its level says to a runner, and what its
//! player does.

use okami_sim::BehaviourEnum;

/// What a runner is told. Signals, not components written on it: one says
/// what it's from, which decides whether a client may guess it (okami's
/// docs/design/multiplayer.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// To a runner: back to where you began (the level starts again).
    Restart,
    /// From its player: run this way from now on: −1 left, 0 not at all, 1 right.
    Run,
    /// From its player: jump (true), and let go of it (false: a jump let go
    /// early is cut short).
    Jump,
}
