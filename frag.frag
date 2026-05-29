#version 450

layout(location = 0) out vec4 out_color;

layout(push_constant) uniform PC {
    mat4 view_proj_inv;
    vec3 camera_pos;
    float _pad0;
    vec2 resolution;
    vec2 _pad1;
} pc;

vec3 ray_direction() {
    vec2 ndc = (gl_FragCoord.xy / pc.resolution) * 2.0 - 1.0;
    vec4 world = pc.view_proj_inv * vec4(ndc, 1.0, 1.0);
    return normalize(world.xyz / world.w - pc.camera_pos);
}

// --- SDF scene ---

float frep(float x, float y, float z) {
    return sqrt(x * x + y * y + z * z) - 1.0;
}

float scene(vec3 p) {
    return frep(p.x, p.y, p.z);
}
/*
vec3 normal(vec3 p) {
    const float e = 0.0005;
    return normalize(vec3(
            scene(p + vec3(e, 0, 0)) - scene(p - vec3(e, 0, 0)),
            scene(p + vec3(0, e, 0)) - scene(p - vec3(0, e, 0)),
            scene(p + vec3(0, 0, e)) - scene(p - vec3(0, 0, e))
        ));
}*/

vec3 normal(vec3 p) {
    const float e = 0.0005;
    return normalize(vec3(
            scene(p + vec3(e, 0, 0)) - scene(p - vec3(e, 0, 0)),
            scene(p + vec3(0, e, 0)) - scene(p - vec3(0, e, 0)),
            scene(p + vec3(0, 0, e)) - scene(p - vec3(0, 0, e))
        ));
}

// --- Sphere trace ---

float march(vec3 ro, vec3 rd) {
    float t = 0.0;
    for (int i = 0; i < 128; ++i) {
        float d = scene(ro + rd * t);
        if (d < 0.0005) return t;
        if (t > 200.0) return -1.0;
        t += d;
    }
    return -1.0;
}

// --- Shading ---

vec3 shade(vec3 p) {
    vec3 n = normal(p);
    vec3 light = normalize(vec3(1.5, 3.0, -2.0));
    float diff = max(dot(n, light), 0.0);
    return vec3(0.8, 0.82, 0.85) * (0.15 + diff);
}

void main() {
    vec3 ro = pc.camera_pos;
    vec3 rd = ray_direction();
    float t = march(ro, rd);

    vec3 color;
    if (t > 0.0) {
        color = shade(ro + rd * t);
    } else {
        float sky = clamp(rd.y * 0.5 + 0.5, 0.0, 1.0);
        color = mix(vec3(0.6, 0.75, 0.9), vec3(0.18, 0.22, 0.36), sky);
    }

    out_color = vec4(color, 1.0);
}
