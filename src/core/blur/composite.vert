#version 100

uniform mat3 projection;
attribute vec2 position;

void main() {
    gl_Position = vec4((projection * vec3(position, 1.0)).xy, 0.0, 1.0);
}
