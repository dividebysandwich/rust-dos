// A surface in the card's memory, 8 bits a channel, into a colour buffer
// (src/voodoo/mirror.rs's `BufferLoad`): each pixel of the buffer, u_scale
// of its pixels across, gets the surface's pixel at the same place, cut
// to its top 5-6-5 bits as src/win32/ddraw/d3d/shadow.rs's `load` cuts
// it, and widened again by repeating them.

#ifdef GL_ES
precision highp usampler2DArray;
#endif

// The card's memory, and how its bytes lie in the layers of u_mem
// (src/voodoo/gl.rs's `MemoryLayout`): its size less one, where
// addresses wrap, log2 of the bytes a row and of the bytes a layer.
uniform usampler2DArray u_mem;
uniform ivec3 u_mem_layout;
// The surface: its first byte, its stride and its bytes a pixel.
uniform ivec3 u_plane;
uniform float u_scale;

out vec4 o_color;

uint byte_at(uint a) {
    a &= uint(u_mem_layout.x);
    uint row = uint(u_mem_layout.y);
    uint layer = uint(u_mem_layout.z);
    uint x = a & ((1u << row) - 1u);
    // Shifted before it is masked: Direct3D's compiler, which ANGLE
    // uses, loses the mask of `(a & mask) >> row`.
    uint y = (a >> row) & ((1u << (layer - row)) - 1u);
    return texelFetch(u_mem, ivec3(int(x), int(y), int(a >> layer)), 0).r;
}

void main() {
    uvec2 p = uvec2(gl_FragCoord.xy / u_scale);
    uint a = uint(u_plane.x) + p.y * uint(u_plane.y) + p.x * uint(u_plane.z);
    uint r = byte_at(a + 2u) >> 3;
    uint g = byte_at(a + 1u) >> 2;
    uint b = byte_at(a) >> 3;
    uvec3 c = uvec3(r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2);
    o_color = vec4(vec3(c) / 255.0, 1.0);
}
