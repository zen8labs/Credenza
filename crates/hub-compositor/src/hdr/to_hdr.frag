
// Usual colors on a screen that has HDR.

vec3 pq(vec3 light) {
    vec3 root = pow(clamp(light, 0.0, 1.0), vec3(M1));
    return pow((C1 + C2 * root) / (1.0 + C3 * root), vec3(M2));
}

// From the primaries of BT.709 to those of BT.2020, by columns.
const mat3 WIDER = mat3(
    0.6274039, 0.0690973, 0.0163914,
    0.3292830, 0.9195404, 0.0880133,
    0.0433131, 0.0113623, 0.8955953
);

void main() {
    vec4 color = texture2D(tex, v_coords);
    // It is multiplied by how opaque it is, and that is no brightness.
    vec3 own = clamp(color.rgb / max(color.a, 0.001), 0.0, 1.0);
    vec3 light = WIDER * pow(own, vec3(GAMMA)) * WHITE;
    gl_FragColor = vec4(pq(light) * color.a, color.a) * alpha;
}
