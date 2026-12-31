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

// The curve PQ of SMPTE ST 2084, between what is written and the part of 10000 nits that it means.
const float M1 = 0.1593017578125;
const float M2 = 78.84375;
const float C1 = 0.8359375;
const float C2 = 18.8515625;
const float C3 = 18.6875;
// How bright white is that is not HDR, by ITU-R BT.2408, of these 10000 nits.
const float WHITE = 203.0 / 10000.0;
// The curve of usual screens.
const float GAMMA = 2.2;
