#version 450
// Fullscreen triangle: one oversized triangle covers the framebuffer, so the
// presentation pass needs no vertex buffer. Used by the Vulkan backend to draw
// the guest frame texture into the output image.
layout(location = 0) out vec2 v_uv;

void main() {
    vec2 corner = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    v_uv = corner;
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
