
// HDR for a screen, or a recording, that has none.

vec3 light_of(vec3 pq) {
    vec3 root = pow(clamp(pq, 0.0, 1.0), vec3(1.0 / M2));
    return pow(max(root - C1, 0.0) / (C2 - C3 * root), vec3(1.0 / M1));
}

// From the primaries of BT.2020 to those of BT.709, by columns.
const mat3 NARROWER = mat3(
    1.6604910, -0.1245505, -0.0181508,
    -0.5876411, 1.1328999, -0.1005789,
    -0.0728499, -0.0083494, 1.1187297
);
// From here on what is brighter is squeezed into what is left up to white.
const float KNEE = 0.6;

void main() {
    vec4 color = texture2D(tex, v_coords);
    vec3 own = color.rgb / max(color.a, 0.001);
    // White is 1 from here on, and light can be brighter.
    vec3 light = max(NARROWER * light_of(own) / WHITE, 0.0);
    float most = max(max(light.r, light.g), max(light.b, 0.0001));
    float over = max(most - KNEE, 0.0) / (1.0 - KNEE);
    float shown = min(most, KNEE) + (1.0 - KNEE) * over / (1.0 + over);
    vec3 usual = pow(clamp(light * shown / most, 0.0, 1.0), vec3(1.0 / GAMMA));
    gl_FragColor = vec4(usual * color.a, color.a) * alpha;
}
