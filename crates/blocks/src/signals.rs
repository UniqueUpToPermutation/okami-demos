//! The game's signals: what the scenes' behaviours say to one another
//! (their `on` and `send` nodes), each a variant here. A scene naming one
//! that isn't doesn't load. Files write them in `snake_case`.

use okami_sim::BehaviourEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, BehaviourEnum)]
pub enum Signal {
    /// To the player: go to a face (its value, as `face_at` gives it).
    Move,
    /// To the camera: turn a quarter about one of its own axes (its value).
    Turn,
}
