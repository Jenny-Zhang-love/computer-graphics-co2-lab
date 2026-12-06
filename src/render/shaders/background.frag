#version 330 core

in vec2 v_ndc;

uniform float u_aspect;

out vec4 frag_color;

void main() {
    vec2 p = vec2(v_ndc.x * u_aspect, v_ndc.y);
    float vertical = clamp(v_ndc.y * 0.5 + 0.5, 0.0, 1.0);

    vec3 top = vec3(0.37, 0.43, 0.49);
    vec3 bottom = vec3(0.56, 0.61, 0.67);
    vec3 color = mix(bottom, top, vertical);

    float vignette = smoothstep(0.35, 1.35, length(p));
    color *= 1.0 - 0.12 * vignette;

    frag_color = vec4(color, 1.0);
}
