#include "game.h"
#include "postfx.h"
#include "audio.h"
#include "rlgl.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>

namespace
{
constexpr float kPi = 3.14159265358979f;

float Random01()
{
    return (float)GetRandomValue(0, 10000) * 0.0001f;
}

Vector3 Normalize(Vector3 v)
{
    float len = std::sqrtf(v.x * v.x + v.y * v.y + v.z * v.z);
    if (len < 1e-6f) return Vector3{0, 0, 0};
    return v / len;
}

Matrix BasisMatrix(Vector3 right, Vector3 up, Vector3 forward, Vector3 origin)
{
    Matrix m = {0};
    m.m0 = right.x;
    m.m1 = right.y;
    m.m2 = right.z;
    m.m4 = up.x;
    m.m5 = up.y;
    m.m6 = up.z;
    m.m8 = -forward.x;
    m.m9 = -forward.y;
    m.m10 = -forward.z;
    m.m12 = origin.x;
    m.m13 = origin.y;
    m.m14 = origin.z;
    m.m15 = 1.0f;
    return m;
}

struct WeaponRig
{
    Matrix base{};
    Vector3 muzzle{};
    Vector3 origin{};
    Vector3 forward{};
    Vector3 right{};
    Vector3 up{};
    float ads = 0.0f;
};

WeaponRig BuildWeaponRig(const Game& g)
{
    const Player& p = g.player;
    const Weapon& w = g.weapon;

    Vector3 forward = Normalize(g.camera.target - g.camera.position);
    Vector3 right = Normalize(Vector3{forward.y * g.camera.up.z - forward.z * g.camera.up.y,
                                       forward.z * g.camera.up.x - forward.x * g.camera.up.z,
                                       forward.x * g.camera.up.y - forward.y * g.camera.up.x});
    Vector3 up = Normalize(Vector3{right.y * forward.z - right.z * forward.y,
                                   right.z * forward.x - right.x * forward.z,
                                   right.x * forward.y - right.y * forward.x});

    float ads = w.ads;
    float reloadLift = 0.0f;
    if (w.reloading)
    {
        float progress = Clampf(1.0f - w.reloadTimer / WEAPON_RELOAD_TIME, 0.0f, 1.0f);
        reloadLift = std::sinf(progress * kPi);
    }

    float speedFactor = Clampf(p.speedSmooth / 4.6f, 0.0f, 1.3f);
    float bobX = std::cosf(p.bobPhase) * 0.014f * speedFactor;
    float bobY = std::sinf(p.bobPhase * 2.0f) * 0.010f * speedFactor;

    Vector3 origin = g.camera.position;
    origin += forward * 0.31f;
    origin += right * (0.175f * (1.0f - ads * 0.94f) + p.lean * 0.02f);
    origin -= up * (0.148f - ads * 0.018f);
    origin += right * (w.swayX + bobX);
    origin += up * (w.swayY + bobY);
    origin -= forward * (w.kick * 0.055f + reloadLift * 0.07f);
    origin -= up * (reloadLift * 0.17f);

    Matrix basis = BasisMatrix(right, up, forward, origin);
    Matrix orientation = MatrixRotateZ(0.028f + p.lean * 0.05f + reloadLift * 0.6f);
    orientation = MatrixMultiply(orientation, MatrixRotateX(-0.015f + w.kick * 0.075f - reloadLift * 0.3f));
    Matrix base = MatrixMultiply(basis, orientation);

    Vector3 muzzle = Vector3Transform(Vector3{0.0f, 0.015f, -0.88f}, base);

    WeaponRig rig;
    rig.base = base;
    rig.muzzle = muzzle;
    rig.origin = origin;
    rig.forward = forward;
    rig.right = right;
    rig.up = up;
    rig.ads = ads;
    return rig;
}

bool RayAABB(Vector3 origin, Vector3 dir, Vector3 mn, Vector3 mx, float maxDist, float& tHit)
{
    float tmin = 0.0f;
    float tmax = maxDist;
    for (int axis = 0; axis < 3; axis++)
    {
        float o = axis == 0 ? origin.x : (axis == 1 ? origin.y : origin.z);
        float d = axis == 0 ? dir.x : (axis == 1 ? dir.y : dir.z);
        float lo = axis == 0 ? mn.x : (axis == 1 ? mn.y : mn.z);
        float hi = axis == 0 ? mx.x : (axis == 1 ? mx.y : mx.z);

        if (std::fabsf(d) < 1e-7f)
        {
            if (o < lo || o > hi) return false;
            continue;
        }
        float t1 = (lo - o) / d;
        float t2 = (hi - o) / d;
        if (t1 > t2) std::swap(t1, t2);
        if (t1 > tmin) tmin = t1;
        if (t2 < tmax) tmax = t2;
        if (tmin > tmax) return false;
    }
    tHit = tmin;
    return tmin <= maxDist;
}

bool RaySphere(Vector3 origin, Vector3 dir, Vector3 center, float radius, float maxDist, float& tHit)
{
    Vector3 oc = origin - center;
    float b = oc.x * dir.x + oc.y * dir.y + oc.z * dir.z;
    float c = oc.x * oc.x + oc.y * oc.y + oc.z * oc.z - radius * radius;
    float disc = b * b - c;
    if (disc < 0.0f) return false;
    float sq = std::sqrtf(disc);
    float t = -b - sq;
    if (t < 0.0f) t = -b + sq;
    if (t < 0.0f || t > maxDist) return false;
    tHit = t;
    return true;
}

void UpdateEffects(Game& g, float dt)
{
    for (Particle& p : g.particles)
    {
        p.life -= dt;
        if (p.life <= 0.0f) continue;
        p.vel.y -= p.gravity * dt;
        float dragFactor = std::fmaxf(0.0f, 1.0f - p.drag * dt);
        p.vel = p.vel * dragFactor;
        p.pos += p.vel * dt;
        if (p.pos.y < 0.015f && p.kind != 3)
        {
            p.pos.y = 0.015f;
            if (p.kind == 2)
            {
                p.vel.y = std::fabsf(p.vel.y) * 0.35f;
                p.vel.x *= 0.6f;
                p.vel.z *= 0.6f;
            }
            else
            {
                p.vel = Vector3{0, 0, 0};
            }
        }
    }
    g.particles.erase(std::remove_if(g.particles.begin(), g.particles.end(),
                                     [](const Particle& p) { return p.life <= 0.0f; }),
                      g.particles.end());

    for (Tracer& t : g.tracers) t.life -= dt;
    g.tracers.erase(std::remove_if(g.tracers.begin(), g.tracers.end(),
                                   [](const Tracer& t) { return t.life <= 0.0f; }),
                    g.tracers.end());

    for (Decal& d : g.decals) d.life -= dt;
    g.decals.erase(std::remove_if(g.decals.begin(), g.decals.end(),
                                  [](const Decal& d) { return d.life <= 0.0f; }),
                   g.decals.end());

    for (DamageMark& mark : g.damageMarks) mark.life -= dt;
    g.damageMarks.erase(std::remove_if(g.damageMarks.begin(), g.damageMarks.end(),
                                       [](const DamageMark& m) { return m.life <= 0.0f; }),
                        g.damageMarks.end());
}

void StartReload(Game& g)
{
    Weapon& w = g.weapon;
    if (w.reloading || w.mag >= w.magSize || w.reserve <= 0) return;
    w.reloading = true;
    w.reloadTimer = WEAPON_RELOAD_TIME;
    w.bloom = 0.0f;
    Sfx::ReloadOut();
}

void AlertEnemiesFromShot(Game& g)
{
    for (Enemy& enemy : g.enemies)
    {
        if (!enemy.alive) continue;
        float dist = DistanceXZ(enemy.pos, g.player.pos);
        if (dist > 34.0f) continue;

        Vector3 eye = enemy.pos + Vector3{0.0f, 1.48f, 0.0f};
        Vector3 target = g.player.pos + Vector3{0.0f, 1.5f, 0.0f};
        RayHit hit;
        bool blocked = g.level.raycast(eye, Normalize(target - eye), dist, hit, false);
        bool clear = !blocked || hit.dist > dist - 0.4f;

        if (clear || dist < 12.0f)
        {
            if (enemy.state == ENEMY_PATROL) enemy.state = ENEMY_ALERT;
            enemy.lastKnown = g.player.pos;
            enemy.alertTimer = 6.0f;
            enemy.fireTimer = std::fminf(enemy.fireTimer, 0.8f);
        }
    }
}

void DrawDecalQuad(const Decal& decal)
{
    Vector3 normal = decal.normal;
    Vector3 helper = std::fabsf(normal.y) > 0.9f ? Vector3{0, 0, 1} : Vector3{0, 1, 0};
    Vector3 tangent = Normalize(Vector3{helper.y * normal.z - helper.z * normal.y,
                                        helper.z * normal.x - helper.x * normal.z,
                                        helper.x * normal.y - helper.y * normal.x});
    if (LengthXZ(tangent) < 0.001f && std::fabsf(tangent.y) < 0.001f) tangent = Vector3{1, 0, 0};
    Vector3 bitangent = Normalize(Vector3{normal.y * tangent.z - normal.z * tangent.y,
                                          normal.z * tangent.x - normal.x * tangent.z,
                                          normal.x * tangent.y - normal.y * tangent.x});

    float s = decal.size;
    Vector3 p = decal.pos + normal * 0.008f;
    Vector3 a = p - tangent * s - bitangent * s;
    Vector3 b = p + tangent * s - bitangent * s;
    Vector3 c = p + tangent * s + bitangent * s;
    Vector3 d = p - tangent * s + bitangent * s;

    float alpha = Clampf(decal.life / 5.0f, 0.0f, 1.0f);
    Color color = decal.color;
    color.a = (unsigned char)(color.a * alpha * 0.85f);
    DrawTriangle3D(a, b, c, color);
    DrawTriangle3D(a, c, d, color);
}

Texture2D MakeStarFlashTexture(int size)
{
    Image image = GenImageColor(size, size, BLANK);
    for (int y = 0; y < size; y++)
    {
        for (int x = 0; x < size; x++)
        {
            float nx = ((float)x + 0.5f) / size * 2.0f - 1.0f;
            float ny = ((float)y + 0.5f) / size * 2.0f - 1.0f;
            float r = std::sqrtf(nx * nx + ny * ny);
            float angle = std::atan2f(ny, nx);
            float core = std::powf(Clampf(1.0f - r, 0.0f, 1.0f), 2.6f);
            float spikes = std::powf(Clampf(1.0f - r, 0.0f, 1.0f), 0.55f) *
                           std::powf(std::fabsf(std::cosf(angle * 2.5f)), 10.0f) * 1.8f;
            float value = Clampf(core + spikes, 0.0f, 1.0f);
            ImageDrawPixel(&image, x, y, Color{255, 245, 220, (unsigned char)(value * 255.0f)});
        }
    }
    Texture2D texture = LoadTextureFromImage(image);
    UnloadImage(image);
    SetTextureFilter(texture, TEXTURE_FILTER_BILINEAR);
    return texture;
}

} // namespace

Matrix MakeTransform(Vector3 pos, Vector3 anglesDeg, Vector3 scale)
{
    Matrix m = MatrixTranslate(pos.x, pos.y, pos.z);
    m = MatrixMultiply(m, MatrixRotateXYZ(Vector3{anglesDeg.x * DEG2RAD, anglesDeg.y * DEG2RAD, anglesDeg.z * DEG2RAD}));
    m = MatrixMultiply(m, MatrixScale(scale.x, scale.y, scale.z));
    return m;
}

void DrawCubeTinted(Game& g, Matrix transform, Color tint)
{
    g.cube.materials[0].maps[MATERIAL_MAP_DIFFUSE].color = tint;
    DrawMesh(g.cube.meshes[0], g.cube.materials[0], transform);
}

Model MakeShadedCube()
{
    struct Face
    {
        Vector3 a, b, c, d;
        Vector3 normal;
        unsigned char shade;
    };

    Vector3 p000{-0.5f, -0.5f, -0.5f};
    Vector3 p100{0.5f, -0.5f, -0.5f};
    Vector3 p110{0.5f, 0.5f, -0.5f};
    Vector3 p010{-0.5f, 0.5f, -0.5f};
    Vector3 p001{-0.5f, -0.5f, 0.5f};
    Vector3 p101{0.5f, -0.5f, 0.5f};
    Vector3 p111{0.5f, 0.5f, 0.5f};
    Vector3 p011{-0.5f, 0.5f, 0.5f};

    const Face faces[6] = {
        {p000, p010, p110, p100, Vector3{0, 0, -1}, 135},
        {p001, p101, p111, p011, Vector3{0, 0, 1}, 205},
        {p000, p001, p011, p010, Vector3{-1, 0, 0}, 150},
        {p100, p110, p111, p101, Vector3{1, 0, 0}, 185},
        {p010, p011, p111, p110, Vector3{0, 1, 0}, 255},
        {p000, p100, p101, p001, Vector3{0, -1, 0}, 95},
    };

    Mesh mesh{};
    mesh.vertexCount = 24;
    mesh.triangleCount = 12;
    mesh.vertices = (float*)MemAlloc(24 * 3 * sizeof(float));
    mesh.normals = (float*)MemAlloc(24 * 3 * sizeof(float));
    mesh.texcoords = (float*)MemAlloc(24 * 2 * sizeof(float));
    mesh.colors = (unsigned char*)MemAlloc(24 * 4 * sizeof(unsigned char));
    mesh.indices = (unsigned short*)MemAlloc(36 * sizeof(unsigned short));

    int vi = 0;
    int ii = 0;
    for (const Face& face : faces)
    {
        const Vector3 corners[4] = {face.a, face.b, face.c, face.d};
        unsigned short base = (unsigned short)vi;
        for (int i = 0; i < 4; i++)
        {
            mesh.vertices[vi * 3 + 0] = corners[i].x;
            mesh.vertices[vi * 3 + 1] = corners[i].y;
            mesh.vertices[vi * 3 + 2] = corners[i].z;
            mesh.normals[vi * 3 + 0] = face.normal.x;
            mesh.normals[vi * 3 + 1] = face.normal.y;
            mesh.normals[vi * 3 + 2] = face.normal.z;
            mesh.texcoords[vi * 2 + 0] = 0.0f;
            mesh.texcoords[vi * 2 + 1] = 0.0f;
            mesh.colors[vi * 4 + 0] = face.shade;
            mesh.colors[vi * 4 + 1] = face.shade;
            mesh.colors[vi * 4 + 2] = face.shade;
            mesh.colors[vi * 4 + 3] = 255;
            vi++;
        }
        mesh.indices[ii++] = base + 0;
        mesh.indices[ii++] = base + 1;
        mesh.indices[ii++] = base + 2;
        mesh.indices[ii++] = base + 0;
        mesh.indices[ii++] = base + 2;
        mesh.indices[ii++] = base + 3;
    }

    UploadMesh(&mesh, false);
    Model model = LoadModelFromMesh(mesh);
    model.materials[0].maps[MATERIAL_MAP_DIFFUSE].color = WHITE;
    return model;
}

Texture2D MakeRadialTexture(int size, Color center, Color edge)
{
    Image image = GenImageColor(size, size, BLANK);
    for (int y = 0; y < size; y++)
    {
        for (int x = 0; x < size; x++)
        {
            float nx = ((float)x + 0.5f) / size * 2.0f - 1.0f;
            float ny = ((float)y + 0.5f) / size * 2.0f - 1.0f;
            float r = std::sqrtf(nx * nx + ny * ny);
            float t = std::powf(Clampf(r, 0.0f, 1.0f), 1.6f);
            Color c;
            c.r = (unsigned char)Lerpf((float)center.r, (float)edge.r, t);
            c.g = (unsigned char)Lerpf((float)center.g, (float)edge.g, t);
            c.b = (unsigned char)Lerpf((float)center.b, (float)edge.b, t);
            c.a = (unsigned char)Lerpf((float)center.a, (float)edge.a, t);
            ImageDrawPixel(&image, x, y, c);
        }
    }
    Texture2D texture = LoadTextureFromImage(image);
    UnloadImage(image);
    SetTextureFilter(texture, TEXTURE_FILTER_BILINEAR);
    return texture;
}

Texture2D MakeFlashTexture(int size)
{
    return MakeStarFlashTexture(size);
}

void SpawnParticle(Game& g, Vector3 pos, Vector3 vel, float life, float size, Color color, float gravity,
                   float drag, int kind)
{
    if (g.particles.size() > 1100) return;
    Particle p;
    p.pos = pos;
    p.vel = vel;
    p.life = life;
    p.maxLife = life;
    p.size = size;
    p.color = color;
    p.gravity = gravity;
    p.drag = drag;
    p.kind = kind;
    g.particles.push_back(p);
}

void SpawnSparks(Game& g, Vector3 pos, Vector3 normal, Color color, int count, float power)
{
    for (int i = 0; i < count; i++)
    {
        Vector3 dir{Random01() * 2.0f - 1.0f, Random01() * 2.0f - 1.0f, Random01() * 2.0f - 1.0f};
        dir = Normalize(dir + normal * 0.9f);
        float speed = (1.2f + Random01() * 3.8f) * power;
        Color c = color;
        c.a = 200;
        SpawnParticle(g, pos + normal * 0.02f, dir * speed, 0.22f + Random01() * 0.45f,
                      0.012f + Random01() * 0.022f, c, 9.0f, 0.8f, 0);
    }
}

void SpawnBlood(Game& g, Vector3 pos, Vector3 dir, int count)
{
    for (int i = 0; i < count; i++)
    {
        Vector3 jitter{Random01() * 2.0f - 1.0f, Random01() * 2.0f - 1.0f, Random01() * 2.0f - 1.0f};
        Vector3 d = Normalize(jitter + dir * 0.4f);
        float speed = 0.5f + Random01() * 2.2f;
        Color c{(unsigned char)(92 + GetRandomValue(0, 40)), 12, 10, 220};
        SpawnParticle(g, pos, d * speed, 0.35f + Random01() * 0.5f, 0.018f + Random01() * 0.035f, c, 6.0f, 1.6f,
                      1);
    }
}

void AddTracer(Game& g, Vector3 a, Vector3 b, Color color, float width)
{
    if (g.tracers.size() > 140) g.tracers.erase(g.tracers.begin());
    Tracer t;
    t.a = a;
    t.b = b;
    t.life = 0.075f;
    t.maxLife = 0.075f;
    t.color = color;
    t.width = width;
    g.tracers.push_back(t);
}

void AddDecal(Game& g, Vector3 pos, Vector3 normal, Color color)
{
    if (g.decals.size() > 110) g.decals.erase(g.decals.begin());
    Decal d;
    d.pos = pos;
    d.normal = normal;
    d.size = 0.045f + Random01() * 0.035f;
    d.life = 35.0f;
    d.color = color;
    g.decals.push_back(d);
}

void DamagePlayer(Game& g, int amount, Vector3 fromPos)
{
    Player& p = g.player;
    if (!p.alive || g.gameOver) return;

    p.health = std::max(0, p.health - amount);
    p.healthDelay = 0.0f;
    p.regenAccum = 0.0f;
    p.hurt = 1.0f;
    g.shake = Clampf(g.shake + 0.35f, 0.0f, 1.2f);
    g.damageDirTimer = 1.3f;

    Vector3 toEnemy = NormalizeXZ(fromPos - p.pos);
    Vector3 forward{std::sinf(p.yaw), 0.0f, -std::cosf(p.yaw)};
    Vector3 right{std::cosf(p.yaw), 0.0f, std::sinf(p.yaw)};
    DamageMark mark;
    mark.angle = std::atan2f(toEnemy.x * right.x + toEnemy.z * right.z,
                             toEnemy.x * forward.x + toEnemy.z * forward.z);
    mark.life = 1.2f;
    g.damageMarks.push_back(mark);

    Sfx::PlayerHurt();

    if (p.health <= 0)
    {
        p.alive = false;
        g.gameOver = true;
        g.endTimer = 0.0f;
        Sfx::PlayerDeath();
    }
}

void DamageEnemy(Game& g, int index, int amount, bool headshot, Vector3 dir)
{
    if (index < 0 || index >= (int)g.enemies.size()) return;
    Enemy& enemy = g.enemies[index];
    if (!enemy.alive) return;

    enemy.health -= (float)amount;
    enemy.hitFlash = 1.0f;
    enemy.painTimer = 0.35f;
    enemy.lastKnown = g.player.pos;

    if (enemy.health <= 0.0f)
    {
        enemy.alive = false;
        enemy.health = 0.0f;
        enemy.state = ENEMY_DEAD;
        enemy.deathTime = 0.0f;
        enemy.fallAngle = 0.0f;
        enemy.fallDir = Random01() < 0.5f ? -1.0f : 1.0f;
        enemy.moveSpeed = 0.0f;
        g.kills++;
        g.hostilesLeft = std::max(0, g.hostilesLeft - 1);
        g.hitMarker = 0.45f;
        g.lastKill = true;
        g.killFeed = 2.2f;
        Sfx::EnemyDown(enemy.pos);
        Sfx::HitMarker(true);
        SpawnBlood(g, enemy.pos + Vector3{0.0f, 1.25f, 0.0f}, dir, 16);
        if (g.hostilesLeft <= 0)
        {
            g.victory = true;
            g.endTimer = 0.0f;
        }
    }
    else
    {
        enemy.state = ENEMY_ATTACK;
        enemy.lostTimer = 0.0f;
        enemy.fireTimer = std::fminf(enemy.fireTimer, 0.4f);
        g.hitMarker = 0.3f;
        g.lastKill = false;
        Sfx::HitMarker(false);
    }

    (void)headshot;
}

bool RaycastEnemy(const Game& g, Vector3 origin, Vector3 dir, float maxDist, int& enemyIndex, bool& headshot,
                  float& dist, Vector3& point)
{
    float best = maxDist;
    int bestIndex = -1;
    bool bestHead = false;

    for (int i = 0; i < (int)g.enemies.size(); i++)
    {
        const Enemy& enemy = g.enemies[i];
        if (!enemy.alive) continue;

        Vector3 bodyMin{enemy.pos.x - 0.30f, enemy.pos.y + 0.18f, enemy.pos.z - 0.26f};
        Vector3 bodyMax{enemy.pos.x + 0.30f, enemy.pos.y + 1.62f, enemy.pos.z + 0.26f};
        Vector3 headCenter{enemy.pos.x, enemy.pos.y + 1.72f, enemy.pos.z};

        float tBody = 0.0f;
        float tHead = 0.0f;
        bool bodyHit = RayAABB(origin, dir, bodyMin, bodyMax, best, tBody);
        bool headHit = RaySphere(origin, dir, headCenter, 0.18f, best, tHead);

        if (bodyHit && tBody < best)
        {
            best = tBody;
            bestIndex = i;
            bestHead = false;
        }
        if (headHit && tHead < best + 0.001f)
        {
            best = tHead;
            bestIndex = i;
            bestHead = true;
        }
    }

    if (bestIndex < 0) return false;
    enemyIndex = bestIndex;
    headshot = bestHead;
    dist = best;
    point = origin + dir * best;
    return true;
}

void FireWeapon(Game& g)
{
    Weapon& w = g.weapon;
    Player& p = g.player;
    if (!p.alive || g.gameOver || g.victory) return;
    if (w.mag <= 0 || w.reloading || w.fireCooldown > 0.0f) return;

    w.mag--;
    w.shotsFired++;
    w.fireCooldown = WEAPON_FIRE_INTERVAL;
    w.muzzleTimer = 0.05f;
    w.muzzleRoll = Random01() * 6.283f;
    w.bloom = Clampf(w.bloom + 0.0027f, 0.0f, 0.024f);
    w.kick = Clampf(w.kick + 0.85f, 0.0f, 1.8f);

    g.screenFlash = std::fmaxf(g.screenFlash, 0.55f);
    g.shake = Clampf(g.shake + 0.08f, 0.0f, 0.6f);

    p.recoilPitch += (0.0105f + Random01() * 0.0045f) * (1.0f - 0.25f * w.ads);
    p.recoilYaw += (Random01() - 0.5f) * 0.008f * (1.0f - 0.3f * w.ads);

    Vector3 forward = ForwardFromYawPitch(p.yaw + p.recoilYaw + p.swayYaw, p.pitch + p.recoilPitch + p.swayPitch);
    Vector3 right = Normalize(Vector3{std::cosf(p.yaw), 0.0f, std::sinf(p.yaw)});
    Vector3 up = Normalize(Vector3{right.y * forward.z - right.z * forward.y,
                                   right.z * forward.x - right.x * forward.z,
                                   right.x * forward.y - right.y * forward.x});

    float spread = Lerpf(0.017f, 0.0045f, w.ads) + p.speedSmooth * 0.0021f + w.bloom;
    float angle = Random01() * 2.0f * kPi;
    float radius = std::sqrtf(Random01()) * spread;
    Vector3 dir = Normalize(forward + right * (std::cosf(angle) * radius) + up * (std::sinf(angle) * radius));

    Vector3 origin = g.camera.position;
    RayHit wall;
    bool wallHit = g.level.raycast(origin, dir, 120.0f, wall, true);
    float wallDist = wallHit ? wall.dist : 120.0f;

    int enemyIndex = -1;
    bool headshot = false;
    float enemyDist = 0.0f;
    Vector3 hitPoint{0, 0, 0};
    bool enemyHit = RaycastEnemy(g, origin, dir, wallDist, enemyIndex, headshot, enemyDist, hitPoint);

    Vector3 endPoint;
    if (enemyHit)
    {
        endPoint = hitPoint;
        g.shotsHit++;
        SpawnBlood(g, hitPoint, dir, 10);
        DamageEnemy(g, enemyIndex, headshot ? 100 : 34, headshot, dir);
        Sfx::ImpactFlesh(hitPoint);
    }
    else if (wallHit)
    {
        endPoint = wall.point;
        Color sparkColor = wall.normal.y > 0.5f ? Color{170, 158, 136, 255} : Color{238, 198, 120, 255};
        SpawnSparks(g, wall.point, wall.normal, sparkColor, 9, 1.0f);
        AddDecal(g, wall.point + wall.normal * 0.012f, wall.normal, Color{16, 16, 15, 255});
        Sfx::ImpactWall(wall.point);
    }
    else
    {
        endPoint = origin + dir * 60.0f;
    }

    WeaponRig rig = BuildWeaponRig(g);
    AddTracer(g, rig.muzzle, endPoint, Color{255, 236, 186, 225}, 0.013f);

    for (int i = 0; i < 3; i++)
    {
        Vector3 smokeVel = rig.forward * (0.5f + Random01() * 0.4f) + rig.up * (0.3f * Random01()) +
                           rig.right * ((Random01() - 0.5f) * 0.4f);
        SpawnParticle(g, rig.muzzle, smokeVel, 0.35f + Random01() * 0.3f, 0.06f + Random01() * 0.05f,
                      Color{170, 172, 164, 45}, 0.4f, 2.0f, 3);
    }

    Sfx::RifleShot();
    AlertEnemiesFromShot(g);
}

void UpdateWeapon(Game& g, float dt)
{
    Weapon& w = g.weapon;
    Player& p = g.player;

    w.fireCooldown = std::fmaxf(0.0f, w.fireCooldown - dt);
    w.muzzleTimer = std::fmaxf(0.0f, w.muzzleTimer - dt);
    w.dryTimer = std::fmaxf(0.0f, w.dryTimer - dt);
    w.bloom = std::fmaxf(0.0f, w.bloom - dt * 0.075f);
    w.kick = SmoothDamp(w.kick, 0.0f, 15.0f, dt);

    float adsTarget = (!g.gameOver && !g.victory && IsMouseButtonDown(MOUSE_BUTTON_RIGHT)) ? 1.0f : 0.0f;
    w.ads = SmoothDamp(w.ads, adsTarget, 11.0f, dt);

    Vector2 mouseDelta = GetMouseDelta();
    w.swayX = Clampf(SmoothDamp(w.swayX, -mouseDelta.x * 0.0016f, 7.0f, dt), -0.035f, 0.035f);
    w.swayY = Clampf(SmoothDamp(w.swayY, mouseDelta.y * 0.0012f, 7.0f, dt), -0.035f, 0.035f);

    if (w.reloading)
    {
        w.reloadTimer -= dt;
        if (w.reloadTimer <= 0.0f)
        {
            int needed = w.magSize - w.mag;
            int take = std::min(needed, w.reserve);
            w.mag += take;
            w.reserve -= take;
            w.reloading = false;
            w.reloadTimer = 0.0f;
            Sfx::ReloadIn();
        }
        return;
    }

    if (!p.alive || g.gameOver || g.victory) return;

    if (IsKeyPressed(KEY_R))
    {
        StartReload(g);
        return;
    }

    if (IsMouseButtonDown(MOUSE_BUTTON_LEFT) && w.fireCooldown <= 0.0f)
    {
        if (w.mag > 0)
        {
            FireWeapon(g);
        }
        else if (IsMouseButtonPressed(MOUSE_BUTTON_LEFT) && w.dryTimer <= 0.0f)
        {
            Sfx::DryFire();
            w.dryTimer = 0.35f;
            if (w.reserve > 0) StartReload(g);
        }
    }
}

void UpdatePlayer(Game& g, float dt)
{
    Player& p = g.player;
    Weapon& w = g.weapon;
    if (!p.alive) return;

    Vector2 mouseDelta = GetMouseDelta();
    float sensitivity = 0.0022f * (1.0f - 0.30f * w.ads);
    p.yaw += mouseDelta.x * sensitivity;
    p.pitch = Clampf(p.pitch - mouseDelta.y * sensitivity, -1.30f, 1.30f);

    p.recoilPitch = SmoothDamp(p.recoilPitch, 0.0f, 9.0f, dt);
    p.recoilYaw = SmoothDamp(p.recoilYaw, 0.0f, 9.0f, dt);
    p.swayYaw = Clampf(SmoothDamp(p.swayYaw, -mouseDelta.x * 0.00095f, 7.0f, dt), -0.04f, 0.04f);
    p.swayPitch = Clampf(SmoothDamp(p.swayPitch, mouseDelta.y * 0.00075f, 7.0f, dt), -0.04f, 0.04f);

    Vector3 forward{std::sinf(p.yaw), 0.0f, -std::cosf(p.yaw)};
    Vector3 right{std::cosf(p.yaw), 0.0f, std::sinf(p.yaw)};

    Vector3 wish{0, 0, 0};
    if (IsKeyDown(KEY_W)) wish += forward;
    if (IsKeyDown(KEY_S)) wish -= forward;
    if (IsKeyDown(KEY_D)) wish += right;
    if (IsKeyDown(KEY_A)) wish -= right;
    wish = NormalizeXZ(wish);

    bool sprinting = IsKeyDown(KEY_LEFT_SHIFT) && LengthXZ(wish) > 0.1f;
    float speed = 4.5f;
    if (sprinting) speed *= 1.42f;
    if (w.ads > 0.5f) speed *= 0.62f;
    if (std::fabsf(p.lean) > 0.5f) speed *= 0.82f;

    Vector3 targetVelocity = wish * speed;
    float accel = LengthXZ(wish) > 0.01f ? 13.0f : 9.0f;
    p.vel.x = SmoothDamp(p.vel.x, targetVelocity.x, accel, dt);
    p.vel.z = SmoothDamp(p.vel.z, targetVelocity.z, accel, dt);

    Vector3 before = p.pos;
    g.level.move(p.pos, PLAYER_RADIUS, Vector3{p.vel.x * dt, 0.0f, p.vel.z * dt});
    if (std::fabsf(p.pos.x - before.x) < 1e-5f) p.vel.x = 0.0f;
    if (std::fabsf(p.pos.z - before.z) < 1e-5f) p.vel.z = 0.0f;

    float horizontalSpeed = LengthXZ(p.vel);
    p.speedSmooth = SmoothDamp(p.speedSmooth, horizontalSpeed, 8.0f, dt);
    p.bobPhase += horizontalSpeed * dt * 2.2f;

    p.stepTimer -= dt;
    if (horizontalSpeed > 0.65f && p.stepTimer <= 0.0f)
    {
        Sfx::Footstep(sprinting);
        p.stepTimer = sprinting ? 0.30f : 0.43f;
    }

    float leanTarget = (IsKeyDown(KEY_Q) ? 1.0f : 0.0f) - (IsKeyDown(KEY_E) ? 1.0f : 0.0f);
    p.lean = SmoothDamp(p.lean, leanTarget, 7.5f, dt);

    p.healthDelay += dt;
    if (p.healthDelay > 5.0f && p.health < 100)
    {
        p.regenAccum += dt * 7.0f;
        int gain = (int)p.regenAccum;
        if (gain > 0)
        {
            p.health = std::min(100, p.health + gain);
            p.regenAccum -= (float)gain;
        }
    }

    p.breath += dt;
    p.hurt = std::fmaxf(0.0f, p.hurt - dt * 1.8f);
}

void UpdateCameraRig(Game& g, float dt)
{
    Player& p = g.player;
    Weapon& w = g.weapon;

    float speedFactor = Clampf(p.speedSmooth / 4.6f, 0.0f, 1.35f);
    float bobY = std::sinf(p.bobPhase * 2.0f) * 0.030f * speedFactor;
    float bobX = std::cosf(p.bobPhase) * 0.022f * speedFactor;
    float breathY = std::sinf(p.breath * 1.25f) * 0.007f + std::sinf(p.breath * 0.47f) * 0.004f;

    Vector3 right{std::cosf(p.yaw), 0.0f, std::sinf(p.yaw)};

    Vector3 eye = p.pos;
    eye.y += EYE_HEIGHT + bobY + breathY - std::fabsf(p.lean) * 0.045f;
    eye += right * (p.lean * 0.28f + bobX);

    float roll = p.lean * 0.15f;
    float pitch = p.pitch + p.swayPitch + p.recoilPitch;
    float yaw = p.yaw + p.swayYaw + p.recoilYaw;

    float shake = g.shake;
    eye += Vector3{std::sinf(g.time * 47.0f), std::sinf(g.time * 61.0f + 1.7f), std::cosf(g.time * 53.0f)} *
           (shake * 0.018f);
    roll += std::sinf(g.time * 37.0f) * shake * 0.012f;
    pitch += std::sinf(g.time * 43.0f) * shake * 0.006f;

    if (!p.alive)
    {
        float fall = Clampf(g.endTimer / 1.15f, 0.0f, 1.0f);
        eye.y = Lerpf(eye.y, 0.30f, fall);
        eye += right * (fall * 0.22f);
        pitch = Lerpf(pitch, -0.12f, fall);
        roll = Lerpf(roll, 0.75f, fall);
    }

    Vector3 view = ForwardFromYawPitch(yaw, pitch);
    Vector3 right0{std::cosf(yaw), 0.0f, std::sinf(yaw)};
    Vector3 up0 = Normalize(Vector3{right0.y * view.z - right0.z * view.y,
                                    right0.z * view.x - right0.x * view.z,
                                    right0.x * view.y - right0.y * view.x});
    Vector3 rolledRight = right0 * std::cosf(roll) + up0 * std::sinf(roll);
    Vector3 rolledUp = up0 * std::cosf(roll) - right0 * std::sinf(roll);

    g.camera.position = eye;
    g.camera.target = eye + view;
    g.camera.up = rolledUp;
    g.camera.fovy = Lerpf(88.0f, 62.0f, Clampf(w.ads, 0.0f, 1.0f)) +
                    Clampf((p.speedSmooth - 4.6f) * 1.2f, 0.0f, 4.0f) + g.fovKick;
    g.camera.projection = CAMERA_PERSPECTIVE;

    (void)dt;
}

void GameReset(Game& g)
{
    g.player = Player{};
    g.player.pos = g.level.playerSpawn;
    g.player.yaw = 0.0f;
    g.player.pitch = 0.0f;

    g.weapon = Weapon{};

    g.enemies.clear();
    int spawnCount = (int)g.level.enemySpawns.size();
    int count = std::min(ENEMY_COUNT, spawnCount);
    for (int i = 0; i < count; i++)
    {
        Enemy enemy;
        enemy.pos = g.level.enemySpawns[i];
        enemy.pos.y = 0.0f;
        enemy.health = 100.0f;
        enemy.state = ENEMY_PATROL;
        enemy.patrolIndex = (int)g.level.patrolPoints.size() > 0
                                ? (i * 3) % (int)g.level.patrolPoints.size()
                                : 0;
        enemy.waitTimer = 0.25f + Random01() * 1.5f;
        enemy.yaw = std::atan2f(-enemy.pos.x, enemy.pos.z);
        enemy.aimYaw = enemy.yaw;
        enemy.strafeDir = (i % 2 == 0) ? 1.0f : -1.0f;
        enemy.strafeTimer = Random01() * 2.0f;
        g.enemies.push_back(enemy);
    }

    g.particles.clear();
    g.tracers.clear();
    g.decals.clear();
    g.damageMarks.clear();

    g.time = 0.0f;
    g.elapsed = 0.0f;
    g.startFade = 1.0f;
    g.introTimer = 9.0f;
    g.screenFlash = 0.0f;
    g.shake = 0.0f;
    g.hitMarker = 0.0f;
    g.killFeed = 0.0f;
    g.fovKick = 0.0f;
    g.slowmo = 0.0f;
    g.damageDir = 0.0f;
    g.damageDirTimer = 0.0f;
    g.kills = 0;
    g.shotsHit = 0;
    g.hostilesLeft = (int)g.enemies.size();
    g.gameOver = false;
    g.victory = false;
    g.endTimer = 0.0f;
    g.paused = false;
    g.mouseCaptured = true;
    g.frames = 0;

    UpdateCameraRig(g, 1.0f / 60.0f);
    Sfx::SetListener(g.camera.position, g.camera.target - g.camera.position);
}

void GameInit(Game& g)
{
    g.level.build();
    g.cube = MakeShadedCube();
    g.glowTex = MakeRadialTexture(64, Color{255, 255, 255, 255}, Color{255, 255, 255, 0});
    g.flashTex = MakeFlashTexture(128);
    GameReset(g);
}

void GameUpdate(Game& g, float dt)
{
    g.time += dt;
    g.startFade = std::fmaxf(0.0f, g.startFade - dt * 0.7f);
    g.introTimer = std::fmaxf(0.0f, g.introTimer - dt);
    g.screenFlash = std::fmaxf(0.0f, g.screenFlash - dt * 7.0f);
    g.shake = std::fmaxf(0.0f, g.shake - dt * 2.4f);
    g.hitMarker = std::fmaxf(0.0f, g.hitMarker - dt * 3.0f);
    g.killFeed = std::fmaxf(0.0f, g.killFeed - dt);
    g.damageDirTimer = std::fmaxf(0.0f, g.damageDirTimer - dt);
    g.fovKick = std::fmaxf(0.0f, g.fovKick - dt * 12.0f);

    if (!g.gameOver && !g.victory) g.elapsed += dt;
    else g.endTimer += dt;

    if (!g.gameOver && !g.victory)
    {
        UpdatePlayer(g, dt);
        UpdateWeapon(g, dt);
        UpdateEnemies(g, dt);
    }
    else
    {
        UpdateEnemies(g, dt);
    }

    UpdateEffects(g, dt);
    UpdateCameraRig(g, dt);

    if (!g.victory && g.hostilesLeft <= 0)
    {
        g.victory = true;
        g.endTimer = 0.0f;
    }
}

void DrawDustMotes(Game& g)
{
    BeginBlendMode(BLEND_ADDITIVE);
    for (int i = 0; i < 130; i++)
    {
        float h1 = std::fabsf(std::sinf((float)i * 127.1f + 311.7f) * 43758.5453f);
        h1 -= std::floorf(h1);
        float h2 = std::fabsf(std::sinf((float)i * 269.5f + 183.3f) * 43758.5453f);
        h2 -= std::floorf(h2);
        float h3 = std::fabsf(std::sinf((float)i * 419.2f + 371.9f) * 43758.5453f);
        h3 -= std::floorf(h3);

        Vector3 pos{-22.0f + h1 * 44.0f, 0.35f + h2 * 5.6f, -22.0f + h3 * 44.0f};
        pos.x += std::sinf(g.time * 0.11f + i * 1.7f) * 0.7f;
        pos.y += std::sinf(g.time * 0.19f + i * 0.9f) * 0.18f;
        pos.z += std::cosf(g.time * 0.09f + i * 1.3f) * 0.7f;

        float dist = DistanceXZ(pos, g.player.pos);
        if (dist > 26.0f) continue;

        float alpha = 22.0f * (1.0f - dist / 30.0f);
        DrawBillboard(g.camera, g.glowTex, pos, 0.018f + h2 * 0.02f,
                      Color{222, 228, 214, (unsigned char)Clampf(alpha, 0.0f, 22.0f)});
    }
    EndBlendMode();
}

void DrawEffects(Game& g)
{
    // Soft particles
    for (const Particle& p : g.particles)
    {
        float alpha = Clampf(p.life / p.maxLife, 0.0f, 1.0f);
        if (p.kind == 1)
        {
            Color c = p.color;
            c.a = (unsigned char)(p.color.a * alpha);
            DrawBillboard(g.camera, g.glowTex, p.pos, p.size * 2.2f, c);
        }
        else if (p.kind == 2)
        {
            Color c{54, 46, 30, 255};
            DrawCubeV(p.pos, Vector3{p.size, p.size * 0.4f, p.size * 0.7f}, c);
        }
        else if (p.kind == 3)
        {
            Color c = p.color;
            c.a = (unsigned char)(p.color.a * alpha);
            DrawBillboard(g.camera, g.glowTex, p.pos, p.size * 4.0f, c);
        }
    }

    BeginBlendMode(BLEND_ADDITIVE);

    // Lamp bloom
    for (const Vector3& lamp : g.level.lamps)
    {
        DrawBillboard(g.camera, g.glowTex, lamp, 1.5f, Color{255, 214, 156, 26});
        DrawBillboard(g.camera, g.glowTex, lamp, 0.35f, Color{255, 240, 210, 90});
    }

    // Sparks and muzzle smoke glows
    for (const Particle& p : g.particles)
    {
        if (p.kind == 0)
        {
            float alpha = Clampf(p.life / p.maxLife, 0.0f, 1.0f);
            Color c = p.color;
            c.a = (unsigned char)(p.color.a * alpha);
            DrawBillboard(g.camera, g.glowTex, p.pos, p.size * 2.5f, c);
        }
    }

    // Bullet tracers as camera-facing ribbons
    for (const Tracer& t : g.tracers)
    {
        Vector3 seg = t.b - t.a;
        float len = std::sqrtf(seg.x * seg.x + seg.y * seg.y + seg.z * seg.z);
        if (len < 0.001f) continue;

        Vector3 mid = (t.a + t.b) * 0.5f;
        Vector3 toCamera = Normalize(g.camera.position - mid);
        Vector3 dir = seg / len;
        Vector3 side = Normalize(Vector3{dir.y * toCamera.z - dir.z * toCamera.y,
                                         dir.z * toCamera.x - dir.x * toCamera.z,
                                         dir.x * toCamera.y - dir.y * toCamera.x});
        if (std::fabsf(side.x) + std::fabsf(side.y) + std::fabsf(side.z) < 0.001f) continue;

        float alpha = Clampf(t.life / t.maxLife, 0.0f, 1.0f);
        Color c = t.color;
        c.a = (unsigned char)(t.color.a * alpha);
        float width = t.width * (1.0f + len * 0.008f);

        Vector3 a1 = t.a - side * width;
        Vector3 a2 = t.a + side * width;
        Vector3 b1 = t.b - side * width;
        Vector3 b2 = t.b + side * width;

        DrawTriangle3D(a1, b1, b2, c);
        DrawTriangle3D(a1, b2, a2, c);
        Color core = Color{255, 250, 225, (unsigned char)(190 * alpha)};
        DrawLine3D(t.a, t.b, core);
    }

    EndBlendMode();
}

void DrawWeapon(Game& g)
{
    const Player& p = g.player;
    const Weapon& w = g.weapon;
    if (!p.alive) return;

    WeaponRig rig = BuildWeaponRig(g);
    Matrix base = rig.base;

    auto part = [&](Vector3 local, Vector3 size, Color tint) {
        Matrix m = MatrixMultiply(base, MatrixTranslate(local.x, local.y, local.z));
        m = MatrixMultiply(m, MatrixScale(size.x, size.y, size.z));
        DrawCubeTinted(g, m, tint);
    };
    auto partRot = [&](Vector3 local, Vector3 size, float rotX, float rotZ, Color tint) {
        Matrix m = MatrixMultiply(base, MatrixTranslate(local.x, local.y, local.z));
        m = MatrixMultiply(m, MatrixRotateZ(rotZ));
        m = MatrixMultiply(m, MatrixRotateX(rotX));
        m = MatrixMultiply(m, MatrixScale(size.x, size.y, size.z));
        DrawCubeTinted(g, m, tint);
    };

    const Color bodyColor{44, 46, 45, 255};
    const Color darkMetal{24, 25, 25, 255};
    const Color midMetal{58, 61, 59, 255};
    const Color glove{58, 52, 42, 255};
    const Color sleeve{64, 66, 58, 255};

    part(Vector3{0.0f, 0.012f, -0.30f}, Vector3{0.072f, 0.095f, 0.33f}, bodyColor);
    part(Vector3{0.0f, 0.058f, -0.33f}, Vector3{0.034f, 0.014f, 0.30f}, darkMetal);
    part(Vector3{0.0f, 0.010f, -0.54f}, Vector3{0.060f, 0.075f, 0.20f}, midMetal);
    part(Vector3{0.0f, 0.016f, -0.71f}, Vector3{0.022f, 0.022f, 0.17f}, darkMetal);
    part(Vector3{0.0f, 0.016f, -0.805f}, Vector3{0.040f, 0.034f, 0.055f}, darkMetal);
    part(Vector3{0.0f, 0.004f, -0.09f}, Vector3{0.066f, 0.078f, 0.20f}, bodyColor);
    part(Vector3{0.0f, -0.006f, 0.02f}, Vector3{0.076f, 0.11f, 0.03f}, darkMetal);
    partRot(Vector3{0.0f, -0.085f, -0.18f}, Vector3{0.042f, 0.105f, 0.055f}, 0.28f, 0.0f, darkMetal);
    partRot(Vector3{0.0f, -0.105f, -0.295f}, Vector3{0.044f, 0.16f, 0.075f}, 0.08f, 0.0f, midMetal);
    part(Vector3{0.0f, 0.087f, -0.31f}, Vector3{0.036f, 0.030f, 0.10f}, darkMetal);
    part(Vector3{0.0f, 0.113f, -0.335f}, Vector3{0.050f, 0.048f, 0.085f}, bodyColor);
    part(Vector3{0.0f, 0.113f, -0.383f}, Vector3{0.036f, 0.036f, 0.008f}, Color{28, 30, 30, 255});

    // Hands
    part(Vector3{0.018f, -0.092f, -0.165f}, Vector3{0.085f, 0.078f, 0.125f}, glove);
    part(Vector3{-0.018f, -0.006f, -0.50f}, Vector3{0.095f, 0.072f, 0.135f}, glove);
    part(Vector3{0.075f, -0.16f, -0.08f}, Vector3{0.095f, 0.16f, 0.12f}, sleeve);
    part(Vector3{-0.085f, -0.07f, -0.40f}, Vector3{0.10f, 0.14f, 0.12f}, sleeve);

    // Optic dot
    Vector3 lensPos = Vector3Transform(Vector3{0.0f, 0.113f, -0.39f}, base);
    BeginBlendMode(BLEND_ADDITIVE);
    DrawBillboard(g.camera, g.glowTex, lensPos, 0.022f + 0.01f * rig.ads, Color{255, 52, 38, 130});
    EndBlendMode();

    if (w.muzzleTimer > 0.0f)
    {
        float strength = Clampf(w.muzzleTimer / 0.05f, 0.0f, 1.0f);
        Vector3 muzzle = rig.muzzle;
        BeginBlendMode(BLEND_ADDITIVE);
        DrawBillboard(g.camera, g.flashTex, muzzle, 0.34f + 0.16f * strength,
                      Color{255, 226, 170, (unsigned char)(235 * strength)});
        DrawBillboard(g.camera, g.glowTex, muzzle, 0.7f + 0.2f * strength,
                      Color{255, 150, 70, (unsigned char)(110 * strength)});
        EndBlendMode();
    }
}

void GameDraw3D(Game& g)
{
    g.level.draw();

    for (const Decal& decal : g.decals) DrawDecalQuad(decal);

    DrawDustMotes(g);
    DrawEnemies(g);
    DrawEffects(g);
    DrawWeapon(g);
}

int main(int argc, char** argv)
{
    int smokeFrames = -1;
    const char* screenshotPath = nullptr;

    for (int i = 1; i < argc; i++)
    {
        if (std::strcmp(argv[i], "--smoke") == 0 && i + 1 < argc)
        {
            smokeFrames = std::atoi(argv[i + 1]);
            i++;
            if (i + 1 < argc && argv[i + 1][0] != '-') screenshotPath = argv[++i];
        }
    }

    SetConfigFlags(FLAG_MSAA_4X_HINT | FLAG_VSYNC_HINT);
    InitWindow(SCREEN_WIDTH, SCREEN_HEIGHT, "AXON BODY 4 // BODYCAM");
    if (!IsWindowReady())
    {
        std::fprintf(stderr, "bodycam: failed to create window\n");
        return 1;
    }

    SetExitKey(KEY_NULL);
    SetRandomSeed((unsigned int)time(nullptr));

    Sfx::Init();

    Game game;
    GameInit(game);
    Sfx::AmbientStart();

    PostFX post;
    post.init(SCREEN_WIDTH, SCREEN_HEIGHT);

    DisableCursor();

    int exitCode = 0;
    while (!WindowShouldClose())
    {
        game.frames++;
        float dt = GetFrameTime();
        if (dt <= 0.0f) dt = 1.0f / 60.0f;
        if (dt > 0.05f) dt = 0.05f;

        if ((game.gameOver || game.victory) && IsKeyPressed(KEY_R))
        {
            GameReset(game);
            DisableCursor();
        }

        if (IsKeyPressed(KEY_ESCAPE) && !game.gameOver && !game.victory)
        {
            game.paused = !game.paused;
            if (game.paused)
            {
                EnableCursor();
                game.mouseCaptured = false;
            }
            else
            {
                DisableCursor();
                GetMouseDelta();
                game.mouseCaptured = true;
            }
        }

        if (game.paused && IsMouseButtonPressed(MOUSE_BUTTON_LEFT))
        {
            game.paused = false;
            DisableCursor();
            GetMouseDelta();
            game.mouseCaptured = true;
        }

        if (!game.paused)
        {
            GameUpdate(game, dt);
        }

        Sfx::Update();
        Vector3 listenerForward = Normalize(game.camera.target - game.camera.position);
        Sfx::SetListener(game.camera.position, listenerForward);

        if (!game.mouseCaptured && !game.paused && !game.gameOver && !game.victory)
        {
            DisableCursor();
            game.mouseCaptured = true;
        }

        post.begin();
        ClearBackground(Color{8, 10, 12, 255});
        BeginMode3D(game.camera);
        GameDraw3D(game);
        EndMode3D();
        post.end(game, GetScreenWidth(), GetScreenHeight());

        if (smokeFrames > 0 && game.frames >= smokeFrames)
        {
            WeaponRig rig = BuildWeaponRig(game);
            std::fprintf(stderr,
                         "[smoke] frame=%d health=%d alive=%d enemies=%d over=%d win=%d cam=(%.2f %.2f %.2f) "
                         "rigOrigin=(%.2f %.2f %.2f) muzzle=(%.2f %.2f %.2f) ads=%.2f\n",
                         game.frames, game.player.health, game.player.alive ? 1 : 0, (int)game.enemies.size(),
                         game.gameOver ? 1 : 0, game.victory ? 1 : 0, game.camera.position.x,
                         game.camera.position.y, game.camera.position.z, rig.origin.x, rig.origin.y, rig.origin.z,
                         rig.muzzle.x, rig.muzzle.y, rig.muzzle.z, game.weapon.ads);
            rlDrawRenderBatchActive();
            if (screenshotPath) TakeScreenshot(screenshotPath);
            EndDrawing();
            break;
        }

        EndDrawing();
    }

    post.unload();
    UnloadTexture(game.glowTex);
    UnloadTexture(game.flashTex);
    UnloadModel(game.cube);
    game.level.unload();
    Sfx::Shutdown();
    CloseWindow();

    return exitCode;
}
