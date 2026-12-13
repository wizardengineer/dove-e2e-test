#pragma once

#include "common.h"
#include "raylib.h"

#include <vector>

class Park;

// A straight grindable segment: handrail, ledge edge or bowl coping.
struct Rail {
    Vector3 a{};
    Vector3 b{};
};

// Third-person chase camera with mouse orbit and look-ahead.
class ChaseCamera {
public:
    void Init(Vector3 target, float heading);

    // target/heading/speed come from the skater; mouseLook is true while the
    // player drags the mouse for a flick trick. The camera lifts itself over
    // terrain that would otherwise come between it and the skater.
    void Update(float dt, Vector3 target, float heading, float speed, bool mouseLook,
                const Park& park);

    Camera3D Cam() const { return camera; }
    Vector3 Forward() const;
    void Shake(float amount);

private:
    Camera3D camera{};
    Vector3 focus{};
    float aimYaw = 0.0f;
    float orbit = 0.0f;
    float orbitTarget = 0.0f;
    float shake = 0.0f;
};

// The street plaza: flat ground, kickers, a quarter pipe, a funbox with ledges,
// handrails and a bowl. Every solid is queried analytically by the physics.
class Park {
public:
    void Init();

    // Terrain height and normal at world (x, z). Always true inside the park.
    bool GroundAt(float x, float z, float& outHeight, Vector3& outNormal) const;

    // Push a skater capsule centred on pos out of walls, ledges and the world
    // bounds. Returns the corrected position (y untouched).
    Vector3 Resolve(Vector3 pos) const;

    // Nearest grindable segment to pos within tolerance (metres). Returns its
    // index into Grindables(), or -1. outPoint is the closest point on the
    // segment, outDir its unit direction.
    int NearestGrind(Vector3 pos, float tolerance, Vector3& outPoint, Vector3& outDir) const;

    void Draw() const;

    Vector3 SpawnPoint() const { return Vector3{0.0f, 0.0f, 16.0f}; }

    const std::vector<Rail>& Grindables() const { return grindables; }

private:
    // A flat-topped solid: a standable plateau in the height field, vertical
    // faces for Resolve, and four grindable top edges.
    struct Solid {
        float x0 = 0.0f;
        float x1 = 0.0f;
        float z0 = 0.0f;
        float z1 = 0.0f;
        float top = 0.0f;
    };

    void AddRail(Vector3 a, Vector3 b);
    void AddSolid(float x0, float x1, float z0, float z1, float top);

    std::vector<Rail> grindables;
    std::vector<Solid> solids;
};
