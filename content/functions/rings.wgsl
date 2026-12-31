// Rings spreading from a sprite's middle, one after another, fading towards
// its edge: how opaque it is at `at` (`platformer/rings.material.toml`).
// Lengths are in the world's units.
fn rings(
    began: f32,     // when, in the scene's time
    size: f32,      // the sprite's side
    speed: f32,     // units a second
    apart: f32,     // from one ring to the next
    width: f32,     // a ring's
    at: vec2<f32>,  //= uv
    now: f32,       //= time
) -> f32 {          //= opacity
    let from_middle = distance(at, vec2<f32>(0.5)) * size;
    // How far the first ring has got, and how far behind it this is.
    let reached = max(now - began, 0.0) * speed;
    let behind = reached - from_middle;

    // 0 on a ring, up to 0.5 midway between two.
    let phase = abs(fract(behind / apart + 0.5) - 0.5);
    let line = 1.0 - smoothstep(width * 0.4, width * 0.6, phase * apart);

    let faded = saturate(1.0 - from_middle / (size * 0.5));
    // Nothing before they begin, nor yet beyond the first ring.
    let started = step(began, now) * step(width * -0.5, behind);
    return line * faded * started;
}
