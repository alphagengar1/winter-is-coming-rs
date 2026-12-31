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
    uint seed;                      // the pile's own number; only a pile of pieces uses it
    uint pad;
};

// Must match winter_render::looks::PileUniforms (240 bytes). How the pile pass fills its shape.
struct PileU {
    uint mode;                      // 0 smooth snow, 1 single pieces lying on the surface
    uint variants;                  // piece pictures in use, 0...4
    uint tints;                     // colours in use, 1...8
    float piece;                    // length of a lying piece, points
    float squash;                   // how flat pieces lie (1 = as drawn)
    float cover;                    // share of places that hold a piece
    float2 pad;
    float4 slots[4];                // each picture's place in the atlas, pixels (x, y, w, h)
    float4 tint[8];                 // piece colours
    float4 bed;                     // the litter between pieces; alpha = how solid
};

struct PileOut {
    float4 pos [[position]];
    float2 local;                   // (0...1 across, points above the quad's bottom)
    uint offset [[flat]];
    uint texels [[flat]];
    float width [[flat]];
    uint seed [[flat]];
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
    o.seed = pl.seed;
    return o;
}

constant float TOP_BIAS = 16.0;
constant float TOP_RANGE = 72.0;
constant float UNDER_RANGE = 24.0;
constant float BASE = 16.0;

// MARK: A pile of single pieces
//
// The same shape as the snow (one row of heights), filled with pieces lying on the surface. The pile
// is divided into places: three sets of columns about one piece wide, shifted against each other,
// and in every column two stacks of pieces, the second half a row above the first. Pieces end up
// about half a piece apart or closer. Each place gets everything about its piece from its own
// position (is there one, a small shift, a turn, a size, a picture, a colour), so the arrangement
// never changes between frames and travels with the pile.
//
// A piece is drawn whole or not at all: it shows when the pile under the middle of its column is
// deep enough to reach it. That makes the outline of the heap whole pieces sticking up. The first
// piece of every column rests on the surface and shows as soon as a little has landed there, each at
// its own depth, so a thin pile is a scatter of single pieces.
//
// Cost for one pixel: the row of heights is read twice here and once for each set of columns, and
// the atlas at most six times (once for each stack).

// Rows of one stack are this many lying pieces apart, columns this many piece lengths (wider in each
// later set, so the sets never line up for long)
constant float ROW_PITCH = 1.05;
constant float COL_PITCH = 1.08;
constant float COL_PITCH_STEP = 0.12;
// Rows above the first start up to this share of a row higher, column by column
constant float ROW_SPREAD = 0.2;
// Smallest piece, as a share of the full length
constant float SIZE_MIN = 0.8;
// A piece on the surface sits this low (1 = its square just touches the surface; lower hides the
// empty margin most pictures have, so the piece itself touches)
constant float SINK = 0.6;
// Depth (points) at which the first pieces on a bare surface show, and over how many lying-piece
// heights the rest of the first row follows
constant float FIRST_NEED = 0.3;
constant float FIRST_SPREAD = 0.4;
// A piece above the first row shows when the pile reaches this share of the way from its middle
// down to its lower edge
constant float RISE = 0.1;
// The bed stops this share of a lying piece below the top of the pile, and up to this much lower
// from lump to lump
constant float BED_BELOW = 0.5;
constant float BED_LUMPS = 0.5;
// Shadow: how much of the bed's colour is mixed into the pieces of each of the six stacks (back to
// front), and into pieces deep under the top. A piece in shadow takes the colour of the litter, so
// pale pieces do not turn grey.
constant float STACK_SHADOW[6] = { 0.45, 0.36, 0.27, 0.18, 0.09, 0.0 };
constant float BURIED = 0.15;
// Brightness: of a piece's cut edge, from a piece's lower edge to its upper edge, and from piece
// to piece
constant float EDGE_DARK = 0.62;
constant float TOP_LIGHT = 0.18;
constant float VARY = 0.3;

static uint scramble(uint x) {
    x ^= x >> 16; x *= 0x7feb352du;
    x ^= x >> 15; x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

// The numbers a place gets from its own position
static uint place_bits(int col, int row, uint stack, uint seed) {
    return scramble((uint(col) * 0x9e3779b1u) ^ scramble(uint(row) * 0x85ebca6bu + stack * 0xc2b2ae35u + seed));
}

// One of the four 0...1 numbers in `bits`
static float part(uint bits, uint shift) {
    return (float((bits >> shift) & 255u) + 0.5) / 256.0;
}

// What a texel of the pile's row says: top above the surface line, how far the underside is below
// it, visible
static float3 row_values(float4 texel) {
    return float3(texel.r / 255.0 * TOP_RANGE - TOP_BIAS, texel.g / 255.0 * UNDER_RANGE, texel.b / 255.0);
}

// The pile's row at texel position `t` (0 = the quad's left edge), filtered like the snow's
static float3 pile_row(const device uchar4* data, uint offset, uint texels, float t) {
    float f = clamp(t - 0.5, 0.0, float(texels - 1u));
    uint i0 = uint(floor(f));
    uint i1 = min(i0 + 1u, texels - 1u);
    return row_values(mix(float4(data[offset + i0]), float4(data[offset + i1]), fract(f)));
}

// The same from the one texel `t` falls in (one read; enough for where a whole piece sits)
static float3 pile_row_near(const device uchar4* data, uint offset, uint texels, float t) {
    return row_values(float4(data[offset + uint(clamp(int(floor(t)), 0, int(texels) - 1))]));
}

static float4 pile_pieces(PileOut in, const device uchar4* data, constant ViewU& v, constant PileU& look,
                          texture2d<half> atlas, sampler smp) {
    float col_w = in.width / float(in.texels);
    // Points from the pile's left edge, and above the surface line
    float2 p = float2(in.local.x * in.width, in.local.y - BASE);
    float3 here = pile_row(data, in.offset, in.texels, p.x / col_w);
    float above = p.y + here.y;                 // above the surface right here (it dips in a rounded corner)
    float bottom = clamp(above + 0.5, 0.0, 1.0);
    // Under the surface, and where a window in front covers the pile, nothing shows (the last line
    // multiplies by these two): stop before the work
    if (bottom * here.z <= 0.0) return float4(0.0);
    float len = look.piece;
    float lie = len * look.squash;              // height of a piece lying down
    float pitch = lie * ROW_PITCH;
    float sunk = 0.5 * lie * SINK;              // how high the middle of a piece on the surface is

    // The bed: litter in shadow under and between the pieces, up to a little below the top. Its top
    // is lumpy at the scale of a piece, so where it shows it is not a ruled line.
    float lump_x = p.x / (len * 0.5) + float(in.seed >> 10 & 1023u);
    float lump = mix(part(scramble(uint(int(floor(lump_x))) + in.seed), 0), part(scramble(uint(int(floor(lump_x)) + 1) + in.seed), 0),
                     smoothstep(0.0, 1.0, fract(lump_x)));
    float bed = clamp(here.x + here.y - lie * (BED_BELOW + BED_LUMPS * lump) - above + 0.5, 0.0, 1.0) * look.bed.a;
    uint speck = scramble((uint(int(floor(p.x * 0.5))) * 0x9e3779b1u) ^ scramble(uint(int(floor(p.y)) + 64) + in.seed));
    float4 col = float4(look.bed.rgb * (0.92 + 0.16 * part(speck, 0)) * bed, bed);

    for (uint s = 0u; s < 3u && look.variants > 0u; s++) {
        float fs = float(s);
        float col_pitch = len * (COL_PITCH + COL_PITCH_STEP * fs);
        // Each set, and each pile, starts its columns somewhere else
        float shift = fs * 0.37 + float(in.seed & 1023u) / 1024.0;
        int c = int(floor(p.x / col_pitch + shift));
        float mid_x = (float(c) + 0.5 - shift) * col_pitch;
        float3 at = pile_row_near(data, in.offset, in.texels, mid_x / col_w);
        float depth = at.x + at.y;              // how deep the pile is under this column
        float up = p.y + at.y;                  // this pixel's height above the surface under the column
        // The rows above the surface start a little higher in each set and each column, so the six
        // stacks' rows fall between each other
        float lift = (fs / 6.0 + ROW_SPREAD * part(place_bits(c, -1, s, in.seed), 0)) * pitch;
        for (uint h = 0u; h < 2u; h++) {
            // The second stack of a column sits half a row higher and has no piece on the surface
            float first_y = sunk + lift + 0.5 * float(h) * pitch;
            int row = int(floor((up - first_y) / pitch + 0.5));
            if (h == 0u) {
                row = max(row, 0);
            } else if (row < 0) {
                continue;
            }
            uint stack = s * 2u + h;
            uint b = place_bits(c, row, stack, in.seed);
            if (part(b, 0) >= look.cover) continue;
            float size = SIZE_MIN + (1.0 - SIZE_MIN) * part(b, 8);
            float cx = mid_x + (part(b, 16) - 0.5) * (col_pitch - len * size);
            if (cx - 0.5 * len * size < 0.0 || cx + 0.5 * len * size > in.width) continue;
            float cy, need;
            if (h == 0u && row == 0) {
                cy = sunk * size;
                need = FIRST_NEED + part(b, 24) * lie * FIRST_SPREAD;
            } else {
                cy = first_y + float(row) * pitch + (part(b, 24) - 0.5) * (pitch - lie * size);
                need = cy - 0.5 * lie * RISE;
            }
            if (depth < need) continue;
            // Into the piece's own picture: undo the squash, then the turn
            uint b2 = scramble(b ^ 0x68bc21ebu);
            float2 d = float2(p.x - cx, (up - cy) / look.squash);
            float turn = part(b2, 0) * 6.2831853;
            float cs = cos(turn), sn = sin(turn);
            float2 q = float2(d.x * cs + d.y * sn, d.y * cs - d.x * sn) / (len * size);
            if (abs(q.x) >= 0.5 || abs(q.y) >= 0.5) continue;
            float4 r = look.slots[((b2 >> 8) & 255u) % look.variants];
            float4 t = float4(atlas.sample(smp, (r.xy + (float2(q.x, -q.y) + 0.5) * r.zw) / v.atlas, level(0.0)));
            if (t.a <= 0.0) continue;
            float3 tint = look.tint[((b2 >> 16) & 255u) % max(look.tints, 1u)].rgb;
            float light = 1.0 - 0.5 * VARY + VARY * part(b2, 24);
            light *= 1.0 + TOP_LIGHT * clamp((up - cy) / (0.5 * lie * size), -1.0, 1.0);
            light *= mix(EDGE_DARK, 1.0, smoothstep(0.25, 0.95, t.a));
            float shadow = STACK_SHADOW[stack] + BURIED * smoothstep(lie, lie * 4.0, depth - cy);
            float3 lit = mix(t.rgb * tint * light, look.bed.rgb * t.a, shadow);
            col = float4(lit, t.a) + col * (1.0 - t.a);
        }
    }
    return col * (bottom * here.z);
}

fragment float4 pile_fs(PileOut in [[stage_in]],
                        const device uchar4* data [[buffer(0)]],
                        constant ViewU& v [[buffer(2)]],
                        constant PileU& look [[buffer(3)]],
                        texture2d<half> atlas [[texture(0)]],
                        sampler smp [[sampler(0)]]) {
    if (look.mode == 0) {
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
    return pile_pieces(in, data, v, look, atlas, smp);
}
