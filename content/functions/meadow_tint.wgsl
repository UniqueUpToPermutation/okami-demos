// What a meadow's colour is multiplied by: darker and cooler in places,
// lighter and drier in others. The ground and the grass on it share it, so
// far off the one turns into the other (`scenes/terrain.scene.toml`).
fn meadow_tint(
    broad: f32, // noise as wide as a meadow, 0..1
) -> vec3<f32> {
    return mix(vec3<f32>(0.85, 0.9, 0.8), vec3<f32>(1.35, 1.15, 1.2), broad);
}
