// Liquid Glass shader for Isla
// Glass pass clears to transparent, then draws the pill shape with
// a near-black base + subtle rim light + shimmer.

struct GlassUniforms {
    island_rect:    vec4<f32>,  // offset  0 — x,y,w,h normalised [0-1]
    corner_radius:  f32,        // offset 16 — radius in island-height units (0.5 = full pill)
    blur_strength:  f32,        // offset 20
    refraction_mag: f32,        // offset 24
    _pad0:          f32,        // offset 28
    cursor_pos:     vec2<f32>,  // offset 32
    _pad1:          vec2<f32>,  // offset 40
    tint_color:     vec4<f32>,  // offset 48 — unused; kept for layout compat
    dark_mode:      f32,        // offset 64
    island_aspect:  f32,        // offset 68 — pill_w / pill_h (screen-space aspect ratio)
    time:           f32,        // offset 72
    glass_level:    u32,        // offset 76
                                // Total: 80 bytes
};

@group(0) @binding(0) var<uniform> u: GlassUniforms;
@group(0) @binding(1) var bg_tex:   texture_2d<f32>;
@group(0) @binding(2) var bg_smp:   sampler;
@group(0) @binding(3) var blur_tex: texture_2d<f32>;
@group(0) @binding(4) var blur_smp: sampler;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0)       uv:  vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var out: VertexOut;
    out.pos = vec4<f32>(pos[vi], 0.0, 1.0);
    out.uv  = uvs[vi];
    return out;
}

fn sdf_rounded_rect(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn specular(uv_island: vec2<f32>, cursor: vec2<f32>) -> f32 {
    let normal = normalize(vec3<f32>(uv_island - 0.5, 0.5));
    let light  = normalize(vec3<f32>(cursor - 0.5, 0.8));
    let view   = vec3<f32>(0.0, 0.0, 1.0);
    let half_v = normalize(light + view);
    return pow(max(dot(normal, half_v), 0.0), 64.0) * 0.25;
}

fn refract_offset(uv_island: vec2<f32>, d: f32) -> vec2<f32> {
    let edge_t = 1.0 - smoothstep(0.0, 0.08, abs(d));
    let nx = uv_island.x - 0.5;
    let ny = uv_island.y - 0.5;
    let len = max(sqrt(nx * nx + ny * ny), 0.001);
    return vec2<f32>(nx, ny) / len * edge_t * u.refraction_mag;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.uv;

    let ix = u.island_rect.x;
    let iy = u.island_rect.y;
    let iw = u.island_rect.z;
    let ih = u.island_rect.w;

    // UV within island [0,1]×[0,1]
    let uv_island = (uv - vec2<f32>(ix, iy)) / vec2<f32>(iw, ih);

    // Aspect-ratio corrected SDF so pill corners are circular, not elliptical.
    // island_aspect = pill_width / pill_height in screen-space pixels.
    let asp = max(u.island_aspect, 0.1);
    let uv_ar    = vec2<f32>(uv_island.x * asp, uv_island.y);
    let half_ar  = vec2<f32>(0.5 * asp, 0.5);
    // corner_radius is in island-height units: 0.5 = semicircle (full pill).
    let r_ar = u.corner_radius;
    let d = sdf_rounded_rect(uv_ar - half_ar, half_ar, r_ar);

    // Outside pill → transparent.
    if d > 0.004 {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let alpha_aa = 1.0 - smoothstep(-0.004, 0.0, d);

    // Refraction offset for High level.
    var bg_uv = uv;
    if u.glass_level >= 2u {
        let off = refract_offset(uv_island, d);
        bg_uv = clamp(uv + off * vec2<f32>(iw, ih), vec2<f32>(0.0), vec2<f32>(1.0));
    }

    // Background sample.
    var bg_col = vec3<f32>(0.0);
    if u.glass_level == 2u {
        bg_col = textureSample(blur_tex, blur_smp, bg_uv).rgb;
    }

    // Near-black base — the pill is predominantly black like the Dynamic Island.
    // Glass effects are layered on top at low opacity.
    let black_base = vec3<f32>(0.012, 0.012, 0.016);
    var col = mix(black_base, bg_col, 0.07 * f32(u.glass_level));

    // Specular highlight driven by cursor proximity.
    if u.glass_level >= 1u {
        col += specular(uv_island, u.cursor_pos) * 0.6;
    }

    // Rim light — 1-px inner edge glow.
    let rim = smoothstep(-0.016, -0.004, d) * (1.0 - smoothstep(-0.004, 0.0, d));
    col += rim * 0.18;

    // Shimmer — a bright highlight that sweeps left-to-right slowly.
    let shimmer_x    = fract(u.time * 0.35) * 1.2 - 0.1;
    let shimmer_dist = abs(uv_island.x - shimmer_x);
    let shimmer = exp(-shimmer_dist * shimmer_dist * 55.0)
                * smoothstep(0.0, 0.1, 0.12 - uv_island.y)
                * 0.14;
    col += shimmer;

    return vec4<f32>(col * alpha_aa, alpha_aa);
}
