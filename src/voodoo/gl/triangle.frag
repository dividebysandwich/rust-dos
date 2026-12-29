// The 3dfx card's pixel pipeline for a triangle's pixel, as the software
// rasterizer has it (src/voodoo/raster.rs) in the card's integers: the
// texture units' lookups and combines, the colour and alpha combine,
// chroma key, alpha mask and test, fog, the depth value and, with
// u_dither, the dithering to 5-6-5. The depth test and the write masks
// are OpenGL's own, set for each draw, and so is blending where the draw
// doesn't dither.
//
// The buffers have 8 bits a component. Where fbzMode bit 8 dithers and
// u_dither is on, the colour is dithered to 5-6-5 with the card's matrix
// and rounding (`tables::dither_rb`) and widened again as the card's
// picture widens its pixels, so a pixel is the one the software rasterizer
// writes. The matrix is indexed by the card's pixel, so above 1x each cell
// covers u_scale by u_scale buffer pixels. The card blends before it
// dithers, with the 5-6-5 pixel it reads, and with fbzMode bit 19 takes
// the dither back out of that pixel first. OpenGL blends after the shader,
// so for a dithered draw that blends (u_card_blend) the shader blends
// itself, as the card does, with the pixels underneath in u_dst: the
// buffer being drawn into, behind a texture barrier, or where there is no
// barrier or the buffer has samples, a copy VoodooGl makes before it draws.
// With FETCH_EXT or FETCH_ARM defined, OpenGL ES's extension of that name
// gives the shader the pixel underneath (GL_EXT_shader_framebuffer_fetch,
// GL_ARM_shader_framebuffer_fetch), and u_dst isn't read.
//
// With PER_SAMPLE defined, u_dst is a copy of the buffer's samples, and a
// draw that blends runs once for each sample, u_sample: the fragment
// writes only that sample (gl_SampleMask, from GL_ARB_sample_shading) and
// blends with that sample of the copy, so each sample blends with what it
// holds, as each pixel does on the card. The shader still runs once a
// pixel, with the inputs and the depth of the pixel's centre, as in the
// draws that don't blend; reading gl_SampleID would run it at each
// sample's place instead. A u_sample below 0 writes every sample.
//
// The texture units pick their levels of detail as the card does, in
// perspective from each pixel's footprint (the triangle's gradients,
// v_dx and v_dy, with S/W, T/W and W at the pixel), and without it the
// triangle's level (v_lod). They read and filter the card's texels
// themselves with its fractions. With anisotropy (u_gl_sampling) OpenGL
// filters them instead, at the card's level.

// As in triangle.vert: OpenGL ES has no noperspective, and with a W of 1
// at every vertex its interpolation is the same.
#ifdef GL_ES
#define SCREEN_LINEAR
#else
#define SCREEN_LINEAR noperspective
#endif

SCREEN_LINEAR in vec4 v_color;
SCREEN_LINEAR in vec2 v_zw;
SCREEN_LINEAR in vec3 v_tex0;
SCREEN_LINEAR in vec3 v_tex1;
flat in vec2 v_lod;
flat in vec3 v_dx0;
flat in vec3 v_dy0;
flat in vec3 v_dx1;
flat in vec3 v_dy1;

#ifdef FETCH_EXT
inout vec4 o_color;
#else
out vec4 o_color;
#endif

// The registers, as their bits.
uniform int u_fbzcp;
uniform int u_fbz;
uniform int u_alpha;
uniform int u_fog;
uniform int u_color0;
uniform int u_color1;
uniform int u_chroma;
uniform int u_chroma_range;
uniform int u_zacolor;
uniform int u_fogcolor;
uniform int u_stipple;
uniform int u_yorigin;
uniform int u_fogblend[64];
uniform int u_fogdelta[64];
// Compare against zaColor in the colour pass, then write the interpolated
// depth in a stencil-masked depth pass when fbzMode bit 20 is set.
uniform int u_constant_depth;
// Buffer pixels a card pixel is across.
uniform float u_scale;
// The scale the texels' levels are picked for: u_scale where the screen
// shows the buffer at that scale, 1 where the buffers reach it only
// through the card's memory, at the card's resolution
// (`VoodooGl::level_scale`).
uniform float u_level_scale;
// Whether to dither as the card does where fbzMode says so
// (`voodoo_dither`).
uniform int u_dither;

// Bit 0 and 1: texture unit 0 and 1 draw; bit 2: unit 0 hands out its
// configuration (u_config) instead.
uniform int u_units;
uniform int u_config;
uniform sampler2D u_tex0;
uniform sampler2D u_tex1;
uniform int u_tmode0;
uniform int u_tmode1;
// Level 0's size in texels.
uniform vec2 u_tsize0;
uniform vec2 u_tsize1;
// lodmin, lodmax, lodbias (8.8), and the detail factor's bias, maximum
// and scale.
uniform ivec3 u_tlod0;
uniform ivec3 u_tlod1;
// The card's level the texture's first starts at, the levels it has
// (lodmask) and the fraction bits it filters with.
uniform ivec3 u_tlevels0;
uniform ivec3 u_tlevels1;
// Whether OpenGL filters the texels (with anisotropy).
uniform int u_gl_sampling;
uniform ivec3 u_tdetail0;
uniform ivec3 u_tdetail1;
// Whether the shader blends as the card does, with the pixels the draw
// goes over in u_dst (with OpenGL's blending off): 0 not, 1 with an alpha
// of 255, 2 with the alpha planes' alpha (fbzMode bit 18 and an
// auxiliary buffer to hold them).
uniform int u_card_blend;
#ifdef PER_SAMPLE
uniform sampler2DMS u_dst;
uniform int u_sample;
#else
uniform sampler2D u_dst;
#endif

bool bit(int v, int n) {
    return ((v >> n) & 1) != 0;
}

// The card's dither matrices (`tables::DITHER_MATRIX_4X4` and `_2X2`), by
// row and column.
const int DITHER4[16] = int[16](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
const int DITHER2[16] = int[16](2, 10, 2, 10, 14, 6, 14, 6, 2, 10, 2, 10, 14, 6, 14, 6);

// The card's pixel the fragment is in.
ivec2 cardPixel() {
    return ivec2(floor(gl_FragCoord.xy / u_scale));
}

// A pixel's row as the card counts rows when it iterates them, before the
// Y origin flips them: what the stipple and dither patterns go by.
int iteratedRow(ivec2 pixel) {
    return bit(u_fbz, 17) ? u_yorigin - pixel.y : pixel.y;
}

// Where in the dither matrix a pixel is.
int ditherIndex(ivec2 pixel) {
    return ((iteratedRow(pixel) & 3) << 2) | (pixel.x & 3);
}

bool dithers() {
    return u_dither != 0 && bit(u_fbz, 8);
}

// A colour dithered to 5-6-5 and widened back to 8 bits a component.
ivec3 dither565(ivec3 c, int d) {
    int r = (((c.r << 1) - (c.r >> 4) + (c.r >> 7) + d) >> 1) >> 3;
    int g = (((c.g << 2) - (c.g >> 4) + (c.g >> 6) + d) >> 2) >> 2;
    int b = (((c.b << 1) - (c.b >> 4) + (c.b >> 7) + d) >> 1) >> 3;
    return ivec3((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2));
}

// A register's colour: red, green, blue and alpha.
ivec4 argb(int c) {
    return ivec4((c >> 16) & 255, (c >> 8) & 255, c & 255, (c >> 24) & 255);
}

// The chroma key test: the key, or a Voodoo2's range test with chromaRange
// bit 28 (each component between the key's and the range's, or outside
// with its exclusive bit; all of them, or any in union mode).
bool chromaRejects(ivec3 c) {
    ivec3 key = argb(u_chroma).rgb;
    if (!bit(u_chroma_range, 28)) {
        return c == key;
    }
    ivec3 high = argb(u_chroma_range).rgb;
    int results = 0;
    for (int i = 0; i < 3; i++) {
        bool inside = key[i] <= c[i] && c[i] <= high[i];
        if (inside != bit(u_chroma_range, 26 - i)) {
            results++;
        }
    }
    return bit(u_chroma_range, 27) ? results != 0 : results == 3;
}

// An iterated colour component as 8 bits: the integer part wraps, with the
// card's cases for -1 and 256 (CLAMPED_ARGB).
int clampedColor(float f) {
    int v = int(floor(f));
    if (bit(u_fbzcp, 28)) {
        return clamp(v, 0, 255);
    }
    v &= 0xFFF;
    if (v == 0xFFF) {
        return 0;
    }
    if (v == 0x100) {
        return 0xFF;
    }
    return v & 0xFF;
}

int clampedZ(float z) {
    int v = int(floor(z));
    if (bit(u_fbzcp, 28)) {
        return clamp(v, 0, 0xFFFF);
    }
    v &= 0xFFFFF;
    if (v == 0xFFFFF) {
        return 0;
    }
    if (v == 0x10000) {
        return 0xFFFF;
    }
    return v & 0xFFFF;
}

// W's integer part as 8 bits.
int clampedW(float w) {
    int v = (int(floor(w)) << 16) >> 16;
    if (bit(u_fbzcp, 28)) {
        return clamp(v, 0, 0xFF);
    }
    v &= 0xFFFF;
    if (v == 0xFFFF) {
        return 0;
    }
    if (v == 0x100) {
        return 0xFF;
    }
    return v & 0xFF;
}

// A 32-bit fraction as the card's 4.12 floating point: the leading zeros,
// then the inverted bits after the first one.
int float412(uint temp) {
    if ((temp & 0xFFFF0000u) == 0u) {
        return 0xFFFF;
    }
    int exp = 0;
    while (exp < 15 && (temp & (0x80000000u >> uint(exp))) == 0u) {
        exp++;
    }
    int v = (exp << 12) | int((~temp >> uint(19 - exp)) & 0xFFFu);
    return v < 0xFFFF ? v + 1 : v;
}

int wfloat(float w) {
    if (w < 0.0 || w >= 1.0) {
        return 0;
    }
    return float412(uint(w * 4294967296.0));
}

// A depth, or the W that looks up the fog table, with the depth bias, as
// `Row::biased` in src/voodoo/raster.rs has it.
int biased(int d) {
    return bit(u_fbz, 16) ? clamp(d + ((u_zacolor << 16) >> 16), 0, 0xFFFF) : d;
}

int depthValue() {
    int d;
    if (!bit(u_fbz, 3)) {
        d = clampedZ(v_zw.x);
    } else if (!bit(u_fbz, 21)) {
        d = wfloat(v_zw.y);
    } else if (v_zw.x < 0.0 || v_zw.x >= 65536.0) {
        d = 0;
    } else {
        d = float412(uint(v_zw.x * 65536.0));
    }
    return biased(d);
}

// The pixel's footprint in perspective (8.8) less 2 log2(1/W), as
// `Footprint` in src/voodoo/raster.rs has it: half of log2 of the longer
// of W times the gradients of S/W and T/W less S/W and T/W times W's.
int footprint(vec3 stw, vec3 dx, vec3 dy) {
    vec2 across = stw.z * dx.xy - stw.xy * dx.z;
    vec2 down = stw.z * dy.xy - stw.xy * dy.z;
    float squared = max(dot(across, across), dot(down, down));
    return squared > 0.0 ? int(round(log2(squared) * 128.0)) : -(1000 << 8);
}

// A texture unit's level of detail at the pixel (8.8), as `texture` in
// src/voodoo/raster.rs has it: with perspective the footprint plus
// 2 log2(1/W), without it the triangle's level, then the bias, and with
// textureMode bit 4 the 4x4 dither matrix's 16ths of a level, before it
// is clamped to the unit's limits.
int levelOfDetail(vec3 stw, float lodbase, vec3 dx, vec3 dy, int mode, ivec3 lod) {
    int l = int(lodbase);
    if (bit(mode, 0)) {
        // `reciplog` takes |W|, and gives 1000 levels for 0.
        float aw = abs(stw.z);
        l = footprint(stw, dx, dy) + 2 * (aw > 0.0 ? int(round(-log2(aw) * 256.0)) : 1000 << 8);
    }
    l += lod.z;
    if (bit(mode, 4) && dithers()) {
        l += DITHER4[ditherIndex(cardPixel())] << 4;
    }
    return l;
}

// A texel's coordinates at a level of `wrap` texels less one, clamped
// where textureMode bits 6 and 7 say so, and wrapped.
ivec2 texelAt(ivec2 at, int mode, ivec2 wrap) {
    if (bit(mode, 6)) {
        at.x = clamp(at.x, 0, wrap.x);
    }
    if (bit(mode, 7)) {
        at.y = clamp(at.y, 0, wrap.y);
    }
    return at & wrap;
}

// The texel at `at` of a level, from texture level `stored`, which holds
// it or (`spread` 1) the level after it at twice its size
// (`mirror::decode`).
ivec4 texel(sampler2D tex, ivec2 at, int stored, int spread) {
    return ivec4(round(texelFetch(tex, at << spread, stored) * 255.0));
}

// Whether a texture unit's combine reads its texel, the unit's local
// colour (`uses_local`): where it doesn't, the texel isn't read.
bool usesLocal(int mode) {
    int c = (mode >> 14) & 7;
    int add = (mode >> 18) & 3;
    int ca = (mode >> 23) & 7;
    return bit(mode, 13) || c == 1 || c == 3 || add == 1 || add == 2 || bit(mode, 22)
        || ca == 1 || ca == 3 || ((mode >> 27) & 3) != 0;
}

// a to b by `f` 256ths, as the card blends (`tables::bilinear`).
ivec4 blend(ivec4 a, ivec4 b, int f) {
    return a + (((b - a) * f) >> 8);
}

// A texture unit's texel and the level of detail it was read at (8.8),
// with `dx` and `dy` the unit's gradients of S/W, T/W and W.
ivec4 fetch(sampler2D tex, vec3 stw, float lodbase, vec3 dx, vec3 dy, int mode, vec2 size,
    ivec3 lod, ivec3 levels, out int level) {
    vec2 st = bit(mode, 0) ? stw.xy / stw.z : stw.xy;
    if (bit(mode, 3) && stw.z < 0.0) {
        st = vec2(0.0);
    }
    int l = levelOfDetail(stw, lodbase, dx, dy, mode, lod);
    // The combine takes the card's level; the texels come from the level
    // the card would take at u_level_scale times its resolution, where
    // S/W and T/W change that many times slower a pixel: the same at 1x,
    // sharper above.
    // Raised to lodmin, then lowered to lodmax: lodmax where lodmin is
    // above it, as the card has it (GLSL's clamp leaves that undefined).
    level = min(max(l, lod.x), lod.y);
    int sharper = int(round(log2(u_level_scale) * 256.0));
    int sampled = min(max(l - sharper, lod.x), lod.y);
    if (!usesLocal(mode)) {
        // The combine reads only the level.
        return ivec4(0);
    }
    if (u_gl_sampling != 0) {
        // OpenGL's level from the gradients is log2 of the level 0 texels
        // a pixel spans, less the levels before the texture's first:
        // scaled to the card's level, less half a level, as OpenGL rounds
        // to the nearest level where the card takes the one below. They are
        // the triangle's gradients of S and T: the strips of the outermost
        // pixels and the squares of points (`fill_outer_pixels` and
        // `fill_points` in src/voodoo/gl.rs) hold S and T still across them,
        // so dFdx or dFdy would be 0 there.
        bool perspective = bit(mode, 0);
        vec2 across = perspective ? (dx.xy - st * dx.z) / stw.z : dx.xy;
        vec2 down = perspective ? (dy.xy - st * dy.z) / stw.z : dy.xy;
        float span = 0.5 * log2(max(max(dot(across, across), dot(down, down)), 1e-12));
        float k = exp2(float(sampled) / 256.0 - 0.498 - span);
        vec4 c = textureGrad(tex, st / size, across * k / size, down * k / size);
        return ivec4(round(c * 255.0));
    }
    // The level, the next one where the texture hasn't it, and the
    // texture's level that holds it.
    int ilod = sampled >> 8;
    int stored = min(ilod, 8);
    if (((levels.y >> min(ilod, 31)) & 1) == 0) {
        ilod++;
    }
    ilod = min(ilod, 8);
    int spread = ilod - stored;
    stored -= levels.x;
    ivec2 wrap = (ivec2(size) - 1) >> ilod;
    // The card's S and T are 14.18 in level 0 texels, which wrap.
    st -= 16384.0 * floor((st + 8192.0) / 16384.0);
    bool point = sampled == lod.x ? !bit(mode, 2) : !bit(mode, 1);
    if (point) {
        ivec2 at = ivec2(floor(st * exp2(float(-ilod))));
        return texel(tex, texelAt(at, mode, wrap), stored, spread);
    }
    // Bilinear, from half a texel back, with the card's fraction bits.
    ivec2 at = ivec2(floor(st * exp2(float(8 - ilod)))) - 128;
    ivec2 f = at & levels.z;
    ivec2 a = texelAt(at >> 8, mode, wrap);
    ivec2 b = texelAt((at >> 8) + 1, mode, wrap);
    ivec4 top = blend(texel(tex, a, stored, spread), texel(tex, ivec2(b.x, a.y), stored, spread), f.x);
    ivec4 bottom = blend(texel(tex, ivec2(a.x, b.y), stored, spread), texel(tex, b, stored, spread), f.x);
    return blend(top, bottom, f.y);
}

// A texture unit's combine of its texel (local) with the unit before it
// (other).
ivec4 combineTexture(int mode, ivec4 local, ivec4 other, int level, ivec3 detail) {
    ivec3 c = !bit(mode, 12) ? other.rgb : ivec3(0);
    int a = !bit(mode, 21) ? other.a : 0;
    if (bit(mode, 13)) {
        c -= local.rgb;
    }
    if (bit(mode, 22)) {
        a -= local.a;
    }
    int factor = detail.x <= level ? 0 : min(((detail.x - level) << detail.z) >> 8, detail.y);
    ivec3 b = ivec3(0);
    int select = (mode >> 14) & 7;
    if (select == 1) {
        b = local.rgb;
    } else if (select == 2) {
        b = ivec3(other.a);
    } else if (select == 3) {
        b = ivec3(local.a);
    } else if (select == 4) {
        b = ivec3(factor);
    } else if (select == 5) {
        b = ivec3(level & 0xFF);
    }
    int ba = 0;
    select = (mode >> 23) & 7;
    if (select == 1 || select == 3) {
        ba = local.a;
    } else if (select == 2) {
        ba = other.a;
    } else if (select == 4) {
        ba = factor;
    } else if (select == 5) {
        ba = level & 0xFF;
    }
    // With trilinear on (bit 30), the reverse blend bits flip at odd
    // levels, as in raster.rs's texture_combine.
    bool odd = bit(mode, 30) && ((level >> 8) & 1) != 0;
    if (bit(mode, 17) == odd) {
        b ^= ivec3(0xFF);
    }
    if (bit(mode, 26) == odd) {
        ba ^= 0xFF;
    }
    c = (c * (b + 1)) >> 8;
    a = (a * (ba + 1)) >> 8;
    int add = (mode >> 18) & 3;
    if (add == 1) {
        c += local.rgb;
    } else if (add == 2) {
        c += ivec3(local.a);
    }
    if (((mode >> 27) & 3) != 0) {
        a += local.a;
    }
    ivec4 r = clamp(ivec4(c, a), 0, 255);
    if (bit(mode, 20)) {
        r.rgb ^= ivec3(0xFF);
    }
    if (bit(mode, 29)) {
        r.a ^= 0xFF;
    }
    return r;
}

// The colour combine unit on c_other and c_local.
ivec4 combineColor(ivec4 other, ivec4 local, ivec4 texel) {
    int cp = u_fbzcp;
    ivec3 c = !bit(cp, 8) ? other.rgb : ivec3(0);
    int a = !bit(cp, 17) ? other.a : 0;
    if (bit(cp, 9)) {
        c -= local.rgb;
    }
    if (bit(cp, 18)) {
        a -= local.a;
    }
    ivec3 b = ivec3(0);
    int select = (cp >> 10) & 7;
    if (select == 1) {
        b = local.rgb;
    } else if (select == 2) {
        b = ivec3(other.a);
    } else if (select == 3) {
        b = ivec3(local.a);
    } else if (select == 4) {
        b = ivec3(texel.a);
    } else if (select == 5) {
        b = texel.rgb;
    }
    int ba = 0;
    select = (cp >> 19) & 7;
    if (select == 1 || select == 3) {
        ba = local.a;
    } else if (select == 2) {
        ba = other.a;
    } else if (select == 4) {
        ba = texel.a;
    }
    if (!bit(cp, 13)) {
        b ^= ivec3(0xFF);
    }
    if (!bit(cp, 22)) {
        ba ^= 0xFF;
    }
    c = (c * (b + 1)) >> 8;
    a = (a * (ba + 1)) >> 8;
    int add = (cp >> 14) & 3;
    if (add == 1) {
        c += local.rgb;
    } else if (add == 2) {
        c += ivec3(local.a);
    }
    if (((cp >> 23) & 3) != 0) {
        a += local.a;
    }
    ivec4 r = clamp(ivec4(c, a), 0, 255);
    if (bit(cp, 16)) {
        r.rgb ^= ivec3(0xFF);
    }
    if (bit(cp, 25)) {
        r.a ^= 0xFF;
    }
    return r;
}

bool alphaTest(int a) {
    int reference = (u_alpha >> 24) & 0xFF;
    int f = (u_alpha >> 1) & 7;
    if (f == 0) {
        return false;
    } else if (f == 1) {
        return a < reference;
    } else if (f == 2) {
        return a == reference;
    } else if (f == 3) {
        return a <= reference;
    } else if (f == 4) {
        return a > reference;
    } else if (f == 5) {
        return a != reference;
    } else if (f == 6) {
        return a >= reference;
    }
    return true;
}

ivec3 fog(ivec3 c, int itera, ivec2 pixel) {
    ivec3 fc = argb(u_fogcolor).rgb;
    ivec3 f;
    if (bit(u_fog, 5)) {
        f = fc;
    } else {
        ivec3 t = !bit(u_fog, 1) ? fc : ivec3(0);
        if (!bit(u_fog, 2)) {
            t -= c;
        }
        int blend;
        int source = (u_fog >> 3) & 3;
        if (source == 0) {
            int w = biased(wfloat(v_zw.y));
            int i = w >> 10;
            // The delta comes masked and signed (`DrawState::fogdelta`).
            int deltaval = u_fogdelta[i] * ((w >> 2) & 0xFF);
            int delta = deltaval >> 10;
            // fogMode bit 6 dithers the delta with the 4x4 matrix.
            if (dithers() && bit(u_fog, 6)) {
                delta = ((deltaval >> 6) + DITHER4[ditherIndex(pixel)]) >> 4;
            }
            blend = u_fogblend[i] + delta;
        } else if (source == 1) {
            blend = itera;
        } else if (source == 2) {
            blend = clampedZ(v_zw.x) >> 8;
        } else {
            blend = clampedW(v_zw.y);
        }
        f = (t * (blend + 1)) >> 8;
    }
    return clamp(!bit(u_fog, 2) ? c + f : f, 0, 255);
}

// The card's alpha blending (`Row::finish` in src/voodoo/raster.rs) of
// the colour `c` (before fog `prefog`) with the pixel there, read from
// u_dst or the buffer: its 5-6-5 bits, less the dither with fbzMode bit
// 19 or widened by repeating the high ones (our choice, see there), and
// its alpha from the alpha planes or 255 (u_card_blend, set for dithered
// draws alone).
ivec4 cardBlend(ivec4 c, ivec3 prefog, ivec2 pixel) {
#if defined(FETCH_EXT)
    vec4 under = o_color;
#elif defined(FETCH_ARM)
    vec4 under = gl_LastFragColorARM;
#elif defined(PER_SAMPLE)
    vec4 under = texelFetch(u_dst, ivec2(gl_FragCoord.xy), max(u_sample, 0));
#else
    vec4 under = texelFetch(u_dst, ivec2(gl_FragCoord.xy), 0);
#endif
    ivec4 dst = ivec4(round(under * 255.0));
    ivec3 d = dst.rgb & ivec3(0xF8, 0xFC, 0xF8);
    int da = u_card_blend == 2 ? dst.a : 0xFF;
    if (bit(u_fbz, 19) && dithers()) {
        int i = ditherIndex(pixel);
        int m = bit(u_fbz, 11) ? DITHER2[i] : DITHER4[i];
        d = ivec3(((d.r << 1) + 15 - m) >> 1, ((d.g << 2) + 15 - m) >> 2, ((d.b << 1) + 15 - m) >> 1);
    } else {
        d |= d >> ivec3(5, 6, 5);
    }
    int sa = c.a;
    ivec3 s = c.rgb;
    int f = (u_alpha >> 8) & 15;
    ivec3 src = ivec3(0);
    if (f == 1) {
        src = (s * (sa + 1)) >> 8;
    } else if (f == 2) {
        src = (s * (d + 1)) >> 8;
    } else if (f == 3) {
        src = (s * (da + 1)) >> 8;
    } else if (f == 4) {
        src = s;
    } else if (f == 5) {
        src = (s * (0x100 - sa)) >> 8;
    } else if (f == 6) {
        src = (s * (0x100 - d)) >> 8;
    } else if (f == 7) {
        src = (s * (0x100 - da)) >> 8;
    } else if (f == 15) {
        src = (s * (min(sa, 0x100 - da) + 1)) >> 8;
    }
    f = (u_alpha >> 12) & 15;
    ivec3 add = ivec3(0);
    if (f == 1) {
        add = (d * (sa + 1)) >> 8;
    } else if (f == 2) {
        add = (d * (s + 1)) >> 8;
    } else if (f == 3) {
        add = (d * (da + 1)) >> 8;
    } else if (f == 4) {
        add = d;
    } else if (f == 5) {
        add = (d * (0x100 - sa)) >> 8;
    } else if (f == 6) {
        add = (d * (0x100 - s)) >> 8;
    } else if (f == 7) {
        add = (d * (0x100 - da)) >> 8;
    } else if (f == 15) {
        add = (d * (prefog + 1)) >> 8;
    }
    int a = ((u_alpha >> 16) & 15) == 4 ? sa : 0;
    if (((u_alpha >> 20) & 15) == 4) {
        a += da;
    }
    return clamp(ivec4(src + add, a), 0, 255);
}

void main() {
#ifdef PER_SAMPLE
    gl_SampleMask[0] = u_sample < 0 ? -1 : 1 << u_sample;
#endif
    ivec4 iter = ivec4(clampedColor(v_color.r), clampedColor(v_color.g), clampedColor(v_color.b), clampedColor(v_color.a));

    // The texture units, TMU 1 first, whose output TMU 0 combines with.
    int level0 = 0;
    int level1 = 0;
    ivec4 texel0 = ivec4(0);
    ivec4 texel1 = ivec4(0);
    if (bit(u_units, 1)) {
        texel1 = fetch(u_tex1, v_tex1, v_lod.y, v_dx1, v_dy1, u_tmode1, u_tsize1, u_tlod1,
            u_tlevels1, level1);
    }
    if (bit(u_units, 0)) {
        texel0 = fetch(u_tex0, v_tex0, v_lod.x, v_dx0, v_dy0, u_tmode0, u_tsize0, u_tlod0,
            u_tlevels0, level0);
    }
    ivec4 texel = ivec4(0);
    if (bit(u_units, 1)) {
        texel = combineTexture(u_tmode1, texel1, texel, level1, u_tdetail1);
    }
    if (bit(u_units, 2)) {
        texel = argb(u_config);
    } else if (bit(u_units, 0)) {
        texel = combineTexture(u_tmode0, texel0, texel, level0, u_tdetail0);
    }

    // Stippling with the pattern (the rotating one draws every pixel).
    ivec2 pixel = cardPixel();
    if (bit(u_fbz, 2) && bit(u_fbz, 12)) {
        int index = ((iteratedRow(pixel) & 3) << 3) | (~pixel.x & 7);
        if (((u_stipple >> index) & 1) == 0) {
            discard;
        }
    }

    int select = u_fbzcp & 3;
    ivec4 other = select == 0 ? iter : select == 1 ? texel : select == 2 ? argb(u_color1) : ivec4(0);
    // The chroma key tests c_other before its alpha is chosen.
    if (bit(u_fbz, 1) && chromaRejects(other.rgb)) {
        discard;
    }
    select = (u_fbzcp >> 2) & 3;
    other.a = select == 0 ? iter.a : select == 1 ? texel.a : select == 2 ? argb(u_color1).a : 0;
    if (bit(u_fbz, 13) && (other.a & 1) == 0) {
        discard;
    }
    if (bit(u_alpha, 0) && !alphaTest(other.a)) {
        discard;
    }

    ivec4 color0 = argb(u_color0);
    ivec3 local;
    if (!bit(u_fbzcp, 7)) {
        local = !bit(u_fbzcp, 4) ? iter.rgb : color0.rgb;
    } else {
        local = (texel.a & 0x80) == 0 ? iter.rgb : color0.rgb;
    }
    select = (u_fbzcp >> 5) & 3;
    int alocal = select == 0 ? iter.a : select == 1 ? color0.a : select == 2 ? clampedZ(v_zw.x) & 0xFF : clampedW(v_zw.y) & 0xFF;
    ivec4 c = combineColor(other, ivec4(local, alocal), texel);
    ivec3 prefog = c.rgb;
    if (bit(u_fog, 0)) {
        c.rgb = fog(c.rgb, iter.a, pixel);
    }

    int depth = u_constant_depth != 0 ? u_zacolor & 0xFFFF : depthValue();
    gl_FragDepth = float(depth) / 65535.0;
    if (u_card_blend != 0) {
        c = cardBlend(c, prefog, pixel);
    }
    if (dithers()) {
        int i = ditherIndex(pixel);
        c.rgb = dither565(c.rgb, bit(u_fbz, 11) ? DITHER2[i] : DITHER4[i]);
    }
    o_color = vec4(c) / 255.0;
}
