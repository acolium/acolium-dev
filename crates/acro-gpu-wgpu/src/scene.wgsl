struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) texture_kind: f32,
    @location(4) scroll_port_index: u32,
    @builtin(instance_index) clip_instance: u32,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) texture_kind: f32,
    @location(3) base_position: vec2<f32>,
    @location(4) @interpolate(flat) clip_instance: u32,
};

@group(0) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(0) @binding(1) var glyph_sampler: sampler;

struct SceneTransform {
    offset: vec2<f32>,
    scale: vec2<f32>,
};

@group(1) @binding(0) var<uniform> scene_transform: SceneTransform;

struct BlockScrollOffset {
    values: vec4<f32>,
};

@group(3) @binding(0) var<storage, read> block_scroll_offsets: array<BlockScrollOffset>;

struct RoundedClipContext {
    bounds: vec4<f32>,
    radius_x: vec4<f32>,
    radius_y: vec4<f32>,
    parent_instance: u32,
    depth: u32,
    padding: vec2<u32>,
};

@group(2) @binding(0) var<storage, read> clip_contexts: array<RoundedClipContext>;

fn inside_rounded_clip(clip: RoundedClipContext, point: vec2<f32>) -> bool {
    let left = clip.bounds.x;
    let right = clip.bounds.y;
    let bottom = clip.bounds.z;
    let top = clip.bounds.w;
    let clips_x = (clip.padding.x & 1u) != 0u;
    let clips_y = (clip.padding.x & 2u) != 0u;
    if (clips_x && (point.x < left || point.x > right))
        || (clips_y && (point.y < bottom || point.y > top))
    {
        return false;
    }
    if clip.padding.y == 0u {
        return true;
    }

    var corner = 4u;
    var center = vec2<f32>(0.0, 0.0);
    if point.x < left + clip.radius_x.x && point.y > top - clip.radius_y.x {
        corner = 0u;
        center = vec2<f32>(left + clip.radius_x.x, top - clip.radius_y.x);
    } else if point.x > right - clip.radius_x.y && point.y > top - clip.radius_y.y {
        corner = 1u;
        center = vec2<f32>(right - clip.radius_x.y, top - clip.radius_y.y);
    } else if point.x > right - clip.radius_x.z && point.y < bottom + clip.radius_y.z {
        corner = 2u;
        center = vec2<f32>(right - clip.radius_x.z, bottom + clip.radius_y.z);
    } else if point.x < left + clip.radius_x.w && point.y < bottom + clip.radius_y.w {
        corner = 3u;
        center = vec2<f32>(left + clip.radius_x.w, bottom + clip.radius_y.w);
    }
    if corner == 4u {
        return true;
    }
    let radius = vec2<f32>(clip.radius_x[corner], clip.radius_y[corner]);
    if radius.x <= 0.0 || radius.y <= 0.0 {
        return true;
    }
    let normalized = (point - center) / radius;
    return dot(normalized, normalized) <= 1.0;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    var position = input.position;
    if input.scroll_port_index < arrayLength(&block_scroll_offsets) {
        position.x -= block_scroll_offsets[input.scroll_port_index].values.x;
        position.y += block_scroll_offsets[input.scroll_port_index].values.y;
    }
    output.position = vec4<f32>(position * scene_transform.scale + scene_transform.offset, 0.0, 1.0);
    output.base_position = position;
    output.uv = input.uv;
    output.color = input.color;
    output.texture_kind = input.texture_kind;
    output.clip_instance = input.clip_instance;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var clip_instance = input.clip_instance;
    var nesting = 0u;
    loop {
        if clip_instance == 0u {
            break;
        }
        if nesting >= 64u || clip_instance >= arrayLength(&clip_contexts) {
            discard;
        }
        let clip = clip_contexts[clip_instance];
        if !inside_rounded_clip(clip, input.base_position) {
            discard;
        }
        clip_instance = clip.parent_instance;
        nesting += 1u;
    }
    var coverage = 1.0;
    var color = input.color;
    if input.texture_kind > 0.5 && input.texture_kind < 1.5 {
        coverage = textureSample(glyph_atlas, glyph_sampler, input.uv).r;
    } else if input.texture_kind >= 1.5 {
        color = textureSample(glyph_atlas, glyph_sampler, input.uv) * input.color;
    }
    return vec4<f32>(color.rgb, color.a * coverage);
}
