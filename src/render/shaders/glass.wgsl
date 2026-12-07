// Liquid Glass shader for Isla
// Three-pass approach:
//   Pass 0 (compute): gaussian blur on background texture  -> blur_tex
//   Pass 1 (fragment): refraction + specular + tint blend  -> final

// ─── Uniforms ───────────────────────────────────────────────────────────────
struct GlassUniforms {
    // Island shape (normalised 0-1 in the render target)
    island_rect: vec4<f32>,  // x, y, w, h
    // Pill corner radius (normalised to island width)
    corner_radius: f32,
    // Blur/refraction strength
    blur_strength: f32,
    // Refraction edge distortion magnitude
    refraction_mag: f32,
    // Specular highlight position (cursor x/y, 0-1 in island space)
    cursor_pos: vec2<f32>,
    // Tint colour (premult RGBA)
    tint_color: vec4<f32>,
    // 1.0 = dark mode, 0.0 = light mode
    dark_mode: f32,
    // Animation progress: 0 = compact, 1 = expanded
    expand_t: f32,
    // Current time (seconds), for shimmer animation
    time: f32,
    // 0 = performance, 1 = basic, 2 = high
    glass_level: u32,
};

@group(0) @binding(0) var<uniform> u: GlassUniforms;
// Background texture (captured or DWM acrylic target)
@group(0) @binding(1) var bg_tex: texture_2d<f32>;
@group(0) @binding(2) var bg_smp: sampler;
// Pre-blurred version (computed or DWM acrylic)
@group(0) @binding(3) var blur_tex: texture_2d<f32>;
@group(0) @binding(4) var blur_smp: sampler;

// ─── Vertex shader ──────────────────────────────────────────────────────────
struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOut {
    // Full-screen triangle
    var positions = array<vec2<f32>, 3>(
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
    out.pos = vec4<f32>(positions[vi], 0.0, 1.0);
    out.uv  = uvs[vi];
    return out;
}

// ─── SDF helpers ────────────────────────────────────────────────────────────

fn sdf_rounded_rect(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Smooth concentric corner radius for child widgets
fn child_radius(parent_r: f32, margin: f32) -> f32 {
    return max(0.0, parent_r - margin);
}

// ─── Specular reflection ─────────────────────────────────────────────────────

fn specular(uv_island: vec2<f32>, cursor: vec2<f32>) -> f32 {
    // Treat the island surface as a curved mirror; cursor drives the
    // highlight angle.  Simple Phong-style blinn-phong.
    let normal = normalize(vec3<f32>(uv_island - 0.5, 0.5));
    let light = normalize(vec3<f32>(cursor - 0.5, 0.8));
    let view  = vec3<f32>(0.0, 0.0, 1.0);
    let half_v = normalize(light + view);
    let spec = pow(max(dot(normal, half_v), 0.0), 64.0);
    return spec * 0.35;
}

// ─── Refraction distortion ────────────────────────────────────────────────────

fn refract_offset(uv_island: vec2<f32>, d: f32) -> vec2<f32> {
    // Gradient of the SDF approximated as normal pointing outward from edge.
    // Near the edge (|d| < 0.08) apply a lens-like displacement.
    let edge_t = 1.0 - smoothstep(0.0, 0.08, abs(d));
    let nx = uv_island.x - 0.5;
    let ny = uv_island.y - 0.5;
    let len = max(sqrt(nx * nx + ny * ny), 0.001);
    return vec2<f32>(nx, ny) / len * edge_t * u.refraction_mag;
}

// ─── Fragment shader ─────────────────────────────────────────────────────────

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.uv;

    // --- Island rect in UV space ---
    let ix = u.island_rect.x;
    let iy = u.island_rect.y;
    let iw = u.island_rect.z;
    let ih = u.island_rect.w;

    // UV within island [0,1]
    let uv_island = (uv - vec2<f32>(ix, iy)) / vec2<f32>(iw, ih);

    // SDF of the pill shape in island UV space
    let half = vec2<f32>(0.5, 0.5);
    let r_norm = u.corner_radius;         // 0.5 = full pill
    let r_px   = r_norm * min(iw, ih);     // radius in UV units of render target
    let d = sdf_rounded_rect(uv_island - half, half, r_norm);

    // Outside the island → fully transparent
    if d > 0.004 {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let alpha_aa = 1.0 - smoothstep(-0.004, 0.0, d);

    // --- Refraction offset ---
    var bg_uv = uv;
    if u.glass_level >= 2u {
        let off = refract_offset(uv_island, d);
        bg_uv = uv + off * vec2<f32>(iw, ih);
        bg_uv = clamp(bg_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    }

    // --- Background sample ---
    var bg: vec4<f32>;
    if u.glass_level == 0u {
        // Performance: solid tint only
        bg = u.tint_color;
    } else if u.glass_level == 1u {
        // Basic: blurred background (DWM acrylic result in blur_tex)
        bg = textureSample(blur_tex, blur_smp, bg_uv);
    } else {
        // High: captured + blurred background with refraction
        bg = textureSample(blur_tex, blur_smp, bg_uv);
    }

    // --- Tint blend ---
    let tint_alpha = 0.25 + 0.15 * u.dark_mode;
    bg = mix(bg, u.tint_color, tint_alpha);

    // --- Specular highlight ---
    var spec_val = 0.0f;
    if u.glass_level >= 1u {
        spec_val = specular(uv_island, u.cursor_pos);
    }

    // Edge glow (rim light)
    let rim = smoothstep(-0.012, -0.002, d) * (1.0 - smoothstep(-0.002, 0.0, d));
    let rim_color = vec3<f32>(1.0, 1.0, 1.0) * (0.5 + 0.3 * u.dark_mode);

    // Shimmer animation along the top edge
    let shimmer_x = fract(u.time * 0.4) * 1.2 - 0.1;
    let shimmer_dist = abs(uv_island.x - shimmer_x);
    let shimmer = exp(-shimmer_dist * shimmer_dist * 60.0)
                * smoothstep(0.0, 0.08, 0.1 - uv_island.y)
                * 0.18;

    var col = bg.rgb + spec_val + rim * rim_color + shimmer;

    return vec4<f32>(col * alpha_aa, alpha_aa);
}
