#pragma once

#include "common.h"
#include "scoring.h"
#include "skater.h"

// All 2D overlay drawing: score, combo, timer, trick popups, balance meter.
class Hud {
public:
    void Draw(const ScoreSystem& score, const Skater& sk, float timeLeft);
    void DrawGameOver(int finalScore, int bestScore);
};
