#version 330 core

in vec3 v_normal;
in vec3 v_world_position;

uniform vec4 u_color;
uniform float u_selected;
uniform float u_unlit;
uniform float u_fresnel;
uniform float u_reflectivity;
uniform float u_specular;
uniform float u_alpha_edge;
uniform vec3 u_camera_position;

out vec4 frag_color;

void main() {
    vec3 normal = normalize(v_normal);
    vec3 view_direction = normalize(u_camera_position - v_world_position);
    float facing = abs(dot(normal, view_direction));
    float fresnel = pow(1.0 - facing, 3.0) * u_fresnel;
    float rim = pow(1.0 - facing, 2.0);

    vec3 color;
    float alpha = u_color.a;

    if (u_unlit > 0.5) {
        color = u_color.rgb;
    } else {
        vec3 light_direction = normalize(vec3(0.35, 0.85, 0.45));
        vec3 fill_direction = normalize(vec3(-0.55, 0.35, 0.55));
        vec3 rim_direction = normalize(vec3(-0.45, 0.55, -0.75));
        vec3 rim_right_direction = normalize(vec3(0.55, 0.45, -0.70));

        float diffuse = abs(dot(normal, light_direction));
        float fill_diffuse = abs(dot(normal, fill_direction));
        float rim_diffuse = abs(dot(normal, rim_direction));
        float rim_right_diffuse = abs(dot(normal, rim_right_direction));

        vec3 key_half = normalize(light_direction + view_direction);
        vec3 fill_half = normalize(fill_direction + view_direction);
        vec3 rim_half = normalize(rim_direction + view_direction);
        vec3 rim_right_half = normalize(rim_right_direction + view_direction);
        float key_specular = pow(max(dot(normal, key_half), 0.0), 64.0) * u_specular;
        float fill_specular = pow(max(dot(normal, fill_half), 0.0), 48.0) * u_specular * 0.70;
        float rim_specular = pow(max(dot(normal, rim_half), 0.0), 64.0) * u_specular * 0.95;
        float rim_right_specular = pow(max(dot(normal, rim_right_half), 0.0), 64.0) * u_specular * 0.60;

        vec3 environment = mix(
            vec3(0.20, 0.24, 0.29),
            vec3(0.68, 0.76, 0.82),
            clamp(normal.y * 0.5 + 0.5, 0.0, 1.0)
        );

        color = u_color.rgb * (0.32 + 0.62 * diffuse + 0.20 * fill_diffuse
            + 0.32 * rim_diffuse + 0.18 * rim_right_diffuse);
        color += vec3(key_specular + fill_specular + rim_specular + rim_right_specular);
        color += environment * u_reflectivity * fresnel;
        color += rim * vec3(0.10, 0.12, 0.14);
        alpha = clamp(alpha + u_alpha_edge * fresnel, 0.0, 1.0);
    }

    if (u_selected > 0.0) {
        vec3 highlight = vec3(1.0, 0.82, 0.25);
        color = mix(color, highlight, 0.28 * u_selected);
        color += rim * vec3(0.55, 0.45, 0.15) * u_selected;
    }

    frag_color = vec4(color, alpha);
}
