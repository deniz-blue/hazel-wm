#version 100

attribute vec2 corner;
varying vec2 uv;

void main() {
    uv = corner;
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
