@group(0) @binding(0) var edited_tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> bins: array<atomic<u32>, 1024>;

@compute @workgroup_size(16, 16, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(edited_tex);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }

    let rgba = textureLoad(edited_tex, vec2<i32>(gid.xy), 0);
    let r_bin = min(u32(clamp(rgba.r, 0.0, 1.0) * 255.0 + 0.5), 255u);
    let g_bin = min(u32(clamp(rgba.g, 0.0, 1.0) * 255.0 + 0.5), 255u);
    let b_bin = min(u32(clamp(rgba.b, 0.0, 1.0) * 255.0 + 0.5), 255u);

    let luma = 0.2126 * rgba.r + 0.7152 * rgba.g + 0.0722 * rgba.b;
    let l_bin = min(u32(clamp(luma, 0.0, 1.0) * 255.0 + 0.5), 255u);

    atomicAdd(&bins[r_bin], 1u);
    atomicAdd(&bins[256u + g_bin], 1u);
    atomicAdd(&bins[512u + b_bin], 1u);
    atomicAdd(&bins[768u + l_bin], 1u);
}
