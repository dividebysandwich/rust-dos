// The depth buffer's 16-bit values for a read back on OpenGL ES
// (gl/reads.rs), which reads no depth: two of a row's values a pixel, the
// left one in red (its low byte) and green, the right one in blue and
// alpha, from the card's row u_from.x on. Each is taken in the middle of
// the card's pixel, u_from.y of the buffer's pixels across.

uniform sampler2D u_src;
uniform ivec2 u_from;

out vec4 o_color;

ivec2 value(ivec2 card) {
    ivec2 at = card * u_from.y + u_from.y / 2;
    // The last pixel of an odd row has no right one.
    if (at.x >= textureSize(u_src, 0).x) {
        return ivec2(0);
    }
    // The card's value over 65535 (triangle.frag).
    int v = int(round(clamp(texelFetch(u_src, at, 0).r, 0.0, 1.0) * 65535.0));
    return ivec2(v & 255, v >> 8);
}

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    ivec2 card = ivec2(p.x * 2, p.y + u_from.x);
    o_color = vec4(ivec4(value(card), value(card + ivec2(1, 0)))) / 255.0;
}
