struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) texture_kind: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) texture_kind: f32,
};

@group(0) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(0) @binding(1) var glyph_sampler: sampler;

struct SceneTransform {
    offset: vec2<f32>,
    padding: vec2<f32>,
};

@group(1) @binding(0) var<uniform> scene_transform: SceneTransform;

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position + scene_transform.offset, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    output.texture_kind = input.texture_kind;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var coverage = 1.0;
    var color = input.color;
    if input.texture_kind > 0.5 && input.texture_kind < 1.5 {
        coverage = textureSample(glyph_atlas, glyph_sampler, input.uv).r;
    } else if input.texture_kind >= 1.5 {
        color = textureSample(glyph_atlas, glyph_sampler, input.uv) * input.color;
    }
    return vec4<f32>(color.rgb, color.a * coverage);
}
