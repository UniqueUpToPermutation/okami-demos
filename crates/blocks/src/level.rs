//! The level: its blocks are a voxel grid's cells (okami's voxel brushes),
//! each made by the `block` brush ([`BlockBrush`]) with a [`Tile`] entity
//! on every face a player could reach; [`Level`] keeps each tile drawn in
//! its paint and watches the goals.

use std::{collections::HashMap, sync::Arc};

use okami_block::{Block as OkamiBlock, In, Io, Out, Ports};
use okami_ecs::{Despawn, Entity, Parent, Query, Spawn, Store, WorldTransform};
use okami_sim::{
    Collider,
    brush::{MadeEntity, PaintedVoxels, VOXEL_EVENTS, VoxelChange, VoxelEvents, BrushOutputs},
};
use okami_visual::{
    Transform,
    glam::{IVec3, Quat, Vec3, Vec4},
    okami_asset::{Material, Mesh, Resource},
    static_mesh::MeshDraw,
};

use crate::{
    level_layer,
    components::{Block, GoalPulse, LevelProgress, Paint, Tile, TileFace},
    grid::Face,
};

/// How far a tile stands off its face (half its thickness).
pub const TILE_HEIGHT: f32 = 0.03;
/// How far a goal's rings lie over their tile's outer side.
const GOAL_LIFT: f32 = 0.004;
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
    /// A goal's square and its rings (`blocks/goal.material.toml`).
    pub goal_mesh: Resource<Mesh>,
    pub goal_material: Resource<Material>,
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
/// its cell, drawn, solid on [`level_layer`]) and a white [`Tile`] with no
/// goal on each face with no block against it (named by [`face_name`]:
/// the scene's overrides give them paint and goals).
pub fn block(voxels: &PaintedVoxels, cell: IVec3, assets: &LevelAssets) -> Vec<MadeEntity> {
    let centre = voxels.centre(cell);
    let mut draw = MeshDraw::new(assets.block_mesh.clone(), assets.block_material.clone());
    draw.color = BLOCK_COLOR;
    let collider = Collider::cuboid(Vec3::ONE).with_layers(level_layer());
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
    pub made: Out<BrushOutputs>,
    assets: Arc<LevelAssets>,
}

impl BlockBrush {
    pub fn new(assets: Arc<LevelAssets>) -> Self {
        Self { events: In::default(), made: Out::default(), assets }
    }
}

#[okami_block::block]
impl OkamiBlock for BlockBrush {
    fn process(&mut self, io: &Io) {
        let events = io.read(self.events);
        let mut made = io.write(self.made);
        for event in events.of(BLOCK) {
            if matches!(event.change, VoxelChange::Create | VoxelChange::NeighbourChanged { .. }) {
                made.push(event.made(block(&event.now, event.cell, &self.assets)));
            }
        }
    }
}

/// The tiles as they are: each step, keeps every [`Tile`] drawn in its
/// paint (the scene's overrides and the player change it), and under each
/// tile with a goal an entity drawing it ([`GoalPulse`]: the `goal`
/// material's rings, laid just over the tile, in the goal's colour, white
/// once it's met), gone when the goal is. In the scene editor too, so what
/// the overrides say shows while editing.
#[derive(Ports)]
pub struct Tiles {
    #[input]
    pub tiles: In<Query<(Tile, TileFace, WorldTransform, MeshDraw)>>,
    #[input]
    pub pulses: In<Query<(GoalPulse, Parent, Option<MeshDraw>)>>,
    #[output]
    pub set_draws: Out<Store<MeshDraw>>,
    #[output]
    pub spawn: Out<Spawn>,
    #[output]
    pub despawn: Out<Despawn>,
    #[output]
    pub parents: Out<Store<Parent>>,
    #[output]
    pub transforms: Out<Store<Transform>>,
    #[output]
    pub marks: Out<Store<GoalPulse>>,
    assets: Arc<LevelAssets>,
}

impl Tiles {
    pub fn new(assets: Arc<LevelAssets>) -> Self {
        Self {
            tiles: In::default(),
            pulses: In::default(),
            set_draws: Out::default(),
            spawn: Out::default(),
            despawn: Out::default(),
            parents: Out::default(),
            transforms: Out::default(),
            marks: Out::default(),
            assets,
        }
    }

    /// A goal's draw: the `goal` material in `color`.
    fn pulse_draw(&self, color: Vec4) -> MeshDraw {
        MeshDraw { color, ..MeshDraw::new(self.assets.goal_mesh.clone(), self.assets.goal_material.clone()) }
    }
}

/// Where a goal's square lies under its tile, in the tile's space (a unit
/// cube flattened onto the face): just over its outer side.
fn pulse_place() -> Transform {
    Transform::from_translation(Vec3::new(0.0, 0.0, 0.5 + GOAL_LIFT / (TILE_HEIGHT * 2.0)))
}

#[okami_block::block]
impl OkamiBlock for Tiles {
    fn in_editor(&self) -> bool {
        true
    }

    fn process(&mut self, io: &Io) {
        let (tiles, pulses) = (io.read(self.tiles), io.read(self.pulses));
        let (tiles, pulses) = (tiles.view(), pulses.view());
        let mut draws = io.write(self.set_draws);
        // Each tile's pulse (the first; any more are spares), and pulses whose tile has no goal now.
        let mut pulse_of: HashMap<Entity, (Entity, Option<&MeshDraw>)> = HashMap::new();
        let mut gone = Vec::new();
        for (pulse, (_, parent, draw)) in pulses.iter() {
            let tile = parent.get();
            let wanted = tiles.get(tile).is_some_and(|(t, ..)| t.goal.paint().is_some());
            if !wanted || pulse_of.contains_key(&tile) {
                gone.push(pulse);
            } else {
                pulse_of.insert(tile, (pulse, draw));
            }
        }
        if !gone.is_empty() {
            let mut despawn = io.write(self.despawn);
            for pulse in gone {
                despawn.despawn(pulse);
            }
        }
        for (tile, (paint, _, _, mesh)) in tiles.iter() {
            if mesh.color != paint.paint.color() {
                draws.set(tile, MeshDraw { color: paint.paint.color(), ..mesh.clone() });
            }
            let Some(want) = paint.goal.paint() else { continue };
            // Met: white rings over the goal's colour.
            let color = if paint.paint == want { Vec4::ONE } else { want.color() };
            match pulse_of.get(&tile) {
                Some(&(_, Some(draw))) if draw.color == color => {}
                Some(&(pulse, _)) => draws.set(pulse, self.pulse_draw(color)),
                None => {
                    let pulse = io.write(self.spawn).spawn();
                    io.write(self.parents).set(pulse, Parent::new(tile));
                    io.write(self.transforms).set(pulse, pulse_place());
                    io.write(self.marks).set(pulse, GoalPulse {});
                    draws.set(pulse, self.pulse_draw(color));
                }
            }
        }
    }
}

/// Each scene's level: says once when every goal is met (a
/// [`LevelProgress`] on the scene's root). Only when played.
#[derive(Ports, Default)]
pub struct Level {
    #[input]
    pub tiles: In<Query<(Tile,)>>,
    #[input]
    pub progress: In<Query<(LevelProgress,)>>,
    #[output]
    pub set_progress: Out<Store<LevelProgress>>,
}

#[okami_block::block]
impl OkamiBlock for Level {
    fn process(&mut self, io: &Io) {
        let (tiles, progress) = (io.read(self.tiles), io.read(self.progress));
        let progress = progress.view();
        for (scene, tiles) in tiles.view().by_scene() {
            let goals = tiles.iter().filter_map(|(_, (tile,))| tile.goal.paint().map(|want| tile.paint == want));
            let (goals, met) = goals.fold((0, 0), |(n, met), done| (n + 1, met + done as usize));
            let complete = progress.get(scene).is_some_and(|(p,)| p.complete);
            if goals > 0 && met == goals && !complete {
                io.write(self.set_progress).set(scene, LevelProgress { complete: true });
                log::info!("level complete: all {goals} goals painted");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use okami_sim::brush::VoxelGrid;
    use crate::grid::BlockFace;

    use okami_ecs::Ecs;
    use okami_sim::{SimParallel, SimSettings, brush::BrushTypes};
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
            goal_mesh: mesh("gen:goal.mesh"),
            goal_material: material("gen:goal.material"),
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
            voxels.insert(&mut world, grid);
            grid
        };
        let assets = assets();
        let mut types = BrushTypes::default();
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
