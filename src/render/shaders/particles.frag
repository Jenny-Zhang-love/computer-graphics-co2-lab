#version 330 core

in float v_age;

out vec4 frag_color;

void main() {
    vec2 offset = gl_PointCoord * 2.0 - 1.0;
    if (dot(offset, offset) > 1.0) {
        discard;
    }

    float alpha = (1.0 - v_age) * 0.75;
    vec3 color = mix(vec3(0.55, 0.80, 0.95), vec3(0.88, 0.96, 1.0), 1.0 - v_age);
    frag_color = vec4(color, alpha);
}
