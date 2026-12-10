#pragma once

#include "common.h"
#include "park.h"
#include "raylib.h"

#include <vector>

enum class SkaterState { Grounded, Airborne, Grinding, Manual, Bailed };

// Public snapshot of the rider, read by the camera, the HUD and the scorer.
struct Skater {
    Vector3 pos{};          // ground point under the board
    Vector3 vel{};
    float heading = 0.0f;   // yaw radians, 0 = +Z
    float speed = 0.0f;     // m/s along heading

    SkaterState state = SkaterState::Grounded;
    float airTime = 0.0f;
    float crouch = 0.0f;    // 0..1
    float boardRoll = 0.0f; // kickflip rotation, radians
    float boardYaw = 0.0f;  // shove-it rotation, radians
    float boardPitch = 0.0f;
    float lean = 0.0f;      // visual carve lean, -1..1
    float balance = 0.0f;   // -1..1, manual / grind balance metre
    float grindTimer = 0.0f;
    int grindIndex = -1;
    float bailTimer = 0.0f;
    bool pushing = false;
    float pushCycle = 0.0f;
    Vector3 groundNormal{0.0f, 1.0f, 0.0f};
};

// The whole skateboard simulation: pushing, carving, ollies, flick tricks,
// grinds, manuals, landings and bails. Purely kinematic - it only talks to Park.
class SkaterSim {
public:
    void Reset(Vector3 pos, float heading);

    // Advance one frame. Events() is refilled with everything that happened.
    void Update(float dt, const SkaterInput& in, const Park& park);

    void Draw() const;

    const Skater& State() const { return sk; }
    const std::vector<TrickEvent>& Events() const { return events; }
    void ClearEvents() { events.clear(); }

private:
    static constexpr int kMaxFlicks = 4;

    // One board axis (roll = flip, yaw = shove-it). The angle eases to `target`
    // over `dur` seconds; a second flick on the same axis only pushes the target
    // further round, which is exactly what a stacked/double trick needs.
    struct Spin {
        float angle = 0.0f;
        float from = 0.0f;
        float target = 0.0f;
        float t = 1.0f;
        float dur = 0.35f;

        void Kick(float delta, float duration);
        void Advance(float dt);
        void Settle(float duration);
    };

    // A flick thrown in the air. It becomes a trick event only if the rotation
    // almost finishes and the landing is clean.
    struct AirFlick {
        const char* name = "";
        int points = 0;
        bool yawAxis = false;   // shove-it: track the yaw, otherwise the roll
        float startAngle = 0.0f;
        float delta = 0.0f;
    };

    void StepRide(float dt, const SkaterInput& in, const Park& park);
    void StepAir(float dt, const SkaterInput& in, const Park& park);
    void StepGrind(float dt, const SkaterInput& in, const Park& park);
    void StepBail(float dt, const Park& park);

    void Launch();
    void Land(const Park& park);
    bool StartGrind(int index, const Rail& rail, Vector3 point, Vector3 dir);
    void StartBail();
    void ThrowFlick(Vector2 flick);
    void AddFlick(const char* name, int points, bool yawAxis, float roll, float yaw);
    void ResolveFlicks();   // emits every flick that made it round, then clears
    void PushEvent(const char* name, int points, bool bail, bool continuesChain);

    Skater sk{};
    std::vector<TrickEvent> events;

    Spin rollSpin{};
    Spin yawSpin{};
    AirFlick flicks[kMaxFlicks]{};
    int flickCount = 0;

    Vector3 railDir{};
    float railTravel = 0.0f;   // metres along railDir from the rail's start
    float railSpeed = 0.0f;    // signed m/s along railDir
    float tickTimer = 0.0f;    // grind / manual score tick
    int tickCount = 0;

    bool jumpPrev = false;
    float bailSpinPitch = 0.0f;
    float bailSpinRoll = 0.0f;
    float shadowY = 0.0f;               // terrain under the skater, for the shadow
    Vector3 drawUp{0.0f, 1.0f, 0.0f};   // smoothed surface orientation for Draw()
};
