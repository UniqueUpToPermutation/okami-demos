// Embers rising in swirling air, flickering as they burn out
// (embers.particles.toml).
fn embers_update(
    p: Particle,
    dt: f32,
    time: f32,
    heat: f32,
    swirls: f32,
    size: TrackF32,
    color: TrackVec4,
) -> Particle {
    var q = p;
    let push = vec3<f32>(0.0, 0.8 * heat, 0.0) + swirls * okami_swirl(q.position * 4.0, time);
    q.velocity = (q.velocity + push * dt) * exp(-0.8 * dt);
    q.position += q.velocity * dt;

    // Both keyed over its life in the effect's timeline.
    let burnt = okami_life(q);
    q.size = okami_track_f32(size, burnt);
    // Each at a pace of its own (0 to 7 are what the engine's `start` used).
    let flicker = 0.7 + 0.3 * sin(q.age * mix(10.0, 25.0, okami_random(q.seed, 8u)));
    q.color = okami_track_vec4(color, burnt);
    q.color.a *= flicker;
    return q;
}
