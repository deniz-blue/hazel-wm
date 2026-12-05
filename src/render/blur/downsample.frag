#version 100

precision mediump float;

uniform sampler2D tex;
uniform vec2 half_texel;
uniform float offset;
varying vec2 uv;

void main() {
    vec2 reach = half_texel * offset;
    vec4 sum = texture2D(tex, uv) * 4.0;
    sum += texture2D(tex, uv - reach);
    sum += texture2D(tex, uv + reach);
    sum += texture2D(tex, uv + vec2(reach.x, -reach.y));
    sum += texture2D(tex, uv - vec2(reach.x, -reach.y));
    gl_FragColor = sum / 8.0;
}
