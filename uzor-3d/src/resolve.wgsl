// URX composite_aces emits gamma 2.2 on an unorm target. Undo that
// encoding before mixing coverage. Non-negative weights avoid ringing
// at narrow silhouettes. The support includes one neighbouring sample.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var result: texture_storage_2d<rgba8unorm,write>;

fn weight(i: i32, scale: i32) -> f32 {
    let d = (f32(i) + 0.5) / f32(scale) - 0.5;
    let a = max(0.0, 1.0 - 1.35*d*d);
    return a*a;
}

@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dst = textureDimensions(result);
    if (any(id.xy >= dst)) { return; }
    let src = textureDimensions(source);
    let scale = i32(src.x / dst.x);
    let origin = vec2<i32>(id.xy)*scale;
    if (scale == 1) {
        textureStore(result, id.xy, textureLoad(source,origin,0));
        return;
    }
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var y = -1; y <= scale; y++) {
        for (var x = -1; x <= scale; x++) {
            let at = clamp(origin + vec2<i32>(x,y),vec2<i32>(0),vec2<i32>(src)-1);
            let w = weight(x,scale)*weight(y,scale);
            sum += w * pow(textureLoad(source,at,0).rgb,vec3<f32>(2.2));
            total += w;
        }
    }
    textureStore(result,id.xy,vec4<f32>(pow(sum/total,vec3<f32>(1.0/2.2)),1.0));
}
