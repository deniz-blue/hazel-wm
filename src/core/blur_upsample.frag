#version 100

precision mediump float;

uniform sampler2D tex;
uniform vec2 half_texel;
uniform float offset;
varying vec2 uv;

void main() {
    vec2 reach = half_texel * offset;
    vec4 sum = texture2D(tex, uv + vec2(-reach.x * 2.0, 0.0));
    sum += texture2D(tex, uv + vec2(-reach.x, reach.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(0.0, reach.y * 2.0));
    sum += texture2D(tex, uv + vec2(reach.x, reach.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(reach.x * 2.0, 0.0));
    sum += texture2D(tex, uv + vec2(reach.x, -reach.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(0.0, -reach.y * 2.0));
    sum += texture2D(tex, uv + vec2(-reach.x, -reach.y)) * 2.0;
    gl_FragColor = sum / 12.0;
}
