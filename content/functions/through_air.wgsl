// A surface seen through the air between it and the camera: the further
// away, the more it takes the air's colour.
fn through_air(
    color: vec3<f32>,       // the surface's, lit
    air: vec3<f32>,
    thickness: f32,         // of the air, a metre
    position: vec3<f32>,    //= world_position
    camera: vec3<f32>,      //= camera_position
) -> vec3<f32> {            //= color
    let clear = exp(-thickness * distance(position, camera));
    return mix(air, color, clear);
}
