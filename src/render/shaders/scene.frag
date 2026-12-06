#version 330 core

in vec3 v_normal;
in vec3 v_world_position;

uniform vec4 u_color;
uniform float u_selected;
uniform float u_unlit;
uniform vec3 u_camera_position;

out vec4 frag_color;

void main() {
    vec3 normal = normalize(v_normal);
    vec3 view_direction = normalize(u_camera_position - v_world_position);
    float rim = pow(1.0 - abs(dot(normal, view_direction)), 2.0);
    vec3 color;

    if (u_unlit > 0.5) {
        color = u_color.rgb;
    } else {
        vec3 light_direction = normalize(vec3(0.35, 0.85, 0.45));
        float diffuse = abs(dot(normal, light_direction));
        vec3 half_direction = normalize(light_direction + view_direction);
        float specular = pow(max(dot(normal, half_direction), 0.0), 48.0);

        color = u_color.rgb * (0.36 + 0.64 * diffuse);
        color += vec3(0.18) * specular;
        color += rim * vec3(0.10, 0.12, 0.14);
    }

    if (u_selected > 0.0) {
        vec3 highlight = vec3(1.0, 0.82, 0.25);
        color = mix(color, highlight, 0.28 * u_selected);
        color += rim * vec3(0.55, 0.45, 0.15) * u_selected;
    }

    frag_color = vec4(color, u_color.a);
}
