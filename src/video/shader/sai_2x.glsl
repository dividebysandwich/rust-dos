// An implementation of Derek Liauw Kie Fa's 2xSaI algorithm, written from
// the algorithm; no code was taken from another one. It compares colours
// for equality only, so it suits pictures of few colours, and mixes them
// in whole channels from 0 to 255, rounded down.
//
// Each native pixel `a` gives a 2x2 block: `a` itself at its top left, and
// what goes between it and its neighbours to the right, below and diagonal:
//
//   i e f j
//   g a b k
//   h c d l
//   m n o p

uniform sampler2D u_frame;
uniform vec2 u_source;
uniform sampler2D u_overlay;
uniform bool u_overlay_enabled;
uniform bool u_unflipped;

in vec2 v_uv;
out vec4 o_color;

// The colour in a texel. The frame's edge goes on outside it.
vec3 texel(ivec2 p) {
    ivec2 at = clamp(p, ivec2(0), ivec2(u_source) - 1);
    return floor(texelFetch(u_frame, at, 0).rgb * 255.0 + 0.5);
}

vec3 mean(vec3 p, vec3 q) {
    return floor((p + q) * 0.5);
}

// Which of the crossing diagonals of `a` and of `b` lies on top, from two
// pixels around them: the rarer colour is the line, the other the ground.
// Above 0 for `a`, below 0 for `b`.
int rarer(vec3 a, vec3 b, vec3 p, vec3 q) {
    return int(!(p == a && q == a)) - int(!(p == b && q == b));
}

// What goes between `a` and its neighbour `b`, to the right. With the
// picture mirrored at the diagonal through `a`, the same rules give what
// goes between it and the pixel below.
vec3 between(vec3 a, vec3 b, vec3 c, vec3 d, vec3 e, vec3 f, vec3 h, vec3 i, vec3 j, vec3 l) {
    bool falling = a == d && b != c;
    bool rising = b == c && a != d;
    // A line of `a` down to the right, or a bend of it, crosses here.
    bool line_a = falling && a == e && b == l;
    bool bend_a = a == c && a == f && b != e && b == j;
    // The same of `b`, up to the right.
    bool line_b = rising && b == f && a == h;
    bool bend_b = b == e && b == d && a != f && a == i;
    if (!rising && !(a == d && b == c) && (line_a || bend_a)) {
        return a;
    }
    if (!falling && !(a == d && b == c) && (line_b || bend_b)) {
        return b;
    }
    return mean(a, b);
}

void main() {
    if (u_overlay_enabled) {
        ivec2 size = textureSize(u_overlay, 0);
        ivec2 at = clamp(ivec2(v_uv * vec2(size)), ivec2(0), size - 1);
        vec4 overlay = texelFetch(u_overlay, at, 0);
        if (overlay.a > 0.0) {
            o_color = overlay;
            return;
        }
    }
    // Cached rows retain source order; display rows follow the vertex UV.
    ivec2 at = u_unflipped ? ivec2(gl_FragCoord.xy) : ivec2(floor(v_uv * u_source * 2.0));
    ivec2 s = at / 2;
    ivec2 part = at - 2 * s;

    vec3 a = texel(s);
    vec3 pixel = a;
    if (part != ivec2(0)) {
        vec3 b = texel(s + ivec2(1, 0));
        vec3 c = texel(s + ivec2(0, 1));
        vec3 d = texel(s + ivec2(1, 1));
        vec3 e = texel(s + ivec2(0, -1));
        vec3 f = texel(s + ivec2(1, -1));
        vec3 g = texel(s + ivec2(-1, 0));
        vec3 h = texel(s + ivec2(-1, 1));
        vec3 i = texel(s + ivec2(-1, -1));
        if (part == ivec2(1, 0)) {
            vec3 j = texel(s + ivec2(2, -1));
            vec3 l = texel(s + ivec2(2, 1));
            pixel = between(a, b, c, d, e, f, h, i, j, l);
        } else if (part == ivec2(0, 1)) {
            vec3 m = texel(s + ivec2(-1, 2));
            vec3 o = texel(s + ivec2(1, 2));
            pixel = between(a, c, b, d, g, h, f, i, m, o);
        } else if (a == d && b == c) {
            if (a != b) {
                vec3 k = texel(s + ivec2(2, 0));
                vec3 l = texel(s + ivec2(2, 1));
                vec3 n = texel(s + ivec2(0, 2));
                vec3 o = texel(s + ivec2(1, 2));
                int top = rarer(a, b, g, e) + rarer(a, b, k, f)
                    + rarer(a, b, h, n) + rarer(a, b, l, o);
                pixel = top > 0 ? a : top < 0 ? b : mean(a, b);
            }
        } else if (a == d) {
            pixel = a;
        } else if (b == c) {
            pixel = b;
        } else {
            pixel = floor((a + b + c + d) * 0.25);
        }
    }
    // As xBRZ's: the conversion to 8 bits lands on the whole number.
    o_color = vec4((pixel + 0.25) / 255.0, 1.0);
}
