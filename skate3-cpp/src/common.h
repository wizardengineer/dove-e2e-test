#pragma once

#include "raylib.h"
#include "raymath.h"

#include <algorithm>
#include <cmath>
#include <string>
#include <vector>

// ---------------------------------------------------------------------------
// Shared conventions for every module of the game:
//   * units are metres and seconds, Y is up;
//   * heading is a yaw in radians where 0 faces +Z, increasing turns to the
//     left (matching raylib's rotation about +Y);
//   * the skater's `pos` is the point on the ground under the board.
// ---------------------------------------------------------------------------

constexpr float kGravity      = -30.0f; // m/s^2
constexpr float kParkHalf     = 45.0f;  // playable world is [-kParkHalf, kParkHalf]
constexpr float kSessionTime  = 120.0f; // two minute session
constexpr float kSkaterRadius = 0.35f;

inline float Clamp01(float v) { return v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v); }
inline float Clampf(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }
inline float Lerpf(float a, float b, float t) { return a + (b - a) * t; }

inline float WrapPi(float a) {
    while (a > PI) a -= 2.0f * PI;
    while (a < -PI) a += 2.0f * PI;
    return a;
}

// Everything main gathers from the keyboard/mouse for one simulation step.
struct SkaterInput {
    bool forward = false;      // W / Up   : push
    bool back = false;         // S / Down : brake / ride switch
    bool left = false;         // A / Left : carve left (balance left while grinding)
    bool right = false;        // D / Right: carve right (balance right while grinding)
    bool jumpHeld = false;     // Space    : crouch, release to ollie
    bool manualHeld = false;   // Shift    : manual
    bool grindHeld = false;    // Ctrl     : lock onto rails/ledges
    bool flickReleased = false;// a flick ended this frame
    Vector2 flick{0.0f, 0.0f}; // flick vector in screen pixels (x right, y down)
};

// A trick (or bail) reported by the skater and consumed by the scorer.
struct TrickEvent {
    const char* name = "";
    int points = 0;
    bool bail = false;
    // Grind and manual ticks only refresh the combo window, they do not count
    // as new tricks for the multiplier.
    bool continuesChain = false;
};
