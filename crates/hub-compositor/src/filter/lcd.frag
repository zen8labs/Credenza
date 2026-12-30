
// How dark the gap between two pixels is.
const float GAP = 0.6;
// How much each third of a pixel is of its color.
const float THIRDS = 0.06;

void main() {
    vec2 place = v_coords * size;
    vec2 pixel = floor(place);
    vec2 within = place - pixel;
    vec4 color = texture2D(tex, (pixel + 0.5) / size);

    // The gap is a tenth of a pixel, but at least about one of the screen.
    vec2 one = size / shown;
    vec2 edge = min(within, 1.0 - within);
    vec2 open = clamp((edge + one * 0.25) / max(vec2(0.1), one), 0.0, 1.0);
    float shines = mix(GAP, 1.0, open.x * open.y);

    vec3 thirds = 1.0 + THIRDS * cos(6.2832 * (within.x - vec3(0.1667, 0.5, 0.8333)));
    gl_FragColor = vec4(min(color.rgb * shines * thirds * 1.06, 1.0), color.a) * alpha;
}
