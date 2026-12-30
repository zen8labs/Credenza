
// How much of a line there is at this distance from its middle. It is wider where it is brighter, and as
// bright all in all: a parabola twice, which is close to how a beam fades, and quick.
//
// Light can be added up, unlike the numbers of a picture. A gamma of 2 is close enough, and quick too.
vec3 beam(vec3 color, float distance) {
    vec3 wide = 0.62 + 0.38 * color;
    vec3 far = min(distance / wide, 1.0);
    vec3 near = 1.0 - far * far;
    return color * color * near * near * (0.9375 / wide);
}

// Each line of the texture as a beam draws it.
void main() {
    float at = v_coords.y * size.y - 0.5;
    float above = floor(at);
    float distance = at - above;
    vec4 first = texture2D(tex, vec2(v_coords.x, (above + 0.5) / size.y));
    vec4 second = texture2D(tex, vec2(v_coords.x, (above + 1.5) / size.y));
    vec3 light = beam(first.rgb, distance) + beam(second.rgb, 1.0 - distance);
    gl_FragColor = vec4(sqrt(min(light, 1.0)), mix(first.a, second.a, distance)) * alpha;
}
