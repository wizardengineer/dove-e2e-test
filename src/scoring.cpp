#include "scoring.h"

#include <cmath>

namespace {
// Longest multiplier the chain can reach; it caps out at ten clean tricks.
constexpr float kMaxMultiplier = 10.0f;
} // namespace

void ScoreSystem::Reset() {
    banked = 0;
    comboPoints = 0;
    tricks = 0;
    comboTimer = 0.0f;
    chain.clear();
    lastTrick.clear();
    lastTrickPoints = 0;
    lastTrickAge = 999.0f;
    bailFlash = 0.0f;
}

void ScoreSystem::AddEvent(const TrickEvent& e) {
    if (e.bail) {
        // A bail throws the live combo away instead of banking it, and the
        // popup of the trick just lost must not linger over the wipe.
        comboPoints = 0;
        tricks = 0;
        comboTimer = 0.0f;
        chain.clear();
        lastTrick = "Bail";
        lastTrickPoints = 0;
        lastTrickAge = 0.0f;
        bailFlash = 1.0f;
        return;
    }

    comboTimer = kComboWindow;
    comboPoints += e.points;

    lastTrick = (e.name != nullptr && *e.name != '\0') ? e.name : "TRICK";
    lastTrickPoints = e.points;
    lastTrickAge = 0.0f;

    if (!e.continuesChain) ++tricks;

    // Grind and manual ticks repeat the same name every few frames; only the
    // first of a run goes into the list so real tricks are not pushed out.
    const bool repeatedTick =
        e.continuesChain && !chain.empty() && chain.back() == lastTrick;
    if (!repeatedTick) {
        chain.push_back(lastTrick);
        if (chain.size() > kChainCap) chain.erase(chain.begin());
    }
}

void ScoreSystem::Update(float dt) {
    if (dt < 0.0f) dt = 0.0f;

    lastTrickAge += dt;

    if (bailFlash > 0.0f) {
        bailFlash -= dt / kBailFlashTime;
        if (bailFlash < 0.0f) bailFlash = 0.0f;
    }

    if (comboTimer <= 0.0f) return;

    comboTimer -= dt;
    if (comboTimer > 0.0f) return;

    // Window closed: bank the multiplied combo and start a fresh chain.
    comboTimer = 0.0f;
    if (chain.empty() && comboPoints == 0) return;

    banked += (int)std::lround(comboPoints * (double)Multiplier());
    comboPoints = 0;
    tricks = 0;
    chain.clear();
}

int ScoreSystem::TotalScore() const {
    return banked + (int)std::lround(comboPoints * (double)Multiplier());
}

int ScoreSystem::BankedScore() const { return banked; }

int ScoreSystem::ComboScore() const { return comboPoints; }

float ScoreSystem::Multiplier() const {
    if (tricks <= 1) return 1.0f;
    const float m = 1.0f + 0.5f * (float)(tricks - 1);
    return m > kMaxMultiplier ? kMaxMultiplier : m;
}

int ScoreSystem::TrickCount() const { return tricks; }

bool ScoreSystem::ComboActive() const {
    return comboTimer > 0.0f && (!chain.empty() || comboPoints != 0);
}

float ScoreSystem::ComboTimer01() const {
    return Clamp01(comboTimer / kComboWindow);
}

const std::vector<std::string>& ScoreSystem::Chain() const { return chain; }

const char* ScoreSystem::LastTrick() const { return lastTrick.c_str(); }

float ScoreSystem::LastTrickAge() const { return lastTrickAge; }

float ScoreSystem::BailFlash() const { return bailFlash; }
