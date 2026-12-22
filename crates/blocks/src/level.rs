//! The level: its blocks are a voxel grid's cells (okami's voxel brushes),
//! each made by the `block` brush ([`BlockBrush`]) with a [`Tile`] entity
//! on every face a player could reach; [`Level`] keeps each tile drawn in
//! its paint and watches the goals.

use std::sync::Arc;

use okami_block::{Block as OkamiBlock, In, Io, Out, Ports};
use okami_ecs::{Query, Store, WorldTransform};
use okami_sim::{
    Collider,
    voxel::{MadeEntity, VOXEL_EVENTS, VoxelChange, VoxelEvents, VoxelGrid, VoxelMade},
};
use okami_visual::{
    DebugDraw, Transform,
    glam::{IVec3, Quat, Vec3, Vec4},
    okami_asset::{Material, Mesh, Resource},
    static_mesh::MeshDraw,
};

use crate::{
    LEVEL_LAYER,
    components::{Block, Paint, Tile, TileFace},
    grid::{BlockFace, Face},
};

/// How far a tile stands off its face (half its thickness).
pub const TILE_HEIGHT: f32 = 0.03;
/// How much of the face a tile covers.
const TILE_SIZE: f32 = 0.86;
/// How a block is drawn under its tiles (the gaps between them).
const BLOCK_COLOR: Vec4 = Vec4::new(0.16, 0.18, 0.24, 1.0);

/// The palette type of the level's blocks.
pub const BLOCK: &str = "block";

/// A block's cell: where its entity is, rounded.
pub fn cell_of(world: &WorldTransform) -> IVec3 {
    world.matrix().w_axis.truncate().round().as_ivec3()
}

/// The meshes and materials blocks and tiles are drawn with.
#[derive(Clone)]
pub struct LevelAssets {
    pub block_mesh: Resource<Mesh>,
    pub block_material: Resource<Material>,
    pub tile_mesh: Resource<Mesh>,
    pub tile_material: Resource<Material>,
}

/// The name of the tile on `face` (what an override of it names).
pub fn face_name(face: Face) -> &'static str {
    match face {
        Face::PosY => "top",
        Face::NegY => "bottom",
        Face::PosX => "right",
        Face::NegX => "left",
        Face::PosZ => "front",
        Face::NegZ => "back",
    }
}

/// What a `block` cell makes, in the grid's space: the block (centred in
/// its cell, drawn, solid on [`LEVEL_LAYER`]) and a white [`Tile`] with no
/// goal on each face with no block against it (named by [`face_name`]:
/// the scene's overrides give them paint and goals).
pub fn block(voxels: &VoxelGrid, cell: IVec3, assets: &LevelAssets) -> Vec<MadeEntity> {
    let centre = voxels.centre(cell);
    let mut draw = MeshDraw::new(assets.block_mesh.clone(), assets.block_material.clone());
    draw.color = BLOCK_COLOR;
    let collider = Collider { layers: LEVEL_LAYER, ..Collider::cuboid(Vec3::ONE) };
    let mut made =
        vec![MadeEntity::new("block").with(Transform::from_translation(centre)).with(draw).with(collider).with(Block {})];
    for face in Face::ALL {
        if voxels.kind_at(cell + face.normal()).is_some_and(|k| &**k == BLOCK) {
            continue; // against another block: never seen, never reached
        }
        let n = face.normal().as_vec3();
        let placement = Transform::from_translation(centre + n * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Z, n))
            .with_scale(Vec3::new(TILE_SIZE, TILE_SIZE, TILE_HEIGHT * 2.0));
        let mut draw = MeshDraw::new(assets.tile_mesh.clone(), assets.tile_material.clone());
        draw.color = Paint::White.color();
        made.push(MadeEntity::new(face_name(face)).with(placement).with(draw).with(Tile::default()).with(TileFace { face }));
    }
    made
}

/// The `block` brush type: makes a block and its tiles when its cell is
/// painted, and again when a neighbour changes (a face covered or
/// uncovered). Reach 1.
#[derive(Ports)]
pub struct BlockBrush {
    #[input(requests = VOXEL_EVENTS)]
    pub events: In<VoxelEvents>,
    #[output]
    pub made: Out<VoxelMade>,
    assets: Arc<LevelAssets>,
}

impl BlockBrush {
    pub fn new(assets: Arc<LevelAssets>) -> Self {
        Self { events: In::default(), made: Out::default(), assets }
    }
}

impl OkamiBlock for BlockBrush {
    fn process(&mut self, io: &Io) {
        let events = io.read(self.events);
        let mut made = io.write(self.made);
        for event in events.of(BLOCK) {
            if matches!(event.change, VoxelChange::Create | VoxelChange::NeighbourChanged { .. }) {
                made.push(event.made(block(&event.voxels, event.cell, &self.assets)));
            }
        }
    }
}

/// The tiles as they are: each step, keeps every [`Tile`] drawn in its
/// paint (the scene's overrides and the player change it) and draws each
/// goal on its face, filled once met. In the scene editor too, so what
/// the overrides say shows while editing.
#[derive(Ports, Default)]
pub struct Tiles {
    #[input]
    pub tiles: In<Query<(Tile, TileFace, WorldTransform, MeshDraw)>>,
    #[output]
    pub set_draws: Out<Store<MeshDraw>>,
    #[output]
    pub draw: Out<DebugDraw>,
}

impl OkamiBlock for Tiles {
    fn in_editor(&self) -> bool {
        true
    }

    fn process(&mut self, io: &Io) {
        let tiles = io.read(self.tiles);
        let tiles = tiles.view();
        if tiles.is_empty() {
            return;
        }
        let (mut draws, mut draw) = (io.write(self.set_draws), io.write(self.draw));
        for (entity, (tile, face, world, mesh)) in tiles.iter() {
            if mesh.color != tile.paint.color() {
                draws.set(entity, MeshDraw { color: tile.paint.color(), ..mesh.clone() });
            }
            if let Some(want) = tile.goal.paint() {
                draw_goal(&mut draw, face.at(world), want, tile.paint == want);
            }
        }
    }
}

/// The level: says once when every goal is met. Only when played.
#[derive(Ports, Default)]
pub struct Level {
    #[input]
    pub tiles: In<Query<(Tile,)>>,
    /// Every goal was met (said once).
    #[state]
    complete: bool,
}

impl OkamiBlock for Level {
    fn process(&mut self, io: &Io) {
        let tiles = io.read(self.tiles);
        let tiles = tiles.view();
        if tiles.is_empty() {
            // No level (yet, or any more): the next one starts afresh.
            self.complete = false;
            return;
        }
        let goals = tiles.iter().filter_map(|(_, (tile,))| tile.goal.paint().map(|want| tile.paint == want));
        let (goals, met) = goals.fold((0, 0), |(n, met), done| (n + 1, met + done as usize));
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

    use okami_ecs::Ecs;
    use okami_sim::{SimParallel, SimSettings, voxel::VoxelTypes};
    use okami_visual::{
        glam::UVec3,
        okami_asset::{ContentPort, Registry},
    };

    fn assets() -> Arc<LevelAssets> {
        let registry = Registry::new();
        let mesh = |p| registry.load(&ContentPort::<Mesh>::made_in_code(|_| {}), p);
        let material = |p| registry.load(&ContentPort::<Material>::made_in_code(|_| {}), p);
        Arc::new(LevelAssets {
            block_mesh: mesh("gen:block.mesh"),
            block_material: material("gen:block.material"),
            tile_mesh: mesh("gen:tile.mesh"),
            tile_material: material("gen:tile.material"),
        })
    }

    fn tiles(ecs: &Ecs) -> Vec<BlockFace> {
        let world = ecs.world();
        let mut out: Vec<_> = world
            .entities()
            .filter_map(|e| Some(world.get::<TileFace>(e)?.at(world.get::<WorldTransform>(e)?)))
            .collect();
        out.sort_by_key(|f| (f.block.to_array(), f.face));
        out
    }

    /// Two blocks side by side: ten tiles (not the two between them); a
    /// third painted against one covers its face, erased uncovers it.
    #[test]
    fn a_block_has_a_tile_on_every_face_not_against_another() {
        let ecs = Ecs::new();
        let grid = {
            let mut world = ecs.world_mut();
            let grid = world.spawn();
            // Half a cell back: cell (x, y, z) is the block at (x, y, z).
            world.insert(grid, Transform::from_translation(Vec3::splat(-0.5)));
            let mut voxels = VoxelGrid::new(Vec3::ONE, UVec3::splat(8)).with_kind(1, BLOCK);
            voxels.paint(IVec3::ZERO, 1).paint(IVec3::X, 1);
            world.insert(grid, voxels);
            grid
        };
        let assets = assets();
        let mut types = VoxelTypes::default();
        types.brush(BLOCK, 1, move || BlockBrush::new(assets.clone()));
        let settings = SimSettings { deltas: 1000, fixed_dt: Some(0.1), ..SimSettings::default() };
        let mut sim = okami_sim::workstream_with_parallel(&settings, &ecs, SimParallel::default().with_voxels(types)).unwrap();
        sim.step();
        let faces = tiles(&ecs);
        assert_eq!(faces.len(), 10, "{faces:?}");
        assert!(!faces.contains(&BlockFace { block: IVec3::ZERO, face: Face::PosX }), "the face between them");
        assert!(faces.contains(&BlockFace { block: IVec3::X, face: Face::PosY }), "placed in the world: {faces:?}");

        // A block above the first: its top is covered (made again: reach 1).
        let mut voxels = ecs.world().get::<VoxelGrid>(grid).unwrap().clone();
        voxels.paint(IVec3::Y, 1);
        ecs.world_mut().insert(grid, voxels.clone());
        sim.step();
        let faces = tiles(&ecs);
        assert!(!faces.contains(&BlockFace { block: IVec3::ZERO, face: Face::PosY }));
        assert_eq!(faces.len(), 14, "ten, less one covered, plus the new block's five");
        voxels.paint(IVec3::Y, 0);
        ecs.world_mut().insert(grid, voxels);
        sim.step();
        assert_eq!(tiles(&ecs).len(), 10, "uncovered again");
    }
}
