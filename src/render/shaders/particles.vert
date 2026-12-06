#version 330 core

layout (location = 0) in vec3 a_position;
layout (location = 1) in float a_age;

uniform mat4 u_view_proj;

out float v_age;

void main() {
    vec4 clip_position = u_view_proj * vec4(a_position, 1.0);
    gl_Position = clip_position;
    gl_PointSize = clamp(1500.0 / max(clip_position.w, 1.0), 2.0, 8.0);
    v_age = a_age;
}
