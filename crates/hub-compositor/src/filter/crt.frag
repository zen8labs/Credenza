
// How far the glass bends, each way. See `Look::under` in filter.rs, which does the same.
uniform vec2 bend;

// How much of the colors is seen that a stripe of the mask is for, and of the others. All in all it is as
// bright as without. These are for the numbers of a picture: of the light it is the square.
const vec2 MASK = vec2(1.109, 0.941);

void main() {
    vec2 from_middle = v_coords * 2.0 - 1.0;
    from_middle *= 1.0 + bend * from_middle.yx * from_middle.yx;
    vec4 color = texture2D(tex, from_middle * 0.5 + 0.5);

    // Stripes of red, green and blue, as wide as a pixel, or more where these are small.
    float wide = max(1.0, floor(shown.y / 1000.0));
    vec3 from = fract(v_coords.x * shown.x / (3.0 * wide) + vec3(0.0, 0.66667, 0.33333));
    color.rgb = min(color.rgb * mix(MASK.yyy, MASK.xxx, step(from, vec3(0.33333))), 1.0);

    // Nothing is beside the glass.
    vec2 inside = clamp((1.0 - abs(from_middle)) * shown * 0.5 + 0.5, 0.0, 1.0);
    float edge = bend.x > 0.0 ? inside.x * inside.y : 1.0;
    gl_FragColor = color * edge * alpha;
}
