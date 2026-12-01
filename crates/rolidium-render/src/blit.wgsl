// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only

// ---- blit offscreen colour into the host render pass ----
struct BOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@group(0) @binding(0) var blit_tex: texture_2d<f32>;
@group(0) @binding(1) var blit_samp: sampler;
// the effects of the recording mode on the background (see `set_blit_params`)
struct BlitParams {
    p: array<vec4<f32>, 4>,
}
@group(0) @binding(2) var<uniform> bp: BlitParams;

@vertex
fn vs_blit(@builtin(vertex_index) vi: u32) -> BOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: BOut;
    o.clip = vec4<f32>(p[vi], 0.0, 1.0);
    o.uv = vec2<f32>((p[vi].x + 1.0) * 0.5, 1.0 - (p[vi].y + 1.0) * 0.5);
    return o;
}

@fragment
fn fs_blit(i: BOut) -> @location(0) vec4<f32> {
    let c = textureSample(blit_tex, blit_samp, i.uv);
    if (bp.p[0].x > 0.5) {
        // only a pixel that has the colour of the background is changed: a body is never touched
        let bg = bp.p[0].yzw;
        if (all(abs(c.rgb - bg) < vec3<f32>(0.012))) {
            var g = mix(bp.p[1].xyz, bp.p[2].xyz, i.uv.y);
            let d = (i.uv - bp.p[3].xy) / max(bp.p[3].zw, vec2<f32>(0.001));
            let k = exp(-dot(d, d) * 2.2) * bp.p[1].w;
            g = g * (1.0 - k);
            return vec4<f32>(g, c.a);
        }
    }
    return c;
}
