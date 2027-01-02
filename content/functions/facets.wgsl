// A surface's normal as if each of its triangles were flat, however its
// mesh's own normals go: from how its place changes from pixel to pixel.
fn facets(
    position: vec3<f32>,    //= world_position
    view: vec3<f32>,        //= view_dir
) -> vec3<f32> {            //= normal
    let flat_normal = normalize(cross(dpdx(position), dpdy(position)));
    // Towards the eye: which way round the screen goes doesn't matter then.
    return select(-flat_normal, flat_normal, dot(flat_normal, view) > 0.0);
}
