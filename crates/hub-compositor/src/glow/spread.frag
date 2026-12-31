#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

// How many pixels the texture has.
uniform vec2 size;

// How bright it is.
uniform float bright;

vec4 at(vec2 place) {
    vec2 half_of_one = 0.5 / size;
    return texture2D(tex, clamp(place / size, half_of_one, 1.0 - half_of_one));
}

// A cubic B-spline of 4x4 pixels, in four steps that the graphics card mixes: there are no edges
// between the pixels, however large they are.
void main() {
    vec2 place = v_coords * size - 0.5;
    vec2 pixel = floor(place);
    vec2 f = place - pixel;
    vec2 g = 1.0 - f;
    vec2 w0 = g * g * g / 6.0;
    vec2 w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
    vec2 w3 = f * f * f / 6.0;
    vec2 w2 = 1.0 - w0 - w1 - w3;
    vec2 first = w0 + w1;
    vec2 last = w2 + w3;
    vec2 before = pixel - 0.5 + w1 / first;
    vec2 after = pixel + 1.5 + w3 / last;
    vec4 all = first.y * (first.x * at(before) + last.x * at(vec2(after.x, before.y)))
        + last.y * (first.x * at(vec2(before.x, after.y)) + last.x * at(after));
    // Where the player shows nothing, beside a wide movie, is what is next to that.
    vec3 color = all.rgb / max(all.a, 0.01);
    // Dark colors that go over into each other would show steps. Without a sine: Mesa has none for the
    // large numbers there are in the corner of a screen, where it draws by the processor.
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5;
    gl_FragColor = vec4(color * bright + noise / 255.0, 1.0) * alpha;
}
