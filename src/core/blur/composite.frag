#version 100

precision highp float;

uniform sampler2D tex;
uniform vec4 source_rect;
uniform mat3 clip_matrix;
uniform vec4 clip_rect;
uniform vec4 clip_radii;
uniform float alpha;

float clip_coverage() {
    vec2 position = (clip_matrix * vec3(gl_FragCoord.xy, 1.0)).xy;
    vec2 half_size = clip_rect.zw * 0.5;
    vec2 from_centre = position - clip_rect.xy - half_size;
    float radius = from_centre.x < 0.0
        ? (from_centre.y < 0.0 ? clip_radii.x : clip_radii.w)
        : (from_centre.y < 0.0 ? clip_radii.y : clip_radii.z);
    vec2 past_corner = abs(from_centre) - half_size + radius;
    float distance = length(max(past_corner, 0.0)) + min(max(past_corner.x, past_corner.y), 0.0) - radius;
    return clamp(0.5 - distance, 0.0, 1.0);
}

void main() {
    vec2 uv = (gl_FragCoord.xy - source_rect.xy) / source_rect.zw;
    float coverage = alpha * clip_coverage();
    gl_FragColor = vec4(texture2D(tex, uv).rgb * coverage, coverage);
}
