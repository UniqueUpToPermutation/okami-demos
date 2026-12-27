//! The game's components: those scene files hold ([`Tile`] in overrides,
//! [`Player`], [`PlayerBody`], [`CharacterController`]), those the level's
//! brush makes ([`Block`], [`Tile`], [`TileFace`]) and those the game's
//! blocks put on entities as it runs ([`PlayerState`], [`MoveOrder`]).

use okami_ecs::{Component, Entity};
use okami_visual::glam::{IVec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::grid::{BlockFace, Face, Move};

/// A colour a face is painted, or the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    /// Not painted yet: the player paints it.
    #[default]
    White,
    Red,
    Blue,
    Green,
    Purple,
    Yellow,
    Orange,
}

impl Paint {
    /// A player of this colour lands on `faces` at once, the one it rolled
    /// onto first: the colour it is then. The painted ones give it theirs
    /// (several: the first); the white ones are painted the colour it came
    /// with, whatever it turns.
    pub fn after_landing(self, faces: impl IntoIterator<Item = Paint>) -> Paint {
        faces.into_iter().find(|&paint| paint != Paint::White).unwrap_or(self)
    }

    /// How it's drawn (linear RGB, opaque).
    pub fn color(self) -> Vec4 {
        match self {
            Paint::White => Vec4::new(0.85, 0.85, 0.82, 1.0),
            Paint::Red => Vec4::new(0.85, 0.08, 0.06, 1.0),
            Paint::Blue => Vec4::new(0.06, 0.22, 0.9, 1.0),
            Paint::Green => Vec4::new(0.08, 0.7, 0.15, 1.0),
            Paint::Purple => Vec4::new(0.45, 0.1, 0.8, 1.0),
            Paint::Yellow => Vec4::new(0.95, 0.75, 0.05, 1.0),
            Paint::Orange => Vec4::new(0.95, 0.35, 0.03, 1.0),
        }
    }
}

/// A block of the level: one cell, at its entity's (integer) position,
/// made by the level's `block` brush (a cell of its voxel grid). It needs
/// a `Collider` too: that's how the game knows the cell is solid. Its
/// faces are entities of their own, each a [`Tile`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {}

impl Component for Block {}

/// A face's goal: a colour, or none (a [`Paint`] or nothing, as one
/// drop-down).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    /// Anything goes.
    #[default]
    None,
    White,
    Red,
    Blue,
    Green,
    Purple,
    Yellow,
    Orange,
}

impl Goal {
    pub fn paint(self) -> Option<Paint> {
        Some(match self {
            Goal::None => return None,
            Goal::White => Paint::White,
            Goal::Red => Paint::Red,
            Goal::Blue => Paint::Blue,
            Goal::Green => Paint::Green,
            Goal::Purple => Paint::Purple,
            Goal::Yellow => Paint::Yellow,
            Goal::Orange => Paint::Orange,
        })
    }
}


/// The player: on the root of the player's scene (`prefabs/player.prefab.toml`).
/// Where it starts is where its entity is (rounded to a cell): an empty
/// cell beside a block.
///
/// ```toml
/// [entity.Player]
/// color = "red"   # what it paints with at first
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Player {
    pub color: Paint,
}

impl Default for Player {
    fn default() -> Self {
        Self { color: Paint::Red }
    }
}

impl Component for Player {}

/// What the player's colour shows on: a mesh under the [`Player`] entity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerBody {}

impl Component for PlayerBody {}

/// Its entity becomes okami's `NavGraph` of every way to roll over the level's
/// blocks, made by [`Navigation`](crate::navigation::Navigation): what
/// `find_path` finds the player's way through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollGraph {}

impl Component for RollGraph {}

/// The character controller (`prefabs/controller.prefab.toml`): shows where
/// the player can go. Of its scene's behaviours, `steer` sends it there,
/// `hints` says what to show.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CharacterController {
    /// How wide its lines are, in pixels: the outline of the place under the
    /// mouse and the way there are drawn in proportion.
    pub line_width: f32,
}

impl Default for CharacterController {
    fn default() -> Self {
        Self { line_width: 3.0 }
    }
}

impl Component for CharacterController {}

// ---- made as the game runs ---------------------------------------------------------

/// A block's face, as drawn, and responsible for its colour: made by the
/// `block` brush for every face with no block against it, a child of the
/// grid; drawn in its `paint` (the level keeps the drawing in step). Its
/// paint at the start and its goal are set in the scene by overriding it
/// (a `BrushOverride` named for its face: `top`, `bottom`, `right`,
/// `left`, `front`, `back`), each a drop-down in the scene editor's
/// Properties. The player paints it as it lands.
///
/// ```toml
/// [[entity]]
/// name = "blue start"
/// parent = "grid"
/// [entity.BrushOverride]
/// cell = [-1, 0, 1]
/// name = "top"
/// [entity.Tile]
/// paint = "blue"        # painted blue from the start
/// goal = "red"          # the level asks for it in red
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Tile {
    pub paint: Paint,
    pub goal: Goal,
}

impl Component for Tile {}

/// Which face of its block a [`Tile`] is (the brush's; with where the tile
/// is in the world, which block: [`TileFace::at`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileFace {
    pub face: Face,
}

impl Component for TileFace {}

/// On a scene's root: the cells of the scene's blocks its roll graphs
/// were made from ([`Navigation`](crate::navigation::Navigation): made
/// again when they change). Sorted, so the same blocks make the same graph.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollCells {
    pub cells: std::collections::BTreeSet<[i32; 3]>,
}

impl Component for RollCells {}

/// On a scene's root: whether its level is complete
/// ([`Level`](crate::level::Level): said once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelProgress {
    pub complete: bool,
}

impl Component for LevelProgress {}

/// On the entity that draws a tile's goal ([`Tiles`](crate::level::Tiles)
/// makes one under each tile with a goal: the `goal` material's pulsing
/// rings). Registered so a dump writes it and loading the dump reuses it
/// rather than making a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalPulse {}

impl Component for GoalPulse {}

impl TileFace {
    /// The block face this tile is on, from where the tile is (its middle
    /// on the face's).
    pub fn at(self, world: &okami_ecs::WorldTransform) -> BlockFace {
        let middle = world.matrix().w_axis.truncate();
        let block = (middle - self.face.normal().as_vec3() * 0.5).round().as_ivec3();
        BlockFace { block, face: self.face }
    }
}

/// How far the player is on its way: given to it by the timeline that rolls
/// it ([`roll_timeline`](crate::behaviours)), each time it lands; answered
/// by the painting ([`PlayerPaint`](crate::player::PlayerPaint)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    /// Every face it has rolled onto since it set out, in order. All of
    /// them, not the last alone: two landings in one long step both count.
    pub landed: Vec<BlockFace>,
}

impl Component for Standing {}

/// The way a player set out on: given to it as its timeline is made
/// ([`roll_timeline`](crate::behaviours)). What's still ahead of it is its own ([`ways`](crate::ways)).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub from: IVec3,
    pub rolls: Vec<WayRoll>,
}

impl Component for Way {}

/// One roll of a [`Way`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WayRoll {
    /// The empty cell it swings through, over an outer edge.
    pub through: Option<IVec3>,
    pub to: IVec3,
}

/// On a node of a [`RollGraph`]: the empty cell it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollCell {
    pub graph: Entity,
    pub cell: IVec3,
}

/// Each program makes the graph's nodes and edges by itself, from the level's blocks: they're neither sent nor saved.
impl Component for RollCell {
    const MADE: bool = true;

    fn made_from(&self) -> Option<(Entity, String)> {
        Some((self.graph, format!("cell {}", self.cell)))
    }

    fn map_entities(&mut self, map: &mut dyn FnMut(Entity) -> Entity) {
        self.graph = map(self.graph);
    }
}

/// On an edge of a [`RollGraph`]: the roll it is, either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollEdge {
    pub graph: Entity,
    /// The cells it joins.
    pub cells: [IVec3; 2],
    /// The empty cell a cube swings through, over an outer edge.
    pub through: Option<IVec3>,
}

impl Component for RollEdge {
    const MADE: bool = true;

    fn made_from(&self) -> Option<(Entity, String)> {
        Some((self.graph, format!("roll {} {}", self.cells[0], self.cells[1])))
    }

    fn map_entities(&mut self, map: &mut dyn FnMut(Entity) -> Entity) {
        self.graph = map(self.graph);
    }
}

/// The way to show, on the controller: given to it by its behaviour `hints`
/// ([`draw_path`](crate::behaviours)) every step, drawn by [`DrawHints`](crate::controller::DrawHints).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathHint {
    /// The rolls there, in order; none: nothing to show.
    pub rolls: Vec<Move>,
}

impl Component for PathHint {}

/// Where the player stands and its colour: kept on the [`Player`] entity by
/// the painting ([`PlayerPaint`](crate::player::PlayerPaint)).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    /// The cell it's in: it stands on every block beside it
    /// ([`grid::contacts`](crate::grid::contacts)).
    pub cell: IVec3,
    pub color: Paint,
}

impl Component for PlayerState {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_on_several_faces_at_once() {
        use Paint::*;
        assert_eq!(Red.after_landing([White, White]), Red);
        assert_eq!(Red.after_landing([White, Blue]), Blue);
        assert_eq!(Red.after_landing([Green, Blue]), Green);
    }

    #[test]
    fn a_tiles_paint_and_goal_are_choices() {
        let tile: Tile = toml::from_str("paint = \"blue\"\ngoal = \"red\"").unwrap();
        assert_eq!(tile, Tile { paint: Paint::Blue, goal: Goal::Red });
        assert_eq!(toml::from_str::<Tile>("").unwrap(), Tile::default(), "white, no goal");
        // What the scene editor's Properties offers: a drop-down for each.
        let choices = okami_ecs::field_choices::<Tile>();
        assert_eq!(choices.len(), 2);
        assert_eq!(choices["paint"][0], "white");
        assert_eq!(choices["goal"][0], "none");
    }

    #[test]
    fn a_tile_knows_its_block_from_where_it_is() {
        let at = |x: f32, y: f32, z: f32, face| {
            let world = okami_ecs::WorldTransform(okami_visual::glam::Mat4::from_translation(okami_visual::glam::Vec3::new(x, y, z)));
            TileFace { face }.at(&world)
        };
        assert_eq!(at(0.0, 0.5, 0.0, Face::PosY), BlockFace { block: IVec3::ZERO, face: Face::PosY });
        assert_eq!(at(-1.5, 0.0, 1.0, Face::NegX), BlockFace { block: IVec3::new(-1, 0, 1), face: Face::NegX });
    }
}
