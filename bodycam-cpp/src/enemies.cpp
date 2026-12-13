#include "game.h"
#include "audio.h"

#include <cmath>

namespace
{
constexpr float PI_F = 3.14159265358979f;

float WrapAngle(float angle)
{
    while (angle > PI_F) angle -= 2.0f * PI_F;
    while (angle < -PI_F) angle += 2.0f * PI_F;
    return angle;
}

float SmoothAngle(float current, float target, float speed, float dt)
{
    float diff = WrapAngle(target - current);
    return current + diff * (1.0f - std::expf(-speed * dt));
}

float Random01()
{
    return (float)GetRandomValue(0, 10000) / 10000.0f;
}

float YawTowards(Vector3 from, Vector3 to)
{
    return std::atan2f(to.x - from.x, -(to.z - from.z));
}

bool HasLineOfSight(const Game& g, Vector3 from, Vector3 to)
{
    Vector3 delta = to - from;
    float dist = std::sqrtf(delta.x * delta.x + delta.y * delta.y + delta.z * delta.z);
    if (dist < 0.001f) return true;

    RayHit hit;
    bool blocked = g.level.raycast(from, delta / dist, dist, hit, false);
    return !blocked || hit.dist > dist - 0.35f;
}

void EnemyFire(Game& g, Enemy& enemy, int index)
{
    Vector3 forward{std::sinf(enemy.yaw), 0.0f, -std::cosf(enemy.yaw)};
    Vector3 right{std::cosf(enemy.yaw), 0.0f, std::sinf(enemy.yaw)};

    Vector3 muzzle = enemy.pos + forward * 0.62f + right * 0.17f + Vector3{0.0f, 1.36f, 0.0f};
    Vector3 playerEye = g.player.pos + Vector3{0.0f, 1.5f, 0.0f};
    float dist = DistanceXZ(enemy.pos, g.player.pos);

    float chance = 0.64f - dist * 0.011f + (g.player.speedSmooth > 2.2f ? -0.09f : 0.05f);
    chance -= std::fabsf(g.player.lean) * 0.05f;
    chance = Clampf(chance, 0.12f, 0.72f);

    bool hit = Random01() < chance;
    Vector3 endpoint = playerEye;

    if (hit)
    {
        endpoint = playerEye + Vector3{(Random01() - 0.5f) * 0.35f, (Random01() - 0.5f) * 0.3f,
                                       (Random01() - 0.5f) * 0.35f};
        DamagePlayer(g, GetRandomValue(7, 13), enemy.pos);
    }
    else
    {
        Vector3 dir = playerEye - muzzle;
        float len = std::sqrtf(dir.x * dir.x + dir.y * dir.y + dir.z * dir.z);
        if (len > 0.001f) dir = dir / len;
        dir.x += (Random01() - 0.5f) * 0.10f;
        dir.y += (Random01() - 0.5f) * 0.06f;
        dir.z += (Random01() - 0.5f) * 0.10f;
        float dlen = std::sqrtf(dir.x * dir.x + dir.y * dir.y + dir.z * dir.z);
        if (dlen > 0.001f) dir = dir / dlen;

        RayHit wall;
        if (g.level.raycast(muzzle, dir, 60.0f, wall, true))
        {
            endpoint = wall.point;
            SpawnSparks(g, wall.point, wall.normal, Color{214, 190, 140, 255}, 5, 1.0f);
        }
        else
        {
            endpoint = muzzle + dir * 35.0f;
        }
    }

    AddTracer(g, muzzle, endpoint, Color{255, 196, 128, 210}, 0.011f);
    enemy.muzzleTimer = 0.075f;
    enemy.aimPitch = std::atan2f(playerEye.y - (enemy.pos.y + 1.36f),
                                 std::fmaxf(DistanceXZ(enemy.pos, g.player.pos), 0.2f));
    Sfx::EnemyShot(enemy.pos);

    (void)index;
}

void MoveEnemy(Game& g, Enemy& enemy, Vector3 direction, float speed, float dt)
{
    direction.y = 0.0f;
    float len = LengthXZ(direction);
    if (len < 0.0001f || speed <= 0.0f)
    {
        enemy.moveSpeed = 0.0f;
        return;
    }

    direction = direction / len;
    Vector3 delta = direction * speed * dt;
    g.level.move(enemy.pos, 0.38f, delta);
    enemy.moveSpeed = speed;
    enemy.walkPhase += speed * dt * 3.4f;
}

} // namespace

void UpdateEnemies(Game& g, float dt)
{
    const Player& player = g.player;
    Vector3 playerEye = player.pos + Vector3{0.0f, 1.5f, 0.0f};

    for (int i = 0; i < (int)g.enemies.size(); i++)
    {
        Enemy& enemy = g.enemies[i];

        enemy.hitFlash = Clampf(enemy.hitFlash - dt * 3.5f, 0.0f, 1.0f);
        enemy.painTimer = Clampf(enemy.painTimer - dt, 0.0f, 1.0f);
        enemy.muzzleTimer = Clampf(enemy.muzzleTimer - dt, 0.0f, 1.0f);

        if (!enemy.alive)
        {
            enemy.deathTime += dt;
            enemy.fallAngle = Clampf(enemy.fallAngle + dt * 4.2f, 0.0f, 1.48f);
            enemy.moveSpeed = 0.0f;
            continue;
        }

        Vector3 eye = enemy.pos + Vector3{0.0f, 1.48f, 0.0f};
        Vector3 toPlayer = playerEye - eye;
        float playerDist = std::sqrtf(toPlayer.x * toPlayer.x + toPlayer.y * toPlayer.y + toPlayer.z * toPlayer.z);
        Vector3 facing{std::sinf(enemy.yaw), 0.0f, -std::cosf(enemy.yaw)};
        float flatDist = std::fmaxf(DistanceXZ(enemy.pos, player.pos), 0.001f);
        float fovDot = (toPlayer.x * facing.x + toPlayer.z * facing.z) / flatDist;

        bool canSee = false;
        if (player.alive && playerDist < 42.0f && (fovDot > 0.15f || playerDist < 7.0f))
        {
            canSee = HasLineOfSight(g, eye, playerEye);
        }

        if (canSee)
        {
            if (enemy.state != ENEMY_ATTACK)
            {
                enemy.fireTimer = 0.45f + Random01() * 0.55f;
                enemy.burstLeft = 0;
            }
            enemy.state = ENEMY_ATTACK;
            enemy.lastKnown = player.pos;
            enemy.lostTimer = 0.0f;
        }

        switch (enemy.state)
        {
        case ENEMY_PATROL:
        {
            if (enemy.waitTimer > 0.0f)
            {
                enemy.waitTimer -= dt;
                enemy.moveSpeed = 0.0f;
                enemy.aimYaw += (Random01() - 0.5f) * 0.8f * dt;
                enemy.yaw = SmoothAngle(enemy.yaw, enemy.aimYaw, 1.6f, dt);
                break;
            }

            if (g.level.patrolPoints.empty()) break;
            enemy.patrolIndex %= (int)g.level.patrolPoints.size();
            Vector3 target = g.level.patrolPoints[enemy.patrolIndex];
            Vector3 delta = target - enemy.pos;
            if (LengthXZ(delta) < 1.2f)
            {
                enemy.patrolIndex = (enemy.patrolIndex + 1 + (i * 3) % 5) % (int)g.level.patrolPoints.size();
                enemy.waitTimer = 0.7f + Random01() * 2.0f;
                enemy.aimYaw = enemy.yaw + (Random01() - 0.5f) * 2.2f;
            }
            else
            {
                MoveEnemy(g, enemy, delta, 1.75f, dt);
                enemy.yaw = SmoothAngle(enemy.yaw, YawTowards(enemy.pos, target), 4.2f, dt);
                enemy.repathTimer += dt;
                if (enemy.moveSpeed == 0.0f && enemy.repathTimer > 0.7f)
                {
                    enemy.patrolIndex = (enemy.patrolIndex + 1) % (int)g.level.patrolPoints.size();
                    enemy.repathTimer = 0.0f;
                }
                if (enemy.moveSpeed > 0.1f) enemy.repathTimer = 0.0f;
            }
            enemy.aimBlend = SmoothDamp(enemy.aimBlend, 0.0f, 5.0f, dt);
            break;
        }
        case ENEMY_ALERT:
        {
            enemy.alertTimer -= dt;
            Vector3 delta = enemy.lastKnown - enemy.pos;
            if (LengthXZ(delta) > 1.4f && enemy.alertTimer > 0.0f)
            {
                MoveEnemy(g, enemy, delta, 2.45f, dt);
                enemy.yaw = SmoothAngle(enemy.yaw, YawTowards(enemy.pos, enemy.lastKnown), 5.0f, dt);
            }
            else
            {
                enemy.moveSpeed = 0.0f;
                enemy.yaw += std::sinf(g.time * 1.7f + i) * 1.4f * dt;
            }
            enemy.aimBlend = SmoothDamp(enemy.aimBlend, 0.45f, 5.0f, dt);

            if (enemy.alertTimer <= 0.0f)
            {
                enemy.state = ENEMY_PATROL;
                enemy.waitTimer = 0.5f + Random01();
            }
            if (canSee) enemy.state = ENEMY_ATTACK;
            break;
        }
        case ENEMY_ATTACK:
        {
            if (!player.alive)
            {
                enemy.state = ENEMY_PATROL;
                enemy.waitTimer = 1.0f;
                break;
            }

            if (canSee)
            {
                enemy.lostTimer = 0.0f;
                enemy.lastKnown = player.pos;
            }
            else
            {
                enemy.lostTimer += dt;
                if (enemy.lostTimer > 2.2f)
                {
                    enemy.state = ENEMY_ALERT;
                    enemy.alertTimer = 4.0f;
                    enemy.burstLeft = 0;
                    break;
                }
            }

            float targetYaw = YawTowards(enemy.pos, canSee ? playerEye : enemy.lastKnown);
            enemy.yaw = SmoothAngle(enemy.yaw, targetYaw, 8.0f, dt);
            enemy.aimBlend = SmoothDamp(enemy.aimBlend, 1.0f, 7.0f, dt);

            float flatDist = DistanceXZ(enemy.pos, player.pos);
            enemy.aimPitch = std::atan2f(playerEye.y - (enemy.pos.y + 1.36f), std::fmaxf(flatDist, 0.2f));

            enemy.strafeTimer -= dt;
            if (enemy.strafeTimer <= 0.0f)
            {
                enemy.strafeDir = Random01() < 0.5f ? -1.0f : 1.0f;
                enemy.strafeTimer = 1.1f + Random01() * 1.8f;
            }

            Vector3 toPlayerFlat = NormalizeXZ(player.pos - enemy.pos);
            Vector3 right{-toPlayerFlat.z, 0.0f, toPlayerFlat.x};
            Vector3 move{0, 0, 0};

            if (flatDist > 17.0f) move = toPlayerFlat;
            else if (flatDist < 7.0f) move = toPlayerFlat * -1.0f;
            else move = right * enemy.strafeDir;

            if (g.level.blocked(enemy.pos + move * 0.45f, 0.4f))
            {
                enemy.strafeDir *= -1.0f;
                move = move * -1.0f;
            }
            MoveEnemy(g, enemy, move, 1.9f, dt);

            if (canSee)
            {
                enemy.fireTimer -= dt;
                if (enemy.fireTimer <= 0.0f)
                {
                    if (enemy.burstLeft > 0)
                    {
                        EnemyFire(g, enemy, i);
                        enemy.burstLeft--;
                        enemy.fireTimer = 0.14f;
                    }
                    else
                    {
                        enemy.burstLeft = 3 + GetRandomValue(0, 2);
                        enemy.fireTimer = 0.95f + Random01() * 0.9f;
                    }
                }
            }
            break;
        }
        case ENEMY_DEAD:
        default:
            break;
        }

        // Keep a little personal space between bots
        for (int j = 0; j < (int)g.enemies.size(); j++)
        {
            if (j == i) continue;
            Enemy& other = g.enemies[j];
            if (!other.alive) continue;
            Vector3 away = enemy.pos - other.pos;
            float d = LengthXZ(away);
            if (d > 0.001f && d < 1.0f)
            {
                Vector3 push = (away / d) * (1.0f - d) * 0.5f;
                g.level.move(enemy.pos, 0.38f, push);
            }
        }

        enemy.pos.y = 0.0f;
    }
}

void DrawEnemies(Game& g)
{
    const Color trouser{46, 49, 45, 255};
    const Color boot{22, 22, 20, 255};
    const Color jacket{40, 44, 47, 255};
    const Color vest{28, 32, 34, 255};
    const Color pouch{58, 54, 44, 255};
    const Color helmet{34, 37, 36, 255};
    const Color glove{26, 26, 24, 255};
    const Color metal{34, 35, 35, 255};
    const Color visor{220, 92, 50, 255};
    const Color patch{128, 42, 34, 255};

    for (const Enemy& enemy : g.enemies)
    {
        float fall = enemy.fallDir * enemy.fallAngle;
        Matrix base = MatrixMultiply(MatrixTranslate(enemy.pos.x, enemy.pos.y, enemy.pos.z),
                                     MatrixMultiply(MatrixRotateY(-enemy.yaw), MatrixRotateX(fall)));

        float speedFactor = Clampf(enemy.moveSpeed / 2.0f, 0.0f, 1.0f);
        float swing = std::sinf(enemy.walkPhase) * 0.55f * speedFactor;
        float bob = std::fabsf(std::sinf(enemy.walkPhase)) * 0.035f * speedFactor;
        float aim = enemy.aimBlend;

        auto part = [&](Vector3 local, Vector3 size, Color color) {
            Matrix m = MatrixMultiply(base, MatrixTranslate(local.x, local.y + bob, local.z));
            m = MatrixMultiply(m, MatrixScale(size.x, size.y, size.z));
            DrawCubeTinted(g, m, color);
        };

        auto limb = [&](Vector3 pivot, float rotX, float rotZ, Vector3 size, Color color) {
            Matrix m = MatrixMultiply(base, MatrixTranslate(pivot.x, pivot.y + bob, pivot.z));
            if (std::fabsf(rotZ) > 0.0001f) m = MatrixMultiply(m, MatrixRotateZ(rotZ));
            if (std::fabsf(rotX) > 0.0001f) m = MatrixMultiply(m, MatrixRotateX(rotX));
            m = MatrixMultiply(m, MatrixTranslate(0.0f, -size.y * 0.5f, 0.0f));
            m = MatrixMultiply(m, MatrixScale(size.x, size.y, size.z));
            DrawCubeTinted(g, m, color);
        };

        // Legs
        for (int side = -1; side <= 1; side += 2)
        {
            float legSwing = -swing * side;
            Vector3 hip{0.14f * side, 0.88f, 0.0f};
            limb(hip, legSwing, 0.0f, Vector3{0.19f, 0.5f, 0.22f}, trouser);
            Matrix lower = MatrixMultiply(base, MatrixTranslate(hip.x, hip.y + bob, hip.z));
            lower = MatrixMultiply(lower, MatrixRotateX(legSwing));
            lower = MatrixMultiply(lower, MatrixTranslate(0.0f, -0.5f, 0.0f));
            lower = MatrixMultiply(lower, MatrixRotateX(legSwing * 0.35f));
            lower = MatrixMultiply(lower, MatrixTranslate(0.0f, -0.22f, 0.0f));
            lower = MatrixMultiply(lower, MatrixScale(0.17f, 0.46f, 0.2f));
            DrawCubeTinted(g, lower, trouser);

            Matrix foot = MatrixMultiply(base, MatrixTranslate(hip.x, hip.y + bob, hip.z));
            foot = MatrixMultiply(foot, MatrixRotateX(legSwing));
            foot = MatrixMultiply(foot, MatrixTranslate(0.0f, -0.5f, 0.0f));
            foot = MatrixMultiply(foot, MatrixRotateX(legSwing * 0.35f));
            foot = MatrixMultiply(foot, MatrixTranslate(0.0f, -0.47f, -0.04f));
            foot = MatrixMultiply(foot, MatrixScale(0.18f, 0.12f, 0.28f));
            DrawCubeTinted(g, foot, boot);
        }

        // Torso, vest, pouches, backpack
        part(Vector3{0.0f, 1.25f, 0.0f}, Vector3{0.5f, 0.58f, 0.28f}, jacket);
        part(Vector3{0.0f, 1.27f, -0.005f}, Vector3{0.54f, 0.4f, 0.32f}, vest);
        part(Vector3{-0.12f, 1.14f, -0.17f}, Vector3{0.16f, 0.16f, 0.1f}, pouch);
        part(Vector3{0.12f, 1.14f, -0.17f}, Vector3{0.16f, 0.16f, 0.1f}, pouch);
        part(Vector3{0.0f, 1.44f, 0.16f}, Vector3{0.34f, 0.26f, 0.12f}, pouch);
        part(Vector3{-0.24f, 1.36f, 0.0f}, Vector3{0.06f, 0.10f, 0.16f}, patch);

        // Head, helmet, visor, mask
        part(Vector3{0.0f, 1.7f, 0.0f}, Vector3{0.24f, 0.25f, 0.24f}, Color{38, 38, 37, 255});
        part(Vector3{0.0f, 1.83f, 0.01f}, Vector3{0.31f, 0.14f, 0.31f}, helmet);
        part(Vector3{0.0f, 1.72f, -0.125f}, Vector3{0.2f, 0.055f, 0.02f}, visor);
        part(Vector3{0.0f, 1.59f, -0.10f}, Vector3{0.17f, 0.07f, 0.08f}, Color{28, 28, 26, 255});

        // Arms
        for (int side = -1; side <= 1; side += 2)
        {
            float armSwing = swing * side * (1.0f - aim) * 0.8f;
            float aimLift = aim * (side > 0 ? -1.15f : -1.35f);
            limb(Vector3{0.31f * side, 1.45f, 0.0f}, aimLift + armSwing, side * 0.18f,
                 Vector3{0.14f, 0.4f, 0.16f}, jacket);

            Matrix fore = MatrixMultiply(base, MatrixTranslate(0.31f * side, 1.45f + bob, 0.0f));
            fore = MatrixMultiply(fore, MatrixRotateZ(side * 0.18f));
            fore = MatrixMultiply(fore, MatrixRotateX(aimLift + armSwing));
            fore = MatrixMultiply(fore, MatrixTranslate(0.0f, -0.4f, 0.0f));
            fore = MatrixMultiply(fore, MatrixRotateX(-0.55f * aim));
            fore = MatrixMultiply(fore, MatrixTranslate(0.0f, -0.17f, 0.0f));
            fore = MatrixMultiply(fore, MatrixScale(0.12f, 0.36f, 0.14f));
            DrawCubeTinted(g, fore, jacket);

            part(Vector3{0.31f * side, 0.95f, -0.24f + 0.05f * side}, Vector3{0.1f, 0.1f, 0.12f}, glove);
        }

        // Rifle
        Matrix rifleBase = MatrixTranslate(0.18f, 1.34f + bob, -0.18f);
        rifleBase = MatrixMultiply(rifleBase, MatrixRotateX(enemy.aimPitch * aim * 0.9f));
        Matrix rifle = MatrixMultiply(base, rifleBase);
        Matrix rifleBody = MatrixMultiply(rifle, MatrixTranslate(0.0f, 0.0f, -0.28f));
        rifleBody = MatrixMultiply(rifleBody, MatrixScale(0.07f, 0.09f, 0.55f));
        DrawCubeTinted(g, rifleBody, metal);
        Matrix rifleBarrel = MatrixMultiply(rifle, MatrixTranslate(0.0f, 0.02f, -0.62f));
        rifleBarrel = MatrixMultiply(rifleBarrel, MatrixScale(0.035f, 0.035f, 0.16f));
        DrawCubeTinted(g, rifleBarrel, Color{22, 23, 23, 255});
        Matrix magazine = MatrixMultiply(rifle, MatrixTranslate(0.0f, -0.11f, -0.25f));
        magazine = MatrixMultiply(magazine, MatrixScale(0.05f, 0.16f, 0.09f));
        DrawCubeTinted(g, magazine, Color{30, 31, 30, 255});

        // Muzzle flash and visor glow
        if (enemy.alive && enemy.muzzleTimer > 0.0f)
        {
            float strength = Clampf(enemy.muzzleTimer / 0.075f, 0.0f, 1.0f);
            Vector3 muzzle = Vector3Transform(Vector3{0.18f, 1.37f + bob, -0.72f}, base);
            BeginBlendMode(BLEND_ADDITIVE);
            DrawBillboard(g.camera, g.flashTex, muzzle, 0.42f + 0.18f * strength,
                          Color{255, 196, 130, (unsigned char)(220 * strength)});
            DrawBillboard(g.camera, g.glowTex, muzzle, 0.95f, Color{255, 150, 70, (unsigned char)(90 * strength)});
            EndBlendMode();
        }

        if (enemy.alive)
        {
            Vector3 visorPos = Vector3Transform(Vector3{0.0f, 1.72f + bob, -0.15f}, base);
            BeginBlendMode(BLEND_ADDITIVE);
            DrawBillboard(g.camera, g.glowTex, visorPos, 0.16f, Color{255, 96, 48, 60});
            EndBlendMode();
        }
    }
}
