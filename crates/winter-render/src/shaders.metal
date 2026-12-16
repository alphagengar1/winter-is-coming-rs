// WinterIsComing renderer shaders. Compiled at startup from source (no Xcode needed to build).
#include <metal_stdlib>
using namespace metal;

// Must match winter_render::Sprite (28 bytes)
struct Sprite {
    float x, y, w, h, rot;
    ushort tex;
    uchar layer;
    uchar flags;
    uchar4 rgba;
};

// Must match winter_render::metal::ViewUniforms
struct ViewU {
    float2 origin;      // display's bottom-left, global points
    float2 size;        // display size, points
    float2 atlas;       // atlas side, pixels
    float shade;
    float halo;
};

struct SpriteOut {
    float4 pos [[position]];
    float2 uv;
    half4 tint;
};

vertex SpriteOut sprite_vs(uint vid [[vertex_id]], uint iid [[instance_id]],
                           const device Sprite* sprites [[buffer(0)]],
                           const device ushort4* slots [[buffer(1)]],
                           constant ViewU& v [[buffer(2)]]) {
    Sprite s = sprites[iid];
    float2 corner = float2(float(vid & 1u), float(vid >> 1u));      // strip: (0,0) (1,0) (0,1) (1,1)
    float2 local = (corner - 0.5) * float2(s.w, s.h);
    float c = cos(s.rot), sn = sin(s.rot);
    float2 p = float2(s.x, s.y) + float2(local.x * c - local.y * sn, local.x * sn + local.y * c);
    ushort4 r = slots[s.tex];
    SpriteOut o;
    o.pos = float4((p - v.origin) / v.size * 2.0 - 1.0, 0.0, 1.0);
    // Atlas rows run top to bottom; the quad's top (corner.y = 1) samples the slot's first row
    o.uv = (float2(r.xy) + float2(corner.x, 1.0 - corner.y) * float2(r.zw)) / v.atlas;
    half4 t = half4(s.rgba) / 255.0h;
    t.rgb *= t.a;
    // Additive: with (one, one-minus-source-alpha) blending, a zero alpha adds the colour
    if (s.flags & 1u) t.a = 0.0h;
    o.tint = t;
    return o;
}

fragment half4 sprite_fs(SpriteOut in [[stage_in]],
                         texture2d<half> atlas [[texture(0)]],
                         sampler smp [[sampler(0)]]) {
    return atlas.sample(smp, in.uv) * in.tint;
}

// Must match winter_render::piles::PileInstance (32 bytes)
struct Pile {
    float x, y, w, h;
    uint offset;
    uint texels;
    uint2 pad;
};

struct PileOut {
    float4 pos [[position]];
    float2 local;                   // (0...1 across, points above the quad's bottom)
    uint offset [[flat]];
    uint texels [[flat]];
    float width [[flat]];
};

vertex PileOut pile_vs(uint vid [[vertex_id]], uint iid [[instance_id]],
                       const device Pile* piles [[buffer(0)]],
                       constant ViewU& v [[buffer(2)]]) {
    Pile pl = piles[iid];
    float2 corner = float2(float(vid & 1u), float(vid >> 1u));
    float2 p = float2(pl.x, pl.y) + corner * float2(pl.w, pl.h);
    PileOut o;
    o.pos = float4((p - v.origin) / v.size * 2.0 - 1.0, 0.0, 1.0);
    o.local = float2(corner.x, corner.y * pl.h);
    o.offset = pl.offset;
    o.texels = pl.texels;
    o.width = pl.w;
    return o;
}

constant float TOP_BIAS = 16.0;
constant float TOP_RANGE = 72.0;
constant float UNDER_RANGE = 24.0;
constant float BASE = 16.0;

fragment float4 pile_fs(PileOut in [[stage_in]],
                        const device uchar4* data [[buffer(0)]],
                        constant ViewU& v [[buffer(2)]]) {
    // Linear filtering along the row, like the 1-pixel texture in the Swift version
    float f = clamp(in.local.x * float(in.texels) - 0.5, 0.0, float(in.texels - 1u));
    uint i0 = uint(floor(f));
    uint i1 = min(i0 + 1u, in.texels - 1u);
    float4 d = mix(float4(data[in.offset + i0]), float4(data[in.offset + i1]), fract(f)) / 255.0;
    float top_h = d.r * TOP_RANGE - TOP_BIAS;
    float under = d.g * UNDER_RANGE;
    float y = in.local.y - BASE;
    float present = smoothstep(0.25, 0.9, top_h + under) * d.b;
    float top = clamp(top_h - y + 0.5, 0.0, 1.0);
    float bottom = clamp(y + under + 0.5, 0.0, 1.0);
    float body = top * bottom * present;
    float shade = smoothstep(0.5, 7.0, top_h - y) * v.shade;
    float3 col = mix(float3(1.0), float3(0.74, 0.82, 0.95), shade);
    float g = fract(sin(dot(floor(float2(in.local.x * in.width * 3.0, y * 2.0)), float2(12.9898, 78.233))) * 43758.5453);
    col -= (g - 0.5) * 0.04;
    float halo = clamp(1.0 - (y - top_h) / 2.0, 0.0, 1.0) * (1.0 - top) * bottom * present * v.halo;
    float a = body * 0.97;
    float3 rgb = col * a + float3(0.42, 0.52, 0.70) * halo * (1.0 - a);
    return float4(rgb, a + halo * (1.0 - a));
}
