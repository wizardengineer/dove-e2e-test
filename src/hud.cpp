#include "hud.h"

#include <cmath>

// ---------------------------------------------------------------------------
// The overlay is laid out in "design pixels" for a 1280x720 window and scaled
// by the smaller of the two axis factors, so resizing never overlaps text.
// Everything is drawn with the default font, so nothing is loaded per frame.
// ---------------------------------------------------------------------------

namespace {

constexpr int kChainShown   = 6;   // trick names listed under the multiplier
constexpr float kPopupTime  = 1.2f; // seconds the centre popup lives
constexpr float kUrgentTime = 15.0f; // timer turns red below this

const Color kInk  = Color{244, 246, 250, 255};
const Color kDim  = Color{208, 214, 226, 195};
const Color kWarm = Color{255, 196, 64, 255};
const Color kCold = Color{120, 200, 255, 255};
const Color kRed  = Color{226, 62, 54, 255};

float FitScale() {
    const float w = (float)GetScreenWidth();
    const float h = (float)GetScreenHeight();
    const float s = w / 1280.0f < h / 720.0f ? w / 1280.0f : h / 720.0f;
    return Clampf(s, 0.5f, 2.5f);
}

int TextSize(float px) {
    const int s = (int)std::lround(px);
    return s < 6 ? 6 : s;
}

int Px(float v) { return (int)std::lround(v); }

unsigned char Alpha01(float a) {
    return (unsigned char)std::lround(Clamp01(a) * 255.0f);
}

void Text(const char* t, float x, float y, int size, Color c) {
    DrawText(t, Px(x), Px(y), size, c);
}

void TextRight(const char* t, float right, float y, int size, Color c) {
    Text(t, right - (float)MeasureText(t, size), y, size, c);
}

void TextCentre(const char* t, float cx, float y, int size, Color c) {
    Text(t, cx - (float)MeasureText(t, size) * 0.5f, y, size, c);
}

void Rect(float x, float y, float w, float h, Color c) {
    DrawRectangle(Px(x), Px(y), Px(w), Px(h), c);
}

const char* StateName(const Skater& sk) {
    switch (sk.state) {
        case SkaterState::Bailed:   return "BAIL";
        case SkaterState::Grinding: return "GRIND";
        case SkaterState::Manual:   return "MANUAL";
        case SkaterState::Airborne: return sk.airTime < 0.3f ? "OLLIE" : "AIR";
        case SkaterState::Grounded: return sk.pushing ? "PUSH" : "ROLL";
    }
    return "ROLL";
}

void DrawScoreBlock(float s, int total, int banked) {
    const float m = 24.0f * s;
    float y = m;
    Text("SCORE", m, y, TextSize(20.0f * s), kDim);
    y += 22.0f * s;
    Text(TextFormat("%d", total), m, y, TextSize(58.0f * s), kInk);
    y += 64.0f * s;
    Text(TextFormat("BANKED %d", banked), m, y, TextSize(18.0f * s), kDim);
}

void DrawComboPanel(const ScoreSystem& score, float s, int screenW) {
    const float m      = 24.0f * s;
    const float right  = (float)screenW - m;
    const float panelW = 300.0f * s;
    const float top    = m;
    const bool alive   = score.ComboActive();

    // Multiplier: warm and pulsing while the chain is live, grey once it dies.
    const float pulse = alive ? 1.0f + 0.05f * std::sin((float)GetTime() * 10.0f) : 1.0f;
    const Color warm   = alive ? kWarm : Color{150, 152, 160, 200};

    TextRight("MULTIPLIER", right, top, TextSize(18.0f * s), kDim);
    TextRight(TextFormat("x%.1f", score.Multiplier()), right,
              top + 20.0f * s, TextSize(46.0f * s * pulse), warm);
    TextRight(TextFormat("%d PTS", score.ComboScore()), right,
              top + 76.0f * s, TextSize(22.0f * s), alive ? kInk : kDim);

    // Chain, newest first; the newest name is the highlighted one.
    const std::vector<std::string>& chain = score.Chain();
    const int count = (int)chain.size();
    float y = top + 106.0f * s;
    for (int i = 0; i < kChainShown && i < count; ++i) {
        const std::string& name = chain[(size_t)(count - 1 - i)];
        const bool newest = (i == 0);
        const Color c = newest ? kWarm : Color{200, 206, 218, (unsigned char)(170 - i * 20)};
        TextRight(name.c_str(), right, y, TextSize((newest ? 19.0f : 16.0f) * s), c);
        y += 19.0f * s;
    }

    // Thin combo-window bar, at a fixed spot so the panel never jumps.
    const float barY = top + 108.0f * s + (float)kChainShown * 19.0f * s;
    const float barH = 6.0f * s;
    Rect(right - panelW, barY, panelW, barH, Color{0, 0, 0, 120});
    Rect(right - panelW, barY, panelW * score.ComboTimer01(), barH,
         alive ? kWarm : Color{130, 134, 142, 160});
}

void DrawTimer(float s, int screenW, int screenH, float timeLeft) {
    const float cx   = (float)screenW * 0.5f;
    const float barW = 320.0f * s;
    const float barH = 8.0f * s;
    const float barY = (float)screenH - 34.0f * s;

    int secs = (int)std::ceil(timeLeft);
    if (secs < 0) secs = 0;
    const bool urgent = timeLeft < kUrgentTime;

    TextCentre(TextFormat("%02d:%02d", secs / 60, secs % 60), cx, barY - 28.0f * s,
               TextSize(22.0f * s), urgent ? kRed : kInk);

    Rect(cx - barW * 0.5f, barY, barW, barH, Color{0, 0, 0, 120});
    const float fill = Clamp01(timeLeft / kSessionTime);
    Rect(cx - barW * 0.5f, barY, barW * fill, barH, urgent ? kRed : kCold);
}

void DrawBalance(const Skater& sk, float s, int screenW, int screenH) {
    if (sk.state != SkaterState::Grinding && sk.state != SkaterState::Manual) return;

    const float cx   = (float)screenW * 0.5f;
    const float barW = 280.0f * s;
    const float barH = 14.0f * s;
    const float y    = (float)screenH - 92.0f * s;
    const float x    = cx - barW * 0.5f;
    const float b    = Clampf(sk.balance, -1.0f, 1.0f);

    Rect(x, y, barW, barH, Color{18, 20, 26, 170});
    Rect(x, y, barW * 0.15f, barH, Color{200, 50, 45, 195});                    // fail left
    Rect(x + barW * 0.85f, y, barW * 0.15f, barH, Color{200, 50, 45, 195});      // fail right
    Rect(x + barW * 0.44f, y, barW * 0.12f, barH, Color{70, 200, 120, 195});     // sweet spot

    const float nx = x + barW * 0.5f + b * barW * 0.5f;
    const bool tipping = std::fabs(b) > 0.85f;
    Rect(nx - 2.0f * s, y - 5.0f * s, 4.0f * s, barH + 10.0f * s, tipping ? kRed : kInk);

    TextCentre(sk.state == SkaterState::Grinding ? "BALANCE  GRIND" : "BALANCE  MANUAL",
               cx, y - 20.0f * s, TextSize(14.0f * s), kDim);
}

void DrawStatus(const Skater& sk, float s, int screenH) {
    const float m = 24.0f * s;
    float y = (float)screenH - m - 14.0f * s;

    Text("drag mouse or J/K/L/I while airborne to flip", m, y, TextSize(13.0f * s), kDim);
    y -= 18.0f * s;
    Text("WASD push/carve   SPACE ollie   SHIFT manual   CTRL catch grinds",
         m, y, TextSize(13.0f * s), kDim);
    y -= 28.0f * s;
    Text(TextFormat("%.0f km/h", std::fabs(sk.speed) * 3.6f), m, y,
         TextSize(18.0f * s), kInk);
    y -= 34.0f * s;

    const bool bailed = sk.state == SkaterState::Bailed;
    Text(StateName(sk), m, y, TextSize(26.0f * s), bailed ? kRed : kWarm);
}

// lastPoints comes from the caller, which is the one allowed to read it.
void DrawPopup(const ScoreSystem& score, int lastPoints, float s, int screenW, int screenH) {
    const char* name = score.LastTrick();
    if (name == nullptr || *name == '\0') return;

    const float age = score.LastTrickAge();
    if (age < 0.0f || age > kPopupTime) return;

    const float t = Clamp01(age / kPopupTime);
    const float a = Clamp01((1.0f - t) * 1.6f); // hold, then fade out

    const float cx = (float)screenW * 0.5f;
    const float y  = (float)screenH * 0.30f - 46.0f * s * t; // rises as it ages
    const Color c  = Color{255, 255, 255, Alpha01(a)};

    TextCentre(name, cx, y, TextSize(40.0f * s), c);
    if (lastPoints > 0) {
        TextCentre(TextFormat("+%d", lastPoints), cx, y + 46.0f * s,
                   TextSize(24.0f * s), Color{255, 196, 64, Alpha01(a)});
    }
}

void DrawBailVignette(const ScoreSystem& score, int screenW, int screenH) {
    const float f = score.BailFlash();
    if (f <= 0.001f) return;

    const Color edge  = Color{190, 22, 20, (unsigned char)std::lround(Clamp01(f) * 170.0f)};
    const Color clear = Color{190, 22, 20, 0};

    const int w = screenW;
    const int h = screenH;
    const int bandH = (int)((float)h * 0.42f);
    const int bandW = (int)((float)w * 0.34f);

    DrawRectangleGradientV(0, 0, w, bandH, edge, clear);
    DrawRectangleGradientV(0, h - bandH, w, bandH, clear, edge);
    DrawRectangleGradientH(0, 0, bandW, h, edge, clear);
    DrawRectangleGradientH(w - bandW, 0, bandW, h, clear, edge);
}

} // namespace

void Hud::Draw(const ScoreSystem& score, const Skater& sk, float timeLeft) {
    const int w = GetScreenWidth();
    const int h = GetScreenHeight();
    if (w <= 0 || h <= 0) return;

    const float s = FitScale();

    DrawScoreBlock(s, score.TotalScore(), score.BankedScore());
    DrawComboPanel(score, s, w);
    DrawTimer(s, w, h, timeLeft);
    DrawBalance(sk, s, w, h);
    DrawStatus(sk, s, h);
    DrawPopup(score, score.lastTrickPoints, s, w, h);
    DrawBailVignette(score, w, h);
}

void Hud::DrawGameOver(int finalScore, int bestScore) {
    const int w = GetScreenWidth();
    const int h = GetScreenHeight();
    if (w <= 0 || h <= 0) return;

    const float s = FitScale();
    const float cx = (float)w * 0.5f;

    DrawRectangle(0, 0, w, h, Color{8, 10, 16, 216});

    float y = (float)h * 0.28f;
    TextCentre("SESSION OVER", cx, y, TextSize(64.0f * s), kInk);
    y += 92.0f * s;
    TextCentre(TextFormat("FINAL SCORE %d", finalScore), cx, y, TextSize(32.0f * s), kWarm);
    y += 46.0f * s;
    TextCentre(TextFormat("BEST %d", bestScore), cx, y, TextSize(24.0f * s), kDim);
    TextCentre("R - ride again, ESC - quit", cx, (float)h * 0.72f,
               TextSize(22.0f * s), kInk);
}
