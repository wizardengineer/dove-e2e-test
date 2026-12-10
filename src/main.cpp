#include "common.h"
#include "hud.h"
#include "park.h"
#include "scoring.h"
#include "skater.h"

#include "raylib.h"
#include "raymath.h"

#include <algorithm>

static void DrawSky() {
    const int w = GetScreenWidth();
    const int h = GetScreenHeight();
    // ClearBackground clears the depth buffer as well as the colour one. Drawing
    // the gradient with DrawRectangleGradientV alone left last frame's depth in
    // place, so the 3D scene was tested against stale depth and tore apart.
    ClearBackground(Color{88, 142, 209, 255});
    DrawRectangleGradientV(0, 0, w, h, Color{88, 142, 209, 255}, Color{206, 222, 238, 255});
}

int main(void) {
    SetConfigFlags(FLAG_MSAA_4X_HINT | FLAG_WINDOW_RESIZABLE | FLAG_VSYNC_HINT);
    InitWindow(1280, 720, "SKATE/C++ - street session");
    SetTargetFPS(120);

    Park park;
    park.Init();

    SkaterSim sim;
    ScoreSystem score;
    Hud hud;
    ChaseCamera camera;

    // Drag and flick state lives outside the game-over branch so a release
    // during the final screen cannot leak into the next session.
    Vector2 drag{0.0f, 0.0f};
    bool dragging = false;
    Vector2 pendingFlick{0.0f, 0.0f};
    float pendingAge = 0.0f;
    bool hasPendingFlick = false;

    auto restart = [&]() {
        sim.Reset(park.SpawnPoint(), 0.0f);
        score.Reset();
        camera.Init(park.SpawnPoint(), 0.0f);
        dragging = false;
        drag = Vector2{0.0f, 0.0f};
        hasPendingFlick = false;
    };

    restart();

    float timeLeft = kSessionTime;
    bool gameOver = false;
    int bestScore = 0;

    while (!WindowShouldClose()) {
        float dt = GetFrameTime();
        if (dt > 1.0f / 20.0f) dt = 1.0f / 20.0f;

        SkaterInput in;

        if (gameOver) {
            if (IsKeyPressed(KEY_R)) {
                bestScore = std::max(bestScore, score.TotalScore());
                restart();
                timeLeft = kSessionTime;
                gameOver = false;
            }
        } else {
            timeLeft -= dt;
            if (timeLeft <= 0.0f) {
                timeLeft = 0.0f;
                gameOver = true;
                bestScore = std::max(bestScore, score.TotalScore());
            }

            in.forward = IsKeyDown(KEY_W) || IsKeyDown(KEY_UP);
            in.back = IsKeyDown(KEY_S) || IsKeyDown(KEY_DOWN);
            in.left = IsKeyDown(KEY_A) || IsKeyDown(KEY_LEFT);
            in.right = IsKeyDown(KEY_D) || IsKeyDown(KEY_RIGHT);
            in.jumpHeld = IsKeyDown(KEY_SPACE);
            in.manualHeld = IsKeyDown(KEY_LEFT_SHIFT) || IsKeyDown(KEY_RIGHT_SHIFT);
            in.grindHeld = IsKeyDown(KEY_LEFT_CONTROL) || IsKeyDown(KEY_RIGHT_CONTROL);

            // Flick-it tricks: drag the mouse, release to flick. A flick made
            // on the ground is held briefly and spent on the first air frame.
            if (IsMouseButtonPressed(MOUSE_BUTTON_LEFT)) {
                dragging = true;
                drag = Vector2{0.0f, 0.0f};
            }
            if (dragging && IsMouseButtonDown(MOUSE_BUTTON_LEFT)) {
                const Vector2 d = GetMouseDelta();
                drag.x += d.x;
                drag.y += d.y;
            }
            if (dragging && IsMouseButtonReleased(MOUSE_BUTTON_LEFT)) {
                dragging = false;
                if (Vector2Length(drag) > 14.0f) {
                    pendingFlick = drag;
                    pendingAge = 0.0f;
                    hasPendingFlick = true;
                }
            }

            // Keyboard fallback: J kickflip, K heelflip, L shove-it, I tre flip.
            if (IsKeyPressed(KEY_J)) {
                pendingFlick = Vector2{0.0f, -1.0f};
                pendingAge = 0.0f;
                hasPendingFlick = true;
            } else if (IsKeyPressed(KEY_K)) {
                pendingFlick = Vector2{0.0f, 1.0f};
                pendingAge = 0.0f;
                hasPendingFlick = true;
            } else if (IsKeyPressed(KEY_L)) {
                pendingFlick = Vector2{1.0f, 0.0f};
                pendingAge = 0.0f;
                hasPendingFlick = true;
            } else if (IsKeyPressed(KEY_I)) {
                pendingFlick = Vector2{1.0f, -1.0f};
                pendingAge = 0.0f;
                hasPendingFlick = true;
            }

            if (hasPendingFlick) {
                pendingAge += dt;
                if (sim.State().state == SkaterState::Airborne || pendingAge > 0.25f) {
                    in.flickReleased = true;
                    in.flick = pendingFlick;
                    hasPendingFlick = false;
                }
            }

            sim.Update(dt, in, park);
            for (const TrickEvent& e : sim.Events()) score.AddEvent(e);
            sim.ClearEvents();
            score.Update(dt);

            const Skater& sk = sim.State();
            camera.Update(dt, sk.pos, sk.heading, sk.speed, dragging, park);
            if (sk.state == SkaterState::Bailed && sk.bailTimer > 0.0f) camera.Shake(0.4f * dt);
        }

        BeginDrawing();
        DrawSky();

        BeginMode3D(camera.Cam());
        park.Draw();
        sim.Draw();
        EndMode3D();

        hud.Draw(score, sim.State(), timeLeft);
        if (gameOver) hud.DrawGameOver(score.TotalScore(), bestScore);

        EndDrawing();
    }

    CloseWindow();
    return 0;
}
