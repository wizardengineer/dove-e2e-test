#pragma once

#include "game.h"

struct PostFX
{
    RenderTexture2D target{};
    Shader shader{};
    Font font{};
    bool ready = false;
    bool fontIsDefault = true;

    int locResolution = -1;
    int locTime = -1;
    int locDamage = -1;
    int locFlash = -1;
    int locFisheye = -1;
    int locGrain = -1;
    int locHurt = -1;
    int locVignette = -1;
    int locLean = -1;

    void init(int width, int height);
    void unload();

    void begin();
    void end(const Game& g, int width, int height);

    void drawHud(const Game& g, int width, int height);
};
