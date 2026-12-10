#pragma once

#include "common.h"

#include <cstddef>
#include <string>
#include <vector>

// Combo scoring. Tricks feed a chain; the chain is multiplied and banked when
// the combo window runs out, and thrown away on a bail.
class ScoreSystem {
public:
    void Reset();

    // Called once per trick event, in the order the skater produced them.
    void AddEvent(const TrickEvent& e);

    // Advances the combo window and the HUD animations.
    void Update(float dt);

    int TotalScore() const;   // banked + live combo
    int BankedScore() const;
    int ComboScore() const;   // live points, before the multiplier
    float Multiplier() const; // 1.0 .. 10.0
    int TrickCount() const;
    bool ComboActive() const;

    // 1.0 right after a trick, falling to 0.0 as the combo window expires.
    float ComboTimer01() const;

    const std::vector<std::string>& Chain() const;
    const char* LastTrick() const;
    float LastTrickAge() const; // seconds since the last trick popup
    float BailFlash() const;    // 1.0 right after a bail, fading to 0

private:
    // The HUD popup shows the last trick's points; it reads this directly so
    // the frozen public interface does not have to grow a getter.
    friend class Hud;

    static constexpr float kComboWindow = 2.0f;   // seconds a chain survives
    static constexpr float kBailFlashTime = 1.0f; // seconds the flash lasts
    static constexpr std::size_t kChainCap = 12;  // trick names kept for the HUD

    int banked = 0;
    int comboPoints = 0;
    int tricks = 0;          // non-continuesChain events in the live chain
    float comboTimer = 0.0f; // seconds left in the combo window
    std::vector<std::string> chain;
    std::string lastTrick;
    int lastTrickPoints = 0;
    float lastTrickAge = 999.0f;
    float bailFlash = 0.0f;
};
