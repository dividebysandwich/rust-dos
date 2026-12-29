// The card's memory for a read back on OpenGL ES (gl/reads.rs), which
// reads no texture of bytes: four bytes of a row a pixel, the first in
// red, from row u_from.y of layer u_from.x of u_mem on.

#ifdef GL_ES
precision highp usampler2DArray;
#endif

uniform usampler2DArray u_mem;
uniform ivec2 u_from;

out vec4 o_color;

void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    ivec3 at = ivec3(p.x * 4, p.y + u_from.y, u_from.x);
    uvec4 bytes = uvec4(
        texelFetch(u_mem, at, 0).r,
        texelFetch(u_mem, at + ivec3(1, 0, 0), 0).r,
        texelFetch(u_mem, at + ivec3(2, 0, 0), 0).r,
        texelFetch(u_mem, at + ivec3(3, 0, 0), 0).r);
    o_color = vec4(bytes) / 255.0;
}
