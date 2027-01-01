//! What a brush made, edited in the scene editor's helper: the maze's
//! crates, moved by the gizmo, undone and done again.

use std::path::PathBuf;

use okami_ecs::Entity;
use okami_editor::{Session, scene::SceneId};
use okami_protocol::scene::{ComponentText, EditChange, MadeRef, Pointer, PointerButton, PointerKind, SceneCommand, Snap};
use okami_sim::brush::{BrushMade, BrushOverride};
use okami_visual::{Transform, glam::{IVec3, Vec3}, static_mesh::MeshDraw};

struct Maze {
    session: Session,
    grid: usize,
}

impl Maze {
    fn frames(&mut self) {
        (0..4).for_each(|_| drop(self.session.render().unwrap()));
    }

    /// What the world has of `cell`'s brush: each entity's place (a file rounds it), whether it's drawn, and is an override.
    fn made(&self, of: &str) -> Vec<(Vec3, bool, bool)> {
        let world = self.session.world();
        let is = |e: &Entity| {
            let mark = world.get::<BrushMade>(*e).map(|m| (&m.key, &m.name)).or_else(|| world.get::<BrushOverride>(*e).map(|o| (&o.key, &o.name)));
            mark.is_some_and(|(key, name)| format!("{key:?} {name}") == of)
        };
        let one = |e: Entity| (world.get::<Transform>(e).map_or(Vec3::NAN, |t| (t.translation * 1e3).round() / 1e3), world.get::<MeshDraw>(e).is_some(), world.get::<BrushOverride>(e).is_some());
        world.entities().filter(is).map(one).collect()
    }

    /// Drag the gizmo's X arrow of what's selected.
    fn drag(&mut self) {
        self.session.render().unwrap();
        let (from, tip) = self.session.gizmo().expect("a gizmo").line(0).expect("the X arrow is seen");
        let to = tip + (tip - from).normalize() * 30.0;
        for (kind, at) in [(PointerKind::Down, tip), (PointerKind::Move, to), (PointerKind::Up, to)] {
            let button = PointerButton::Left;
            self.session.pointer(Pointer { kind, x: at.x, y: at.y, button, shift: false, ctrl: false, space: false, alt: false, delta: 0.0 });
        }
        self.frames();
    }

    fn command(&mut self, command: SceneCommand) {
        self.session.command(command);
        self.frames();
    }

    /// `made` moved, moved again, and all of it undone and redone.
    fn moved_and_undone(&mut self, of: &str, made: MadeRef) {
        let start = self.made(of);
        let [(at, true, false)] = start[..] else { panic!("{of}: {start:?}") };
        self.session.command(SceneCommand::Select { entity: None, entities: vec![], made: Some(made), face: None, elements: vec![] });
        self.drag();
        let once = self.made(of);
        let [(first, true, true)] = once[..] else { panic!("one, the override, drawn: {once:?}") };
        assert!(first.distance(at) > 0.05, "{first} from {at}");

        let id = *self.session.edited_scene().order.last().unwrap();
        self.session.select(Some(id.0 as usize));
        self.drag();
        let twice = self.made(of);
        let [(second, true, true)] = twice[..] else { panic!("{twice:?}") };
        assert!(second.distance(first) > 0.05);

        // A component of the brush's given a value of its own, and let go of.
        let color = |m: &Self| {
            let world = m.session.world();
            world.get::<MeshDraw>(m.session.entity(id.0 as usize).unwrap()).map(|d| d.color.to_array())
        };
        let (brushs, step) = (color(self), 1);
        let draw = "mesh = \"maze.mesh.toml\"\ncolor = [0, 1, 0, 1]";
        self.command(SceneCommand::Edit { step, changes: vec![EditChange::Set { entity: id.0, component: "MeshDraw".into(), value: draw.into() }] });
        assert_eq!((color(self), self.made(of)), (Some([0.0, 1.0, 0.0, 1.0]), twice.clone()));
        self.command(SceneCommand::Undo);
        assert_eq!((color(self), self.made(of)), (brushs, twice.clone()), "the brush's again");

        self.command(SceneCommand::Undo);
        assert_eq!(self.made(of), once, "the second drag undone");
        self.command(SceneCommand::Undo);
        assert_eq!(self.made(of), start, "the first: the brush's, where it makes it");
        self.command(SceneCommand::Redo);
        assert_eq!(self.made(of), once);
        self.command(SceneCommand::Redo);
        assert_eq!(self.made(of), twice);
        self.command(SceneCommand::Undo);
        self.command(SceneCommand::Undo);
        assert_eq!(self.made(of), start);
    }

    /// An override made in Properties, of another component, then moved: the
    /// brush's `Transform` is its own, all of it.
    fn overridden_then_moved(&mut self, cell: IVec3) {
        let of = format!("Cell({cell:?}) crate");
        let start = self.made(&of);
        let id = self.session.edited_scene().next;
        let component = |name: &str, text: &str| ComponentText { name: name.into(), text: text.into() };
        let cell = cell.to_array();
        let which = component("BrushOverride", &format!("cell = {cell:?}\nname = \"crate\""));
        let falls = component("Collider", "shape = { box = { size = [1, 1, 1] } }");
        let spawn = EditChange::Spawn { id: Some(id), name: Some("mine".into()), parent: Some(self.grid as u32), components: vec![which, falls], before: None };
        self.command(SceneCommand::Edit { step: 7, changes: vec![spawn] });
        let own = self.made(&of);
        assert_eq!(own, [(start[0].0, true, true)], "where the brush puts it");
        self.session.select(Some(id as usize));
        self.drag();
        let moved = self.made(&of);
        assert!(moved.len() == 1 && moved[0].0.distance(own[0].0) > 0.05, "{moved:?}");
        let scene = self.session.edited_scene();
        let transform = scene.get(SceneId(id)).unwrap().component("Transform").expect("its own now").clone();
        assert!(transform.contains_key("scale"), "the brush's scale kept: {transform}");
        self.command(SceneCommand::Undo);
        assert_eq!(self.made(&of), own, "the brush's place again");
        self.command(SceneCommand::Undo);
        assert_eq!(self.made(&of), start);
    }
}

#[test]
fn what_a_brush_made_is_moved_and_undone() {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overrides-content");
    let mut registry = okami_engine::Registry::new();
    okami_content::register(&mut registry);
    okami_visual::register(&mut registry);
    okami_sim::register_with_game(&mut registry, app::game);
    let mut session = Session::start(&project, &registry, Some(&out), Some("scenes/maze.scene.toml")).expect("the helper starts");
    session.resize(640, 480);
    session.set_snap(Snap { on: false, ..Snap::default() });
    session.load_file(&project.join("content/scenes/maze.scene.toml"), Some("scenes/maze.scene.toml"));
    let mut maze = Maze { session, grid: 0 };
    maze.frames();
    let scene = maze.session.edited_scene();
    maze.grid = scene.order.iter().position(|id| scene.get(*id).unwrap().component("VoxelGrid").is_some()).expect("the maze");
    let count = |m: &Maze| m.session.all::<BrushMade>().len();
    let all = count(&maze);

    let named = |name: &str| -> IVec3 {
        let world = maze.session.world();
        world.entities().filter_map(|e| world.get::<BrushMade>(e)).find(|m| m.name == name).and_then(|m| m.key.cell()).unwrap_or_else(|| panic!("no {name}"))
    };
    let things = [("crate", named("crate")), ("platform", named("platform"))];
    for (name, cell) in things {
        let made = MadeRef { grid: maze.grid, cell: Some(cell.to_array().to_vec()), chunk: None, point: None, generator: None, name: name.into() };
        maze.moved_and_undone(&format!("Cell({cell:?}) {name}"), made);
    }
    maze.overridden_then_moved(things[0].1);
    // And of its chunk generator's: made again at once, not after the maze's `rebuild_after`.
    let made = MadeRef { grid: maze.grid, cell: None, chunk: Some(vec![0, 0, 0]), point: None, generator: Some("Maze".into()), name: "floor 0".into() };
    let of = { let world = maze.session.world(); world.entities().filter_map(|e| world.get::<BrushMade>(e)).find(|m| m.name == "floor 0").map(|m| format!("{:?} {}", m.key, m.name)).unwrap() };
    maze.moved_and_undone(&of, made);
    assert_eq!(count(&maze), all, "nothing made twice, nothing lost");
}
