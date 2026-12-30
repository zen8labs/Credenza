
// Pixels with straight edges and all as large as each other, also where one of them does not take a
// whole number of those of the screen: only the one that both share is of both colors.
void main() {
    vec2 place = v_coords * size - 0.5;
    vec2 first = floor(place);
    vec2 share = clamp((place - first - 0.5) * shown / size + 0.5, 0.0, 1.0);
    gl_FragColor = texture2D(tex, (first + 0.5 + share) / size) * alpha;
}
