// Zoomer GPU shader — handles all zoom modes via a `mode` uniform.
// Mode 0: Screen (full-screen zoom centered on mouse)
// Mode 1: Lens (1:1 background + zoomed circle)
// Mode 2: Focus (full-screen zoom + spotlight dimming)

struct Params {
    screen_size: vec2<f32>,      // screen dimensions in pixels
    mouse: vec2<f32>,            // current mouse position in pixels
    zoom: f32,
    mode: u32,                   // 0=screen, 1=lens, 2=focus
    radius: f32,                 // circle radius in pixels
    feather: f32,                // feather width for focus mode
    circle_center: vec2<f32>,    // center of circle in pixels
    zoom_center: vec2<f32>,      // center of zoom source in pixels
    border_color: vec4<f32>,     // border RGBA
    has_border: u32,
    has_overlay: u32,            // darken outside circle for lens mode
    dim_factor: f32,             // focus mode dimming (0-1)
    _pad: f32,
    tex_size: vec2<f32>,         // resolution of the screenshot texture
    _pad2: vec2<f32>,
};

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;
@group(0) @binding(2) var<uniform> params: Params;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// Fullscreen triangle — no vertex buffer needed.
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VertexOutput {
    var out: VertexOutput;
    let u = f32((vi << 1u) & 2u);
    let v = f32(vi & 2u);
    out.position = vec4<f32>(u * 2.0 - 1.0, -(v * 2.0 - 1.0), 0.0, 1.0);
    out.uv = vec2<f32>(u, v);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let pixel = uv * params.screen_size;

    if (params.mode == 0u) {
        return screen_mode(uv);
    } else if (params.mode == 1u) {
        return lens_mode(uv, pixel);
    } else {
        return focus_mode(uv, pixel);
    }
}

fn sample_clamped(uv: vec2<f32>) -> vec4<f32> {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    
    // Fallback to bilinear for exactly 1x zoom or 1:1 background
    return textureSample(tex, tex_sampler, uv);
}

// Catmull-Rom Bicubic Upsampling
fn sample_bicubic(uv: vec2<f32>) -> vec4<f32> {
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let res = params.tex_size;
    let pixel = uv * res - 0.5;
    let frac = fract(pixel);
    let p = floor(pixel);

    // Catmull-Rom weights
    let w0 = (frac * (frac * (-frac + 2.0) - 1.0)) * 0.5;
    let w1 = (frac * (frac * (3.0 * frac - 5.0)) + 2.0) * 0.5;
    let w2 = (frac * (frac * (-3.0 * frac + 4.0) + 1.0)) * 0.5;
    let w3 = (frac * (frac * frac - frac)) * 0.5;

    let wx = array<f32, 4>(w0.x, w1.x, w2.x, w3.x);
    let wy = array<f32, 4>(w0.y, w1.y, w2.y, w3.y);

    var color = vec4<f32>(0.0);

    for (var j: i32 = -1; j <= 2; j++) {
        for (var i: i32 = -1; i <= 2; i++) {
            let offset = vec2<f32>(f32(i), f32(j));
            let sample_uv = (p + offset + 0.5) / res;
            
            // Bounds check for the 16 taps
            let c_uv = clamp(sample_uv, vec2<f32>(0.0), vec2<f32>(1.0));
            let sample_color = textureSampleLevel(tex, tex_sampler, c_uv, 0.0);
            
            let weight = wx[i + 1] * wy[j + 1];
            color += sample_color * weight;
        }
    }
    return color;
}

// ─── Mode 0: Full-screen zoom ────────────────────────────────────────
fn screen_mode(uv: vec2<f32>) -> vec4<f32> {
    let mouse_uv = params.mouse / params.screen_size;
    let zoomed_uv = mouse_uv + (uv - mouse_uv) / params.zoom;
    return sample_bicubic(zoomed_uv);
}

// ─── Mode 1: Lens (cursor / region / screen+radius) ─────────────────
fn lens_mode(uv: vec2<f32>, pixel: vec2<f32>) -> vec4<f32> {
    let dx = pixel.x - params.circle_center.x;
    let dy = pixel.y - params.circle_center.y;
    let dist_sq = dx * dx + dy * dy;
    let r_sq = params.radius * params.radius;

    // Border ring (3px)
    if (params.has_border == 1u) {
        let inner_r = max(params.radius - 3.0, 0.0);
        let inner_r_sq = inner_r * inner_r;
        if (dist_sq <= r_sq && dist_sq > inner_r_sq) {
            return params.border_color;
        }
    }

    if (dist_sq <= r_sq) {
        // Inside circle: sample zoomed source
        let offset = vec2<f32>(dx, dy) / params.zoom;
        let src_uv = (params.zoom_center + offset) / params.screen_size;
        return sample_bicubic(src_uv);
    } else {
        // Outside circle: 1:1 background
        var bg = sample_clamped(uv);
        if (params.has_overlay == 1u) {
            bg = vec4<f32>(bg.rgb * 0.33, bg.a);
        }
        return bg;
    }
}

// ─── Mode 2: Focus (full zoom + spotlight dimming) ───────────────────
fn focus_mode(uv: vec2<f32>, pixel: vec2<f32>) -> vec4<f32> {
    // Full-screen zoom centered on mouse
    let mouse_uv = params.mouse / params.screen_size;
    let zoomed_uv = mouse_uv + (uv - mouse_uv) / params.zoom;
    let color = sample_bicubic(zoomed_uv);

    // Distance from spotlight center (mouse)
    let dx = pixel.x - params.mouse.x;
    let dy = pixel.y - params.mouse.y;
    let dist_sq = dx * dx + dy * dy;
    let r_sq = params.radius * params.radius;

    // Border ring
    if (params.has_border == 1u) {
        let inner_r = max(params.radius - 2.0, 0.0);
        let inner_r_sq = inner_r * inner_r;
        if (dist_sq <= r_sq && dist_sq > inner_r_sq) {
            return params.border_color;
        }
    }

    // Inside spotlight: full brightness
    if (dist_sq <= r_sq) {
        return color;
    }

    // Feather zone: smooth blend
    let outer_r = params.radius + params.feather;
    let outer_r_sq = outer_r * outer_r;
    if (dist_sq <= outer_r_sq) {
        let dist = sqrt(dist_sq);
        let t = (dist - params.radius) / params.feather;
        let brightness = 1.0 - t * (1.0 - params.dim_factor);
        return vec4<f32>(color.rgb * brightness, color.a);
    }

    // Outside: dimmed
    return vec4<f32>(color.rgb * params.dim_factor, color.a);
}
