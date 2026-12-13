#pragma once

#include "raylib.h"
#include "raymath.h"

#include <cmath>
#include <cstdint>
#include <string>
#include <vector>

constexpr int SCREEN_WIDTH = 1440;
constexpr int SCREEN_HEIGHT = 810;

constexpr float EYE_HEIGHT = 1.63f;
constexpr float PLAYER_RADIUS = 0.34f;
constexpr float PLAYER_HEIGHT = 1.80f;
constexpr float WORLD_CEILING = 7.2f;

constexpr int ENEMY_COUNT = 7;
constexpr float WEAPON_RELOAD_TIME = 2.05f;
constexpr float WEAPON_FIRE_INTERVAL = 0.086f;

// ----------------------------------------------------------------------------
// Small vector helpers (Vector3 has no built-in operators in raylib)
// ----------------------------------------------------------------------------
inline Vector3 V3(float x, float y, float z) { return Vector3{x, y, z}; }

inline float Clampf(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }
inline float Lerpf(float a, float b, float t) { return a + (b - a) * t; }
inline float Signf(float v) { return v < 0.0f ? -1.0f : 1.0f; }

inline float LengthXZ(Vector3 v) { return std::sqrt(v.x * v.x + v.z * v.z); }
inline float DistanceXZ(Vector3 a, Vector3 b) { return LengthXZ(a - b); }

inline Vector3 NormalizeXZ(Vector3 v)
{
    float len = LengthXZ(v);
    if (len < 1e-5f) return Vector3{0, 0, 0};
    return Vector3{v.x / len, 0.0f, v.z / len};
}

inline Vector3 ForwardFromYawPitch(float yaw, float pitch)
{
    float cp = std::cos(pitch);
    return Vector3{std::sin(yaw) * cp, std::sin(pitch), -std::cos(yaw) * cp};
}

inline Vector3 RightFromYaw(float yaw) { return Vector3{std::cos(yaw), 0.0f, std::sin(yaw)}; }

inline float SmoothDamp(float current, float target, float speed, float dt)
{
    return Lerpf(current, target, 1.0f - std::exp(-speed * dt));
}

// ----------------------------------------------------------------------------
// World
// ----------------------------------------------------------------------------
struct RayHit
{
    bool hit = false;
    float dist = 0.0f;
    Vector3 point{0, 0, 0};
    Vector3 normal{0, 1, 0};
    int index = -1;
};

struct Level
{
    std::vector<BoundingBox> solids;
    std::vector<Vector3> patrolPoints;
    std::vector<Vector3> enemySpawns;
    std::vector<Vector3> lamps;
    Vector3 playerSpawn{0.0f, 0.0f, 19.0f};
    Model model{};
    bool loaded = false;

    void build();
    void unload();
    void draw() const;

    bool raycast(Vector3 origin, Vector3 dir, float maxDist, RayHit& out, bool includeFloor = true) const;
    bool blocked(Vector3 feet, float radius) const;
    void move(Vector3& feet, float radius, Vector3 delta) const;
};

// ----------------------------------------------------------------------------
// Entities
// ----------------------------------------------------------------------------
enum EnemyState
{
    ENEMY_PATROL = 0,
    ENEMY_ALERT,
    ENEMY_ATTACK,
    ENEMY_DEAD
};

struct Player
{
    Vector3 pos{0, 0, 19};   // feet
    Vector3 vel{0, 0, 0};
    float yaw = 0.0f;        // radians, 0 looks down -Z
    float pitch = 0.0f;
    float recoilPitch = 0.0f;
    float recoilYaw = 0.0f;
    float swayYaw = 0.0f;
    float swayPitch = 0.0f;
    float lean = 0.0f;
    float leanTarget = 0.0f;
    float bobPhase = 0.0f;
    float bob = 0.0f;
    float speedSmooth = 0.0f;
    float stepTimer = 0.0f;
    float breath = 0.0f;
    float regenAccum = 0.0f;

    int health = 100;
    float hurt = 0.0f;
    float healthDelay = 0.0f;
    float shake = 0.0f;
    bool alive = true;
    float deathTimer = 0.0f;
};

struct Weapon
{
    int mag = 30;
    int magSize = 30;
    int reserve = 150;

    float fireCooldown = 0.0f;
    float reloadTimer = 0.0f;
    bool reloading = false;
    float ads = 0.0f;        // 0 = hip, 1 = aim down sights
    float kick = 0.0f;       // viewmodel recoil offset
    float kickVel = 0.0f;
    float muzzleTimer = 0.0f;
    float muzzleRoll = 0.0f;
    float bloom = 0.0f;      // extra spread from firing
    float dryTimer = 0.0f;
    float swayX = 0.0f;
    float swayY = 0.0f;
    float bob = 0.0f;
    float flashSeed = 0.0f;
    int shotsFired = 0;
};

struct Enemy
{
    Vector3 pos{0, 0, 0};    // feet
    Vector3 vel{0, 0, 0};
    float yaw = 0.0f;
    float aimYaw = 0.0f;
    float aimPitch = 0.0f;
    float health = 100.0f;
    EnemyState state = ENEMY_PATROL;

    int patrolIndex = 0;
    float waitTimer = 0.0f;
    float alertTimer = 0.0f;
    float lostTimer = 0.0f;
    float fireTimer = 0.0f;
    int burstLeft = 0;
    float burstTimer = 0.0f;

    float walkPhase = 0.0f;
    float moveSpeed = 0.0f;
    float muzzleTimer = 0.0f;
    float hitFlash = 0.0f;
    float painTimer = 0.0f;
    float deathTime = 0.0f;
    float fallAngle = 0.0f;
    float fallDir = 1.0f;
    float aimBlend = 0.0f;
    float strafeDir = 1.0f;
    float strafeTimer = 0.0f;
    float repathTimer = 0.0f;
    bool alive = true;
    Vector3 lastKnown{0, 0, 0};
};

struct Particle
{
    Vector3 pos{0, 0, 0};
    Vector3 vel{0, 0, 0};
    float life = 0.0f;
    float maxLife = 1.0f;
    float size = 0.05f;
    float gravity = 0.0f;
    float drag = 0.0f;
    Color color{255, 255, 255, 255};
    int kind = 0; // 0 spark, 1 blood, 2 shell, 3 smoke
};

struct Tracer
{
    Vector3 a{0, 0, 0};
    Vector3 b{0, 0, 0};
    float life = 0.0f;
    float maxLife = 0.07f;
    Color color{255, 230, 170, 220};
    float width = 0.012f;
};

struct Decal
{
    Vector3 pos{0, 0, 0};
    Vector3 normal{0, 1, 0};
    float size = 0.08f;
    float life = 40.0f;
    Color color{18, 18, 17, 255};
};

struct DamageMark
{
    float angle = 0.0f; // relative to view, radians
    float life = 0.0f;
    bool kill = false;
};

// ----------------------------------------------------------------------------
// Game
// ----------------------------------------------------------------------------
struct Game
{
    Level level;
    Player player;
    Weapon weapon;
    std::vector<Enemy> enemies;
    std::vector<Particle> particles;
    std::vector<Tracer> tracers;
    std::vector<Decal> decals;
    std::vector<DamageMark> damageMarks;

    Camera3D camera{};
    Model cube{};
    Texture2D glowTex{};
    Texture2D flashTex{};

    float time = 0.0f;
    float elapsed = 0.0f;
    float startFade = 1.0f;
    float introTimer = 9.0f;
    float screenFlash = 0.0f;
    float shake = 0.0f;
    float hitMarker = 0.0f;
    bool lastKill = false;
    float killFeed = 0.0f;
    float fovKick = 0.0f;
    float slowmo = 0.0f;
    float damageDir = 0.0f;
    float damageDirTimer = 0.0f;

    int kills = 0;
    int shotsHit = 0;
    int hostilesLeft = ENEMY_COUNT;
    bool gameOver = false;
    bool victory = false;
    float endTimer = 0.0f;
    bool paused = false;
    bool mouseCaptured = true;
    bool showFps = false;

    int frames = 0;
};

// ----------------------------------------------------------------------------
// Functions
// ----------------------------------------------------------------------------
void GameInit(Game& g);
void GameReset(Game& g);
void GameUpdate(Game& g, float dt);
void GameDraw3D(Game& g);

void UpdatePlayer(Game& g, float dt);
void UpdateWeapon(Game& g, float dt);
void FireWeapon(Game& g);
void DrawWeapon(Game& g);
void UpdateCameraRig(Game& g, float dt);

void UpdateEnemies(Game& g, float dt);
void DrawEnemies(Game& g);

void DrawEffects(Game& g);
void DrawDustMotes(Game& g);

void DamagePlayer(Game& g, int amount, Vector3 fromPos);
void DamageEnemy(Game& g, int index, int amount, bool headshot, Vector3 dir);
bool RaycastEnemy(const Game& g, Vector3 origin, Vector3 dir, float maxDist, int& enemyIndex, bool& headshot,
                  float& dist, Vector3& point);

void SpawnParticle(Game& g, Vector3 pos, Vector3 vel, float life, float size, Color color, float gravity,
                   float drag, int kind);
void SpawnSparks(Game& g, Vector3 pos, Vector3 normal, Color color, int count, float power);
void SpawnBlood(Game& g, Vector3 pos, Vector3 dir, int count);
void AddTracer(Game& g, Vector3 a, Vector3 b, Color color, float width = 0.012f);
void AddDecal(Game& g, Vector3 pos, Vector3 normal, Color color);

Matrix MakeTransform(Vector3 pos, Vector3 anglesDeg, Vector3 scale);
void DrawCubeTinted(Game& g, Matrix transform, Color tint);
Model MakeShadedCube();
Texture2D MakeRadialTexture(int size, Color center, Color edge);
Texture2D MakeFlashTexture(int size);
