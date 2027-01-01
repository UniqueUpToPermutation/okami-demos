// The colour of the land at a point, before it's lit: grass where it's flat,
// rock where it's steep, snow on the mountains
// (`scenes/terrain.scene.toml`'s `ground`). Noise moves the lines between
// them, so none follows the slope or the height exactly.
// Lengths are in metres. A noise's `value` is 0..1, its `gradient` about -1..1.

// 0 on flat ground, 1 where it's bare rock.
fn steepness(normal: vec3<f32>, noise: f32) -> f32 {
    let slope = 1.0 - normal.y; // 0: flat, 1: a cliff
    return smoothstep(0.16, 0.32, slope + noise * 0.08);
}

// 0 below the snow line, 1 from 12 m over it; noise moves the line by up to 20 m.
fn snowiness(height: f32, snow_line: f32, noise: f32) -> f32 {
    return smoothstep(0.0, 12.0, height - snow_line + noise * 20.0);
}

// How light blades of grass make it: only near by, as far off they'd flicker.
fn blades_light(blades: f32, away: f32) -> f32 {
    let near = 1.0 - smoothstep(5.0, 45.0, away);
    return mix(1.0, 0.55 + blades * 0.9, near);
}

fn ground_cover(
    grass: vec3<f32>,
    dry: vec3<f32>,         // grass too, here and there
    rock: vec3<f32>,
    snow: vec3<f32>,
    snow_line: f32,         // how high the snow begins
    broad: f32,             // noise as wide as a meadow: its value
    broad_gradient: f32,
    fine: f32,              // as wide as a boulder
    fine_gradient: f32,
    blades: f32,            // as wide as a tuft
    position: vec3<f32>,    //= world_position
    normal: vec3<f32>,      //= world_normal
    camera: vec3<f32>,      //= camera_position
) -> vec3<f32> {            //= color
    let steep = steepness(normal, fine_gradient);
    let high = snowiness(position.y, snow_line, broad_gradient);

    let meadow = mix(grass, dry, broad);
    let bare = mix(meadow, rock, steep);
    // Snow slides off what's steep.
    let covered = mix(bare, snow, high * (1.0 - steep * 0.7));

    let patches = 0.75 + fine * 0.5;
    return covered * patches * blades_light(blades, distance(position, camera));
}
