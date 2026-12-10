struct Globals {
    view_proj: mat4x4<f32>,
    camera: vec4<f32>,
    sun: vec4<f32>,
    sky: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct TerrainIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) layer: u32,
};

struct TerrainOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) normal: vec3<f32>,
    @location(3) world_pos: vec3<f32>,
};

@vertex
fn vs_terrain(input: TerrainIn) -> TerrainOut {
    var result: TerrainOut;
    result.clip_position = globals.view_proj * vec4<f32>(input.position, 1.0);
    result.uv = input.uv;
    result.layer = input.layer;
    result.normal = input.normal;
    result.world_pos = input.position;
    return result;
}

@fragment
fn fs_terrain(input: TerrainOut) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas, atlas_sampler, input.uv, i32(input.layer));
    if texel.a < 0.02 {
        discard;
    }

    let n = normalize(input.normal);
    let shade = 0.72 + 0.28 * n.y;
    let sun_dir = normalize(globals.sun.xyz);
    let sun_intensity = globals.sun.w;
    let direct = max(dot(n, sun_dir), 0.0) * sun_intensity * 0.5;
    let ambient = 0.18 + 0.82 * sun_intensity;
    var color = texel.rgb * (shade * ambient + direct);

    let dist = length(input.world_pos - globals.camera.xyz);
    let fog = smoothstep(globals.params.y, globals.params.z, dist);
    color = mix(color, globals.sky.rgb, fog);
    return vec4<f32>(color, texel.a);
}

struct UiIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) layer: u32,
    @location(3) color: vec4<f32>,
};

struct UiOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_ui(input: UiIn) -> UiOut {
    var result: UiOut;
    result.clip_position = vec4<f32>(input.position, 0.0, 1.0);
    result.uv = input.uv;
    result.layer = input.layer;
    result.color = input.color;
    return result;
}

@fragment
fn fs_ui(input: UiOut) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas, atlas_sampler, input.uv, i32(input.layer));
    return texel * input.color;
}

struct LineIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(input: LineIn) -> LineOut {
    var result: LineOut;
    result.clip_position = globals.view_proj * vec4<f32>(input.position, 1.0);
    result.color = input.color;
    return result;
}

@fragment
fn fs_line(input: LineOut) -> @location(0) vec4<f32> {
    return input.color;
}
