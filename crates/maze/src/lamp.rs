//! The `lamp` face brush (okami's CSG objects, docs/design/csg.md): a face
//! drawn glowing, with a point light just in front of it. A CSG face whose
//! brush is `{ type = "lamp", color = [1, 0.6, 0.3], intensity = 3 }`.

use okami_sim::{Face, FaceMade, MaterialBrush, voxel::MadeEntity};
use okami_visual::{
    Light, Transform,
    glam::Vec3,
    okami_asset::{Material, Resource},
};

/// A lamp's properties.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lamp {
    /// The light's colour (linear RGB).
    pub color: [f32; 3],
    pub intensity: f32,
    /// How far it reaches.
    pub range: f32,
}

impl Default for Lamp {
    fn default() -> Self {
        Self { color: [1.0, 0.75, 0.45], intensity: 3.0, range: 6.0 }
    }
}

/// What a lamp face is: drawn in `glow`, its light a little in front of
/// its middle.
pub fn make(lamp: &Lamp, face: &Face<'_>, glow: &Resource<Material>) -> FaceMade {
    let light = Light::point(Vec3::from(lamp.color), lamp.intensity, lamp.range);
    let at = face.centre + face.normal * 0.3;
    FaceMade::drawn(MaterialBrush::new(glow.clone()))
        .with(MadeEntity::new("light").with(light).with(Transform::from_translation(at)))
}
