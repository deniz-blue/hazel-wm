#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform mat3 cutout_matrix;
uniform vec4 cutout_rect;
uniform vec4 cutout_radii;

float cutout_coverage() {
    vec2 position = (cutout_matrix * vec3(gl_FragCoord.xy, 1.0)).xy;
    vec2 half_size = cutout_rect.zw * 0.5;
    vec2 from_centre = position - cutout_rect.xy - half_size;
    float radius = from_centre.x < 0.0
        ? (from_centre.y < 0.0 ? cutout_radii.x : cutout_radii.w)
        : (from_centre.y < 0.0 ? cutout_radii.y : cutout_radii.z);
    vec2 past_corner = abs(from_centre) - half_size + radius;
    float distance = length(max(past_corner, 0.0)) + min(max(past_corner.x, past_corner.y), 0.0) - radius;
    return clamp(0.5 - distance, 0.0, 1.0);
}

void main() {
    vec4 color = texture2D(tex, v_coords);

#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    color = color * cutout_coverage();

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
