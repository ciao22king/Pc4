#version 450
// Samples the guest frame. The sampler is created with the filter the
// performance plan chose (nearest or linear), so GPU presentation and the CPU
// upscaler in perf::upscale match.
layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;
layout(set = 0, binding = 0) uniform sampler2D u_frame;

void main() {
    o_color = texture(u_frame, v_uv);
}
