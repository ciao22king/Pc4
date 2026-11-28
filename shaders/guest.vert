#version 450
// Vertex stage used when the command processor has no translated GCN shader to
// run: it draws the vertex buffer the emulator binds (position xy, colour rgba,
// 32-byte stride) through the same pipeline the translated shaders use.
layout(location = 0) in vec4 a_position;
layout(location = 1) in vec4 a_color;
layout(location = 0) out vec4 v_color;

void main() {
    v_color = a_color;
    gl_Position = vec4(a_position.xy, a_position.z, 1.0);
}
