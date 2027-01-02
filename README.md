# okami-demos

An okami project holding demos of the engine: **blocks**, a puzzle game,
**maze**, a character walked around a block maze, a room made of **CSG**
shapes to walk around in, **platformer**, a 2D platformer,
**particles**, a camp at night to look at, **first person**, okami's
first person character in a small course, **terrain**, hills to walk over, and
**third person**, ruins to climb about in with okami's third person character.

**Download:** the newest build for Windows, macOS (Apple silicon) and Linux is under
[Releases](https://github.com/UniqueUpToPermutation/okami-demos/releases/latest):
unpack it and start `okami-demos`. The programs aren't signed, so the system asks first: on Windows,
*More info ▸ Run anyway*; on macOS, run `xattr -dr com.apple.quarantine okami-demos-macos` on the unpacked
folder in a terminal. Linux needs a Vulkan driver and ALSA. To play together, everybody takes the same build.

**Play:** `cargo run -p app` opens the **menu**
(`content/scenes/menu.scene.toml`): left and right (or a click) turn through the
demos, Enter (or a click on the middle one) starts it, and Esc comes back. What
the menu does is behaviours in Rust (`crates/menu`), components of its scene's
entities: `CardRow` and `Card` turn the row and start a demo, `ModeSwitch`,
`SessionStatus` and `AddressField` are the multiplayer switch and what's under
it, and `BackToMenu` (`prefabs/back_to_menu.prefab.toml`, placed in every demo)
returns on Esc. To start one demo straight away, name its scene:
`OKAMI_SCENE=scenes/maze.scene.toml cargo run -p app`, or add
`?scene=scenes/maze.scene.toml` to the web page's address.

**With somebody else** (being built): the menu's switch (Tab, or a click).
*Singleplayer* steps the game once per frame; *Multiplayer* hosts a game,
says the address others join it at, and shows who's there by the figures at the top right (your system may ask whether to let it through the
firewall). To join one instead, type its address and press Enter. The host
chooses the demos; Esc leaves its game and hosts your own again.

On one computer, two windows: only one program can host at the usual port, so
start them with their parts given:

```sh
OKAMI_HOST=1 cargo run -p app             # window 1: player 1
OKAMI_JOIN=127.0.0.1 cargo run -p app     # window 2: player 2 (the same build and content, or it's refused)
```

The second follows the first into whatever demo they start. Every demo but the particles has up to four players, each with a runner, walker or
cube in a colour of their own; whoever joins after the fourth watches.

**In a browser:** the demos are also one web page, for browsers with WebGPU:

```sh
cargo run --manifest-path .okami/Cargo.toml -p xtask -- web --dev --open   # build it and try it here
```

`.github/workflows/pages.yml` publishes it to GitHub Pages on every push to
`main` (once, in the repository's settings: Pages ▸ Source ▸ GitHub Actions).
A phone can start a demo by a tap, but only blocks plays without a keyboard.

**A new demo** is a new card in `menu.scene.toml`: copy a card's five
entities, name the scene and its `place` in the row in its `Card`, and give it a picture
(`content/menu`, 640 × 360) with a generator of its own; then place
`back_to_menu.prefab.toml` in the demo's scene. `crates/app/tests/menu.rs`
checks that every scene has both, and goes into every demo and back.

## blocks

A puzzle game (`crates/blocks`, `content/scenes/level.scene.toml`). You are a cube rolling over a floating
collection of blocks, with no gravity (walls and ceilings are floors
too). You stand on every block face you touch: at the foot of a wall, both
the floor and the wall, and you can roll on from either. Landing on a white face paints it your colour; landing on a painted
face gives you its colour. A level asks for certain faces in certain
colours (rings pulsing out from the middle, white once met); paint them all to finish it. Landing on several faces
at once paints all the white ones in the colour you came with; a painted one
gives you its colour (if several are, the one you rolled onto first).

**Play:** choose it in the menu, or ▶ in the scene editor with
`level.scene.toml` open. Click any face you can
reach, however far, and you roll there by the shortest way: under the mouse
it fills with your colour, and a line shows the way you'll take, faint where
blocks hide it. Every face you land on along the way counts. The arrows or
WASD turn the camera a quarter around the level: left, right, over the top
or underneath. Q and E roll it a quarter about the third axis, the one those
leave alone: Q to the left, E to the right.

**With others** you share the level, its paint and its goals: the cubes start red, blue, green and yellow. A click sends only your own.
No two are ever in the same cell: once a cube sets out, its whole way is its own until it has left it behind, and the others
roll around it, or stay where they are if there's no other way (then no line is shown).

**The game** (`crates/blocks`):

- `grid.rs`: the rules of moving (which faces it stands on, rolling flat or
  over an edge) and
  how a roll turns. Plain maths, unit-tested.
- `level.rs`: the `block` brush type (the level's blocks are a voxel
  grid's cells, okami's voxel brushes): a block and a `Tile` entity on each
  open face, which holds its paint and goal; a painted face or a goal is an
  override of its tile in the scene (`BrushOverride`: the cell and the
  face's name, with its own `Tile`). `Tiles` (in the scene editor too)
  keeps tiles drawn in their paint and a pulse under each goal
  (`GoalPulse`, `content/blocks/goal.material.toml`: a sine wave of the
  distance from the face's middle, its phase moving with time); `Goals`, a behaviour on the level's `blocks`,
  says when every goal is met. `tests/level.rs` plays the level and checks
  its blocks, tiles and goals.
- `signals.rs`: the signals behaviours send one another: an enum, with what
  each is for. Add a variant to have a new one; VS Code offers them in a
  drop-down, and a scene naming another doesn't load.
- `roller.rs`: how a player gets about, `Roller`: a behaviour in Rust (okami's docs/design/rust-behaviours.md).
- `behaviours.rs`: the game's own blocks for behaviours' graphs: `face_at` (the
  face a raycast hit),
  `quarter_turn` (makes the timeline that turns the camera).
- `navigation.rs`: okami's `NavGraph` of every way to roll over the blocks
  (an entity per empty cell beside a block and per roll), under the
  entity with a `RollGraph`; when a block moves, those that differ are made or taken away.
- `ways.rs`: whose cells are whose: the enum `Rolls` has the rules `find_path` can go by (`unoccupied`), and who goes of two that
  set out at once. `tests/ways.rs` sends four cubes everywhere at once.
- `player.rs`: paints where the player lands, colours its body; who joins where another cube is starts beside it.
- `controller.rs`: `CharacterController`, a behaviour in Rust: every step, the way to the face under
  the mouse, drawn with okami's debug drawing.

**Moving is three behaviours**, one of them a graph in a scene, edited in VS Code's
Behaviours tab, and two in Rust:

- `steer` (`controller.prefab.toml`): a click → `raycast` → `face_at` → the
  signal `move` to the player that's played here (okami's `own_player`).
- `CharacterController` (`controller.rs`; on the same entity as `steer`): shows the way there first, found
  as `Roller` finds it (`behaviours::way`).
- `Roller` (`roller.rs`; on the player in `player.prefab.toml`): on `move`, if its state machine, `player`,
  is `idle` (otherwise nothing), it finds the way with okami's
  `find_path` (A* through the `NavGraph` on the level's `blocks`, found by its
  tag, `navigation`), and makes one timeline in the level for all of it, which also says
  each face it lands on (`Standing`: `player.rs` paints them). How long each roll takes is its field `roll_time`.

**The camera is another**, `turn` (`camera.prefab.toml`): each key sends it the
signal `turn` with the axis to turn about; `quarter_turn` makes the timeline.
Pressed while it's turning (its state machine, `camera`, says so), the last
key is kept in `next` and done after. `turn_time` is how long a quarter takes.
It turns about where its instance is in the level.

**Scenes** (`content/scenes`): `level.scene.toml` (blocks,
each a `Block` + `BoxCollider` + mesh; lights; one instance each of
the next three), `player.prefab.toml` (the player and its *idle*/*rolling*
state machine), `controller.prefab.toml` (the controller's settings),
`camera.prefab.toml` (the camera, on the rig that turns it).
Meshes and materials: `content/blocks/`, a file each.

**Look without a window:** `cargo run -p blocks --example snapshot --
<seconds> <out.png> ["x,y,z,up;..."] ["ArrowLeft,KeyW"]` renders the game
offscreen at that moment, optionally sending the player from place to place
and pressing keys first.

## maze

A character walked out of a block maze (`crates/maze`,
`content/scenes/maze.scene.toml`), on okami's kinematic bodies: the
character is a `KinematicBody` (mass 80) beside a capsule `Collider`, and
okami's solver slides it along walls, steps it over curbs and onto the
elevator, lets it push crates (bodies of mass 20) and carries it on the
elevator (a body of infinite mass). Gravity and jumping are the game's.

**Play:** `OKAMI_SCENE=scenes/maze.scene.toml cargo run -p app`, or ▶ in the
scene editor with `maze.scene.toml` open (the editor shows the maze as the
game makes it). WASD or the arrows walk, Space
jumps. Pale low curbs are stepped over, the pale higher ledges jumped onto,
crates pushed; F digs out the wall faced and G builds one; the orange elevator goes up to the plateau with the goal
(the pulsing ring). Stand on it to get out: it turns green, and the log
says how long you took.

**The game** (`crates/maze`):

The maze is a **voxel grid** (okami's voxel brushes,
`.okami/docs/design/brushes.md`): a `VoxelGrid`, and the `BrushSets` beside it whose palette names the
maze's types (wall, curb, ledge, plateau, goal, elevator, crate). Its chunk
generator makes the floor and the static cells; its brush types make the
things. Until the scene editor paints grids, draw a maze as text and turn
it into a grid's TOML with `cargo run -p maze --example rows -- <file>`
(the scene's header has the maze drawn).

- `components.rs`: `Maze` (the chunk generator's settings: heights,
  colours, crate mass, `rebuild_after`) and `Facing` (the body that
  turns to face where its walker walks). All the rest are behaviours in Rust (okami's
  docs/design/rust-behaviours.md), each on the entity it's about:
- `build.rs`: the chunk generator (`chunk`: a floor, and runs of a block
  merged into the largest boxes, so walls have no seams to catch on;
  `merge` unit-tested), the brush types' block (`MazeBrush`: a crate, an
  elevator, a goal; made again when the `Maze` changes), and `legend`
  (the text form's characters).
- `walk.rs`: `Walker`, the keys held into its velocity (speed, acceleration, jump, gravity; from last step's
  `KinematicMotion`: what the velocity became, whether it's on the ground), turning its body; `Falls`, gravity for crates.
- `players.rs`: up to four players (`prefabs/walker.prefab.toml`, in the maze and the CSG courtyard): the camera on one's
  own walker (`Chase`), each in its player's colour (`PlayerColor`).
- `dig.rs`: `Digger`, beside a `Walker`: digging and building, by signals to the grid (at the host, playing together).
- `props.rs`: an elevator (`Shuttle`), the goal (`Goal`) and the ring over it (`GoalRing`, each player's own).
- `tests/scene.rs`: the scene's grid reads, the player stands on floor,
  and the goal can be reached; `tests/dump.rs`: played and dumped, the
  grid left out (its walls written), loaded again.

The app registers both games' blocks; each acts only on its own
components, so the scene decides which plays.

**Look without a window:** `cargo run -p maze --example snapshot --
<seconds> <out.png> ["KeyD:1.5,KeyW:1.0"] [--trace]` renders it offscreen at
that moment, holding keys one after another first (`--trace` prints where
the walker is every half second).

## platformer

A 2D platformer (`crates/platformer`, `content/scenes/platformer.scene.toml`;
okami's docs/design/2d.md): the scene has a `Scene2D` and an orthographic
camera, and the scene editor shows it flat. A/D or ←/→ run; Space, W or ↑
jump (hold for a higher jump). Take the coins, keep off the spikes, reach the flag.

**Play:** `OKAMI_SCENE=scenes/platformer.scene.toml cargo run -p app`, or ▶
in the scene editor with `platformer.scene.toml` open. Paint the level with B
(the tiles are in the Brush Palette).

**The game** (`crates/platformer`):

- `lib.rs`: the level is a **pixel grid**, and each tile type is a pixel brush
  showing its part of `content/icons/platformer.png` (also its palette icon).
- `level.rs`: the `platforms` chunk generator merges the solid tiles
  (ground, dirt, brick) into rectangles (okami's `Collider2D`: 3D colliders
  flattened onto z = 0; a body with one never moves along z). `Level`, a behaviour on the scene's `rules`, takes coins (their
  cells erased at run time); the flag celebrates (`rings`, in the scene) and starts the level again, by the signal `restart` to each runner.
- `run.rs`: `Runner`, a behaviour, turns the keys into its velocity on a kinematic
  body (gravity, coyote time, a jump buffer, a jump cut when the key is
  let go), shows its sprite, and goes back to its start from spikes or after a fall.
  `Follow` moves the camera after the runner.

**Tests:** `tests/play.rs` plays it by keys (land, run into the bricks,
jump onto them for the coin, fall off and start again); `tests/editor.rs`
opens it in the editor (flat); `tests/rewind.rs` plays every ten steps twice,
going back in between, and compares (okami's docs/design/multiplayer.md): state
kept outside a component fails it.

**Look without a window:** `cargo run -p platformer --example snapshot -- out.png`.

## particles

A camp at night (`content/scenes/particles.scene.toml`), to look at rather than play: a campfire, a blue brazier,
a chimney's smoke, a fountain and a wisp. Each effect is a file in `content/particles`
(`embers.particles.toml`), given off by an entity with a `ParticleEmitter`; the brazier's are the
campfire's in blue (`blue_flame`, `blue_embers`). Their size and colour are tracks, keyed over each particle's
life. `embers` is moved by a WGSL function of its own (`embers_update.wgsl`), the others by the engine's. In VS Code
an effect opens in the inspector, playing, its tracks under its parameters; its *Particle function* tab shows that
WGSL, and a variable clicked there is seen for every particle. The scene's play in the scene editor without ▶. (How they work: okami's `docs/design/particles.md`.)

## first person

okami's own first person character (its `docs/design/first-person.md`), in a small course
(`content/scenes/first_person.scene.toml`): stairs, a ramp, crates to jump up, a passage to crouch
through. WASD and the mouse, Space jumps, Ctrl or C crouches. The scene places the
engine's prefab for each player; how it moves is on their `FirstPerson`, in Properties. In ▶, click
the viewport to give it the mouse, and Esc takes it back.

## terrain

Half a kilometre of hills with mountains round them (`content/scenes/terrain.scene.toml`), walked over as the course above is: the
same character and keys. Up the hill ahead is a ring of stones. The land is a grey picture, `content/terrain/hills.heightmap.png`: a pixel
a metre, 16 bits each, white 90 m over black. Its entity has a `Terrain`, which draws it, and a `Collider` with `shape = "terrain"`, which makes
it solid. The shadows reach as far as the hills by the render profile `outdoors` (`config/profiles/render/outdoors.toml`). (How it works: okami's
`docs/design/terrain.md`.)

The pines and boulders are points of the terrain's (`Points`), and what each makes is in its `PointBrushes`: the prefabs
`content/terrain/pine.prefab.toml` and `boulder.prefab.toml`. To place more, select the terrain in the scene editor, press B, take the
toolbar's *Place* and pick one in the Brush Palette; Ctrl or Cmd takes them away. They go with the ground when it's sculpted.
(okami's `docs/design/terrain-brushes.md` §6.)

`crates/app/tests/terrain.rs` walks up to the stones, and tries to climb out over the mountains on each side;
`OKAMI_PICTURES=<folder> cargo test --test terrain pictures` saves what it sees on the way.

## third person

okami's third person character (its `docs/design/third-person.md`) in ruins (`content/scenes/third_person.scene.toml`). WASD and the
mouse; Space jumps, a tap of Shift switches between running and walking, and the right mouse button held makes it strafe, facing where the
camera looks. Eight crystals are about: on the blocks beside the start, among the columns, up the pillars, over the ferry. Each one
touched flies to the beacon in the middle, and when it has them all it burns for a while, then sends them home.

- **How it moves** is the `ThirdPerson` on each player (Properties): speeds, how high it jumps, how fast it turns.
- **How it looks moving** is its animation tree, `content/ruins/person.animation.toml`: which clip of the mannequin's plays at which speed
  and in which direction, and when its feet are held on the ground.
- **The rules** are three behaviours in Rust, `crates/ruins`: `Crystal`, `Beacon` and `Ferry`, components of the scene's entities.
- **The ruins** are one CSG object: select it and press B to push its walls about.

`crates/app/tests/third_person.rs` plays it, every crystal in turn, the jumps and the ferry too;
`OKAMI_PICTURES=<folder> cargo test --test third_person pictures` saves what it sees on the way. `third_person_network.rs` has a guest take one.

The mannequin and its clips are from Quaternius' Universal Animation Library (CC0, `content/ruins/LICENSE-mannequin.md`).

## The project

- `config/engine.toml`: which modules the engine creates, and their settings;
  `config/render.toml` and `config/audio.toml`: the renderer's and the audio's.
- `content/`: textures, sounds and other assets.
- `crates/`: this project's code. `app` is the binary; add module crates
  next to it and register them in `app/src/main.rs`, a game in `app/src/lib.rs`.
- `.okami/`: okami itself, a git submodule pinned to the commit this project
  builds against.

**On GitHub** (`.github/workflows`):

- `ci.yml`: on every pull request into `main`, clippy and the tests on Linux,
  Windows and macOS, and the web page built. `CI result` is the one check to
  require in `main`'s ruleset. The Rust jobs run on `main` too, so that pull
  requests start with its cache of compiled dependencies.
- `pages.yml`: on every push to `main` (so every merge), builds the page and
  publishes it.
- `web.yml`: how the page is built, called by both.
- `release.yml`: on every push to `main`, builds the downloads and puts them in the release `latest`
  in place of the last ones. Run by hand on another branch, or on a pull request changing how they're
  built, it only keeps them with the run.

Clone it with `git clone --recurse-submodules <url>` (or run
`git submodule update --init` after a plain clone): without `.okami` it
can't build.

**Changing okami for this project:** edit it in `.okami`, commit there, then
commit the project (its `.okami` shows as changed: the new commit it points
at). `git push` in the project pushes okami's new commits first. To take a
newer okami: `git -C .okami pull`, then commit the project. A new project
sets these for itself (`git config` in the project; do the same in a clone):

    git config submodule.recurse true
    git config push.recurseSubmodules on-demand

Run it with `cargo run -p app` (or the VS Code task "okami: run project").
With the okami VS Code extension open, **okami Debugging** in the activity bar
can draw the navigation graph over the level while it plays (*Visualizers*), and
the engine's workstreams and compute
graph show up there.
