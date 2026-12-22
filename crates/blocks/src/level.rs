//! The level: lays a [`Tile`] on every face of its blocks a player could
//! reach, painted as the scene file says, and watches the goals.

use okami_block::{Block as OkamiBlock, In, Io, Out, Ports};
use okami_ecs::{Query, Spawn, Store, WorldTransform};
use okami_sim::{COLLISION_WORLD, Collision};
use okami_visual::{
    DebugDraw, Transform,
    glam::{IVec3, Quat, Vec3, Vec4},
    okami_asset::{Material, Mesh, Resource},
    static_mesh::MeshDraw,
};

use crate::{
    LEVEL_LAYER,
    components::{Block, Paint, Tile},
    grid::{BlockFace, Face},
};

/// What a painted `block` cell makes (the level's voxel brush type): a
/// unit block centred in its cell, drawn, solid on [`LEVEL_LAYER`], a
/// [`Block`] with nothing painted and no goals (the scene's overrides give
/// its faces theirs).
pub fn block(
    event: &okami_sim::voxel::VoxelEvent,
    mesh: &Resource<Mesh>,
    material: &Resource<Material>,
) -> okami_sim::voxel::MadeEntity {
    let mut draw = MeshDraw::new(mesh.clone(), material.clone());
    draw.color = Vec4::new(0.16, 0.18, 0.24, 1.0);
    let collider = okami_sim::Collider { layers: LEVEL_LAYER, ..okami_sim::Collider::cuboid(Vec3::ONE) };
    okami_sim::voxel::MadeEntity::new("block")
        .with(Transform::from_translation(event.voxels.centre(event.cell)))
        .with(draw)
        .with(collider)
        .with(Block::default())
}

/// How far a tile stands off its face (half its thickness).
pub const TILE_HEIGHT: f32 = 0.03;
/// How much of the face a tile covers.
const TILE_SIZE: f32 = 0.86;

/// A block's cell: where its entity is, rounded.
pub fn cell_of(world: &WorldTransform) -> IVec3 {
    world.matrix().w_axis.truncate().round().as_ivec3()
}

/// The level's block: once every [`Block`] is in the collision world, it
/// makes a tile for each face with no block against it (a [`Tile`] with
/// a thin box drawn on the face). Then, every step, it draws each goal on
/// its face and says once when every goal is met.
#[derive(Ports)]
pub struct Level {
    #[input]
    pub blocks: In<Query<(Block, WorldTransform)>>,
    #[input]
    pub tiles: In<Query<(Tile,)>>,
    #[input(requests = COLLISION_WORLD)]
    pub collision: In<Collision>,
    #[output]
    pub spawn: Out<Spawn>,
    #[output]
    pub set_tiles: Out<Store<Tile>>,
    #[output]
    pub set_transforms: Out<Store<Transform>>,
    #[output]
    pub set_draws: Out<Store<MeshDraw>>,
    #[output]
    pub draw: Out<DebugDraw>,
    tile_mesh: Resource<Mesh>,
    tile_material: Resource<Material>,
    /// The tiles are made.
    #[state]
    made: bool,
    /// Every goal was met (said once).
    #[state]
    complete: bool,
}

impl Level {
    pub fn new(tile_mesh: Resource<Mesh>, tile_material: Resource<Material>) -> Self {
        Self {
            blocks: In::default(),
            tiles: In::default(),
            collision: In::default(),
            spawn: Out::default(),
            set_tiles: Out::default(),
            set_transforms: Out::default(),
            set_draws: Out::default(),
            draw: Out::default(),
            tile_mesh,
            tile_material,
            made: false,
            complete: false,
        }
    }

    fn make_tiles(&mut self, io: &Io) {
        let (blocks, collision) = (io.read(self.blocks), io.read(self.collision));
        let blocks = blocks.view();
        // Wait for the tree: it's a step behind the blocks' transforms.
        if blocks.is_empty() || !blocks.iter().all(|(entity, _)| collision.contains(entity)) {
            return;
        }
        let (mut spawn, mut tiles) = (io.write(self.spawn), io.write(self.set_tiles));
        let (mut transforms, mut draws) = (io.write(self.set_transforms), io.write(self.set_draws));
        let mut count = 0;
        for (_, (block, world)) in blocks.iter() {
            let cell = cell_of(world);
            for face in Face::ALL {
                if collision.is_solid((cell + face.normal()).as_vec3(), LEVEL_LAYER) {
                    continue; // against another block: never seen, never reached
                }
                let at = BlockFace { block: cell, face };
                let paint = block.paint(face);
                let tile = spawn.spawn();
                tiles.set(tile, Tile { at, paint });
                transforms.set(tile, tile_placement(at));
                let mut draw = MeshDraw::new(self.tile_mesh.clone(), self.tile_material.clone());
                draw.color = paint.color();
                draws.set(tile, draw);
                count += 1;
            }
        }
        log::info!("level: {} blocks, {count} tiles", blocks.len());
        self.made = true;
    }
}

/// A tile on its face: a unit box flattened, its middle on the face.
fn tile_placement(at: BlockFace) -> Transform {
    let n = at.face.normal().as_vec3();
    Transform::from_translation(at.center())
        .with_rotation(Quat::from_rotation_arc(Vec3::Z, n))
        .with_scale(Vec3::new(TILE_SIZE, TILE_SIZE, TILE_HEIGHT * 2.0))
}

impl OkamiBlock for Level {
    fn process(&mut self, io: &Io) {
        if io.read(self.blocks).view().is_empty() {
            // No level (yet, or any more): the next one starts afresh. The
            // scene editor plays again with the same blocks, state and all.
            (self.made, self.complete) = (false, false);
            return;
        }
        if !self.made {
            self.make_tiles(io);
            return;
        }
        let (blocks, tiles) = (io.read(self.blocks), io.read(self.tiles));
        let tiles = tiles.view();
        let painted = |at: BlockFace| tiles.iter().find(|(_, (t,))| t.at == at).map(|(_, (t,))| t.paint);
        let mut draw = io.write(self.draw);
        let (mut goals, mut met) = (0, 0);
        for (_, (block, world)) in blocks.view().iter() {
            let cell = cell_of(world);
            for (face, want) in block.goals() {
                let at = BlockFace { block: cell, face };
                let done = painted(at) == Some(want);
                goals += 1;
                met += done as usize;
                draw_goal(&mut draw, at, want, done || self.complete);
            }
        }
        if goals > 0 && met == goals && !self.complete {
            self.complete = true;
            log::info!("level complete: all {goals} goals painted");
        }
    }
}

/// A goal on its face: a ring in the colour asked for, just above the
/// tile; filled white in the middle once it's met.
fn draw_goal(draw: &mut DebugDraw, at: BlockFace, want: Paint, met: bool) {
    let n = at.face.normal().as_vec3();
    let center = at.center() + n * (TILE_HEIGHT + 0.006);
    let (u, v) = at.tangents();
    let square = |half: f32| [center + (u + v) * half, center + (u - v) * half, center - (u + v) * half, center - (u - v) * half];
    let ring = square(0.24);
    for i in 0..4 {
        draw.line_width(ring[i], ring[(i + 1) % 4], 5.0, want.color());
    }
    if met {
        let [a, b, c, d] = square(0.1);
        draw.triangle(a, b, c, Vec4::ONE).triangle(a, c, d, Vec4::ONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use okami_ecs::{DynamicDelta, Ecs, Entity, Parent, Prefab, Scene, SceneBackend};
    use okami_sim::{Collider, GameBlock, SimParallel, SimSettings};
    use okami_visual::okami_asset::{ContentPort, Registry};

    /// The scene editor's ▶, ■, ▶: the same blocks, a new world each time.
    #[test]
    fn a_level_played_again_gets_its_tiles_again() {
        let registry = Registry::new();
        let mesh = registry.load(&ContentPort::<Mesh>::made_in_code(|_| {}), "gen:tile.mesh");
        let material = registry.load(&ContentPort::<Material>::made_in_code(|_| {}), "gen:tile.material");
        let ecs = Ecs::new();
        let settings = SimSettings { deltas: 1000, fixed_dt: Some(0.1), ..SimSettings::default() };
        let parallel = SimParallel::default().with_game([GameBlock::new("level", Level::new(mesh, material))]);
        let mut sim = okami_sim::workstream_with_parallel(&settings, &ecs, parallel).unwrap();
        for play in 1..=3 {
            {
                // The level's root, as a scene instance's (colliders need a
                // scene above them): a `Prefab` of an empty scene.
                let scene = registry.insert(&ContentPort::made_in_code(|_| {}), "gen:level", Scene::default(), DynamicDelta::new());
                let mut world = ecs.world_mut();
                world.set_asset(scene.key(), SceneBackend::Loaded(Arc::new(DynamicDelta::new())));
                let level = world.spawn();
                world.insert(level, Prefab::new(scene));
                for x in 0..2 {
                    let block = world.spawn();
                    world.insert(block, Parent::new(level));
                    world.insert(block, Block::default());
                    world.insert(block, Collider::default().with_layers(LEVEL_LAYER));
                    world.insert(block, Transform::from_translation(Vec3::X * x as f32));
                }
            }
            for _ in 0..5 {
                sim.step();
            }
            let tiles = ecs.world().storage::<Tile>().map_or(0, |s| s.len());
            assert_eq!(tiles, 10, "play {play}: two blocks' faces, but the two between them");
            let mut world = ecs.world_mut();
            let all: Vec<Entity> = world.entities().collect();
            all.into_iter().for_each(|entity| {
                world.despawn(entity);
            });
            drop(world);
            sim.step(); // the stop's
        }
    }
}
