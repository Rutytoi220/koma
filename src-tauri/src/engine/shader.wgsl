struct Uniforms {
    transform_scale: vec2<f32>,
    transform_offset: vec2<f32>,
    tex_size: vec2<f32>,
    compare_mode: u32,
    split_pos: f32,
    apply_srgb_encode: u32,
    exposure: f32,
    brilliance: f32,
    highlights: f32,
    shadows: f32,
    contrast: f32,
    brightness: f32,
    black_point: f32,
    saturation: f32,
    vibrance: f32,
    warmth: f32,
    tint: f32,
    sharpness: f32,
    vignette_intensity: f32,
    vignette_radius: f32,
    _pad: f32,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> u: Uniforms;

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    var uvs = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(1.0, 0.0),
    );

    let p = positions[vid] * u.transform_scale + u.transform_offset;
    var out: VertexOutput;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

fn cbrt_signed(x: f32) -> f32 {
    return sign(x) * pow(abs(x), 1.0 / 3.0);
}

fn linear_srgb_to_oklab(c: vec3<f32>) -> vec3<f32> {
    let l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    let m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    let s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;

    let l_ = cbrt_signed(l);
    let m_ = cbrt_signed(m);
    let s_ = cbrt_signed(s);

    return vec3<f32>(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    );
}

fn oklab_to_linear_srgb(lab: vec3<f32>) -> vec3<f32> {
    let l_ = lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z;
    let m_ = lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z;
    let s_ = lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    return vec3<f32>(
         4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    );
}

fn linear_to_srgb_channel(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

fn linear_to_srgb(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        linear_to_srgb_channel(rgb.r),
        linear_to_srgb_channel(rgb.g),
        linear_to_srgb_channel(rgb.b),
    );
}

fn luma_linear(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn apply_adjustments(uv: vec2<f32>, base_rgba: vec4<f32>) -> vec3<f32> {
    var rgb = max(base_rgba.rgb, vec3<f32>(0.0));

    // 1. Luminance-only Unsharp Mask (Sharpness) in linear light
    if (u.sharpness > 0.001) {
        let texel = 1.0 / max(u.tex_size, vec2<f32>(1.0));
        let c0 = luma_linear(rgb);
        let n = luma_linear(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(0.0, -texel.y), 0.0).rgb);
        let s = luma_linear(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(0.0,  texel.y), 0.0).rgb);
        let w = luma_linear(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-texel.x, 0.0), 0.0).rgb);
        let e = luma_linear(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>( texel.x, 0.0), 0.0).rgb);
        let blur = 0.25 * (n + s + w + e);
        let detail = c0 - blur;
        let amount = (u.sharpness / 100.0) * 1.8;
        let scale = select(1.0, max(0.0, (c0 + detail * amount) / max(c0, 1e-4)), c0 > 1e-4);
        rgb = rgb * scale;
    }

    // 2. Exposure (-5.0 to +5.0 EV) in linear light
    if (abs(u.exposure) > 0.0001) {
        rgb = rgb * exp2(u.exposure);
    }

    // 3. Black Point (-100 to +100)
    if (abs(u.black_point) > 0.01) {
        let bp = (u.black_point / 100.0) * 0.08;
        if (bp > 0.0) {
            // Crush blacks smoothly while keeping white point anchored
            rgb = max(rgb - vec3<f32>(bp), vec3<f32>(0.0)) / max(1.0 - bp, 0.001);
        } else {
            // Lift blacks gently
            rgb = rgb * (1.0 + bp) - vec3<f32>(bp * 0.5);
        }
    }

    // 4. Convert to Oklab perceptual space for tonal & color adjustments
    var lab = linear_srgb_to_oklab(max(rgb, vec3<f32>(0.0)));
    var L = clamp(lab.x, 0.0, 2.0);
    var a = lab.y;
    var b = lab.z;

    // Brilliance (-100 to +100): lifts shadows & midtones while compressing highlights
    if (abs(u.brilliance) > 0.01) {
        let br = u.brilliance / 100.0;
        let mid_weight = 4.0 * L * max(1.0 - L, 0.0);
        let shadow_lift = (1.0 - smoothstep(0.0, 0.65, L)) * 0.14;
        let hi_protect = smoothstep(0.65, 1.0, L) * 0.08;
        L = max(0.0, L + br * (shadow_lift + mid_weight * 0.10 - hi_protect));
    }

    // Shadows (-100 to +100)
    if (abs(u.shadows) > 0.01) {
        let sh = u.shadows / 100.0;
        let mask = 1.0 - smoothstep(0.02, 0.55, L);
        L = max(0.0, L + sh * mask * 0.24);
    }

    // Highlights (-100 to +100)
    if (abs(u.highlights) > 0.01) {
        let hi = u.highlights / 100.0;
        let mask = smoothstep(0.45, 0.98, min(L, 1.0));
        L = max(0.0, L + hi * mask * 0.24);
    }

    // Brightness (-100 to +100): perceptual midtone lift
    if (abs(u.brightness) > 0.01) {
        let b_norm = u.brightness / 100.0;
        let gamma = exp2(-b_norm * 0.75);
        L = pow(max(L, 0.0), gamma);
    }

    // Contrast (-100 to +100): smooth S-curve around perceptual mid-gray
    if (abs(u.contrast) > 0.01) {
        let c_norm = u.contrast / 100.0;
        let pivot = 0.52;
        let l_clamped = clamp(L, 0.0, 1.0);
        let s_curve = l_clamped - pivot;
        let factor = 1.0 + c_norm * 0.85;
        let contrasted = clamp(pivot + s_curve * factor, 0.0, 1.0);
        // Preserve HDR headroom above 1.0
        L = select(contrasted, L + (contrasted - l_clamped), L > 1.0);
    }

    // Warmth & Tint in Oklab (scaled by L so blacks remain neutral)
    let chroma_l_mask = smoothstep(0.0, 0.15, L);
    if (abs(u.warmth) > 0.01) {
        let w_norm = u.warmth / 100.0;
        b += w_norm * 0.085 * chroma_l_mask;
        a += w_norm * 0.015 * chroma_l_mask;
    }
    if (abs(u.tint) > 0.01) {
        let t_norm = u.tint / 100.0;
        a += t_norm * 0.085 * chroma_l_mask;
    }

    // Saturation (-100 to +100)
    if (abs(u.saturation) > 0.01) {
        let sat_scale = max(0.0, 1.0 + u.saturation / 100.0);
        a *= sat_scale;
        b *= sat_scale;
    }

    // Vibrance (-100 to +100): boosts low-chroma colors more than high-chroma
    if (abs(u.vibrance) > 0.01) {
        let vib = u.vibrance / 100.0;
        let chroma = sqrt(a * a + b * b);
        let sat_mask = clamp(chroma / 0.28, 0.0, 1.0);
        let vib_scale = max(0.0, 1.0 + vib * (1.0 - sat_mask) * 0.85);
        a *= vib_scale;
        b *= vib_scale;
    }

    // Convert back to linear sRGB
    rgb = oklab_to_linear_srgb(vec3<f32>(L, a, b));
    rgb = max(rgb, vec3<f32>(0.0));

    // 5. Vignette (intensity -100..+100, radius 0..100)
    if (abs(u.vignette_intensity) > 0.01) {
        let d = distance(uv, vec2<f32>(0.5, 0.5)) * 1.41421356; // 0 at center, 1 at corners
        let inner = mix(0.15, 0.85, clamp(u.vignette_radius / 100.0, 0.0, 1.0));
        let falloff = smoothstep(inner, 1.08, d);
        let vig = u.vignette_intensity / 100.0;
        // Positive intensity darkens edges, negative lightens edges
        let mul = max(0.0, 1.0 - vig * falloff * 0.85);
        rgb *= mul;
    }

    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let base_rgba = textureSample(src_tex, src_sampler, in.uv);

    var show_original = false;
    var is_divider = false;
    if (u.compare_mode == 1u) {
        show_original = true;
    } else if (u.compare_mode == 2u) {
        let dist_px = abs(in.uv.x - u.split_pos) * u.tex_size.x;
        if (dist_px < 1.2) {
            is_divider = true;
        } else if (in.uv.x < u.split_pos) {
            show_original = true;
        }
    }

    if (is_divider) {
        return vec4<f32>(0.95, 0.95, 0.97, 1.0);
    }

    var out_rgb: vec3<f32>;
    if (show_original) {
        out_rgb = clamp(base_rgba.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        out_rgb = apply_adjustments(in.uv, base_rgba);
    }

    if (u.apply_srgb_encode != 0u) {
        out_rgb = linear_to_srgb(out_rgb);
    }

    return vec4<f32>(out_rgb, base_rgba.a);
}
