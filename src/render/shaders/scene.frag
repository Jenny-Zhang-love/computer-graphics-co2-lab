#version 330 core

in vec3 v_normal;
in vec3 v_world_position;

uniform vec4 u_color;
uniform float u_selected;
uniform vec3 u_camera_position;

out vec4 frag_color;

void main() {
    vec3 normal = normalize(v_normal);
    vec3 light_direction = normalize(vec3(0.35, 0.85, 0.45));
    float diffuse = abs(dot(normal, light_direction));

    vec3 view_direction = normalize(u_camera_position - v_world_position);
    float rim = pow(1.0 - abs(dot(normal, view_direction)), 2.0);

    vec3 color = u_color.rgb * (0.38 + 0.62 * diffuse);
    color += rim * vec3(0.10, 0.12, 0.14);

    vec3 highlight = vec3(1.0, 0.82, 0.25);
    color = mix(color, highlight, 0.55 * u_selected);
    color += rim * 0.35 * u_selected;

    frag_color = vec4(color, 1.0);
}
