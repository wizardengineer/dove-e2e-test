#include "postfx.h"

#include <cmath>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <string>

namespace
{
const char* kVertexShader = R"(#version 330
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
uniform mat4 mvp;
out vec2 fragTexCoord;
out vec4 fragColor;
void main()
{
    fragTexCoord = vertexTexCoord;
    fragColor = vertexColor;
    gl_Position = mvp*vec4(vertexPosition, 1.0);
}
)";

const char* kFragmentShader = R"(#version 330
in vec2 fragTexCoord;
in vec4 fragColor;
uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform vec2 resolution;
uniform float uTime;
uniform float uDamage;
uniform float uFlash;
uniform float uFisheye;
uniform float uGrain;
uniform float uHurt;
uniform float uVignette;
uniform float uLean;
out vec4 finalColor;

float hash12(vec2 p)
{
    vec3 p3 = fract(vec3(p.xyx)*0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y)*p3.z);
}

float valueNoise(vec2 p)
{
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f*f*(3.0 - 2.0*f);
    float a = hash12(i);
    float b = hash12(i + vec2(1.0, 0.0));
    float c = hash12(i + vec2(0.0, 1.0));
    float d = hash12(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

vec3 scene(vec2 uv)
{
    return texture(texture0, uv).rgb;
}

void main()
{
    vec2 uv = fragTexCoord;
    vec2 centered = uv - 0.5;
    float aspect = resolution.x/resolution.y;
    vec2 p = centered*vec2(aspect, 1.0);
    float radius = length(p);
    float radius2 = radius*radius;

    // Wide-angle sensor curvature (barrel / fisheye)
    float bend = (0.075 + 0.16*radius2)*uFisheye;
    vec2 duv = 0.5 + centered*(1.0 - bend*radius2);

    // Handheld sensor micro-movement and lean parallax
    duv.x += (0.00045*sin(uv.y*9.0 + uTime*1.3) + 0.00035*sin(uTime*0.7))*uFisheye;
    duv.y += (0.00030*sin(uv.x*7.0 + uTime*1.9))*uFisheye;
    duv.x += uLean*0.0022*(0.35 + radius);

    // Radial chromatic aberration
    vec2 caDir = normalize(vec2(centered.x*aspect, centered.y) + vec2(1e-6));
    float ca = (0.00055 + 0.0032*radius)*uFisheye;
    vec3 col;
    col.r = scene(duv + caDir*ca).r;
    col.g = scene(duv).g;
    col.b = scene(duv - caDir*ca).b;

    // Cheap bloom: gather bright pixels around the sample
    vec2 texel = 1.0/resolution;
    vec3 bloom = vec3(0.0);
    bloom += max(scene(duv + vec2( 2.5,  0.0)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2(-2.5,  0.0)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2( 0.0,  2.5)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2( 0.0, -2.5)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2( 1.8,  1.8)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2(-1.8,  1.8)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2( 1.8, -1.8)*texel) - 0.58, 0.0);
    bloom += max(scene(duv + vec2(-1.8, -1.8)*texel) - 0.58, 0.0);
    col += bloom*0.045;

    // Colour grade: lifted teal shadows, slightly warm highlights
    float luma = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(luma), col, 1.06);
    col += vec3(0.012, 0.021, 0.027)*(1.0 - smoothstep(0.0, 0.45, luma));
    col *= vec3(1.025, 1.0, 0.975);
    col = (col - 0.5)*1.055 + 0.5;

    // Sensor exposure flicker
    col *= 1.0 + 0.011*sin(uTime*8.3) + 0.005*sin(uTime*19.7);

    // Film grain, refreshed at 24 Hz like a capture sensor
    float tick = floor(uTime*24.0);
    float grainHi = hash12(uv*resolution*0.73 + tick*vec2(17.0, 29.0));
    float grainLo = valueNoise(uv*resolution*0.115 + tick*0.31);
    float grain = (grainHi - 0.5)*0.10 + (grainLo - 0.5)*0.035;
    col += grain*uGrain*(0.55 + 0.55*(1.0 - luma));

    // Subtle interlaced scanline
    col *= 0.988 + 0.012*sin(uv.y*resolution.y*1.45);

    // Muzzle flash exposure
    col += uFlash*vec3(1.0, 0.93, 0.80)*0.22;

    // Damage and hurt tinting from the edges
    float edge = smoothstep(0.22, 0.78, radius);
    col = mix(col, vec3(0.40, 0.018, 0.012), uDamage*edge*0.80);
    col = mix(col, vec3(0.50, 0.04, 0.02), uHurt*edge*0.55);

    // Lens vignette and rim falloff
    float vig = smoothstep(1.08, 0.26, radius);
    col *= mix(1.0 - 0.70*uVignette, 1.0, vig);
    col *= 1.0 - 0.16*smoothstep(0.48, 0.82, radius);

    // Slight contrast crush for the bodycam look
    col = clamp(col, 0.0, 1.0);
    col = pow(col, vec3(0.97));

    finalColor = vec4(col, 1.0);
}
)";

Color TextColor(int r, int g, int b, int a = 255) { return Color{(unsigned char)r, (unsigned char)g, (unsigned char)b, (unsigned char)a}; }

const Color kInk = TextColor(232, 236, 230, 235);
const Color kDim = TextColor(178, 186, 180, 190);
const Color kFaint = TextColor(150, 158, 152, 140);
const Color kRed = TextColor(224, 62, 44, 240);
const Color kAmber = TextColor(226, 168, 62, 230);
const Color kGreen = TextColor(128, 208, 138, 220);

void DrawMono(const Font& font, const char* text, float x, float y, float size, float spacing, Color color)
{
    DrawTextEx(font, text, Vector2{x, y}, size, spacing, color);
}

void DrawMonoShadow(const Font& font, const char* text, float x, float y, float size, float spacing, Color color)
{
    DrawTextEx(font, text, Vector2{x + size * 0.05f, y + size * 0.05f}, size, spacing, Color{0, 0, 0, 170});
    DrawTextEx(font, text, Vector2{x, y}, size, spacing, color);
}

float MonoWidth(const Font& font, const char* text, float size, float spacing)
{
    return MeasureTextEx(font, text, size, spacing).x;
}

void AlignRight(const Font& font, const char* text, float right, float y, float size, float spacing, Color color,
                bool shadow = true)
{
    float x = right - MonoWidth(font, text, size, spacing);
    if (shadow) DrawMonoShadow(font, text, x, y, size, spacing, color);
    else DrawMono(font, text, x, y, size, spacing, color);
}

void DrawBatteryIcon(float x, float y, float sc, float level, Color color)
{
    float bw = 27.0f * sc;
    float bh = 12.0f * sc;
    DrawRectangleLinesEx(Rectangle{x, y, bw, bh}, 1.2f * sc, color);
    DrawRectangle((int)(x + bw), (int)(y + bh * 0.3f), (int)(2.4f * sc), (int)(bh * 0.4f), color);
    float fill = (bw - 4.0f * sc) * Clampf(level, 0.0f, 1.0f);
    DrawRectangle((int)(x + 2.0f * sc), (int)(y + 2.0f * sc), (int)fill, (int)(bh - 4.0f * sc), color);
}

void DrawSignalBars(float x, float y, float sc, Color color)
{
    for (int i = 0; i < 4; i++)
    {
        float bh = (4.0f + i * 3.0f) * sc;
        DrawRectangle((int)(x + i * 4.5f * sc), (int)(y - bh), (int)(2.6f * sc), (int)bh, color);
    }
}

void DrawCrosshair(const Game& g, float cx, float cy, float sc)
{
    if (!g.player.alive) return;

    float ads = Clampf(g.weapon.ads, 0.0f, 1.0f);
    float moveSpread = g.player.speedSmooth * 0.9f;
    float gap = (6.0f + g.weapon.bloom * 700.0f + moveSpread) * sc * (1.0f - 0.55f * ads);
    float len = (4.0f + 1.5f * ads) * sc;
    Color color = TextColor(235, 238, 230, (unsigned char)(150 + 60 * ads));

    DrawRectangle((int)(cx - 1 * sc), (int)(cy - 1 * sc), (int)(2 * sc), (int)(2 * sc), color);

    const float dirs[4][2] = {{0, -1}, {0, 1}, {-1, 0}, {1, 0}};
    for (int i = 0; i < 4; i++)
    {
        float dx = dirs[i][0];
        float dy = dirs[i][1];
        Vector2 a{cx + dx * gap, cy + dy * gap};
        Vector2 b{cx + dx * (gap + len), cy + dy * (gap + len)};
        DrawLineEx(a, b, 1.2f * sc, color);
    }
}

void DrawDamageMarks(const Game& g, float cx, float cy, float sc)
{
    for (const DamageMark& mark : g.damageMarks)
    {
        float alpha = Clampf(mark.life / 1.2f, 0.0f, 1.0f);
        if (alpha <= 0.0f) continue;
        float dx = std::sin(mark.angle);
        float dy = -std::cos(mark.angle);
        Color color = mark.kill ? TextColor(255, 92, 70, (unsigned char)(220 * alpha))
                                : TextColor(222, 74, 54, (unsigned char)(200 * alpha));
        for (int i = 0; i < 3; i++)
        {
            float r0 = (74.0f + i * 7.0f) * sc;
            float r1 = r0 + 13.0f * sc;
            DrawLineEx(Vector2{cx + dx * r0, cy + dy * r0}, Vector2{cx + dx * r1, cy + dy * r1}, 2.2f * sc, color);
        }
    }
}

void DrawVitals(const Game& g, const Font& font, float x, float y, float sc)
{
    int health = g.player.health;
    float frac = Clampf(health / 100.0f, 0.0f, 1.0f);
    Color healthColor = frac > 0.6f ? kGreen : (frac > 0.3f ? kAmber : kRed);

    DrawMono(font, "VITALS", x, y, 11 * sc, 1.5f * sc, kFaint);
    float barX = x + 52 * sc;
    float barW = 92 * sc;
    float barY = y + 3 * sc;
    DrawRectangle((int)barX, (int)barY, (int)barW, (int)(5 * sc), Color{40, 48, 46, 200});
    DrawRectangle((int)barX, (int)barY, (int)(barW * frac), (int)(5 * sc), healthColor);
    for (int i = 1; i < 10; i++)
    {
        DrawRectangle((int)(barX + barW * i / 10.0f), (int)barY, 1, (int)(5 * sc), Color{16, 20, 18, 180});
    }

    int bpm = 74 + (int)(4.0f * std::sin(g.time * 1.3f)) + (health < 50 ? 22 : 0);
    DrawMono(font, TextFormat("HR %03d", bpm), x, y + 14 * sc, 11 * sc, 1.2f * sc, kDim);

    // Tiny EKG trace
    float ex = x + 52 * sc;
    float ey = y + 21 * sc;
    Vector2 prev{ex, ey};
    for (int i = 1; i <= 20; i++)
    {
        float t = (float)i / 20.0f;
        float pulse = std::fabsf(std::sinf((t * 7.0f + g.time * 1.9f) * 3.14159f));
        float spike = 0.0f;
        float pos = std::fmod(t * 7.0f + g.time * 1.9f, 1.0f);
        if (pos > 0.42f && pos < 0.52f) spike = 7.0f * (1.0f - std::fabsf(pos - 0.47f) / 0.05f);
        Vector2 point{ex + t * 92 * sc, ey - spike * sc - pulse * 1.2f * sc};
        DrawLineEx(prev, point, 1.0f * sc, TextColor(healthColor.r, healthColor.g, healthColor.b, 150));
        prev = point;
    }
}

void DrawAmmo(const Game& g, const Font& font, float right, float bottom, float sc)
{
    const Weapon& w = g.weapon;
    float y = bottom - 62 * sc;

    Color magColor = w.mag <= 5 ? kRed : kInk;
    const char* magText = TextFormat("%02d", w.mag);
    float size = 46 * sc;
    float spacing = 2 * sc;
    float magW = MonoWidth(font, magText, size, spacing);
    DrawMonoShadow(font, magText, right - magW, y, size, spacing, magColor);

    const char* reserveText = TextFormat("/ %03d", w.reserve);
    float rSize = 17 * sc;
    float rW = MonoWidth(font, reserveText, rSize, 1.0f * sc);
    DrawMonoShadow(font, reserveText, right - rW, y + 24 * sc, rSize, 1.0f * sc, kDim);

    DrawMono(font, "MK-18  5.56 NATO", right - MonoWidth(font, "MK-18  5.56 NATO", 12 * sc, 1.2f * sc), y + 48 * sc,
             12 * sc, 1.2f * sc, kFaint);
    DrawMono(font, w.mag == 0 ? "EMPTY" : (w.ads > 0.5f ? "ADS" : "STANDBY"),
             right - MonoWidth(font, w.mag == 0 ? "EMPTY" : (w.ads > 0.5f ? "ADS" : "STANDBY"), 10 * sc, 1.2f * sc),
             y + 64 * sc, 10 * sc, 1.2f * sc, w.mag == 0 ? kRed : kFaint);

    if (w.reloading)
    {
        float progress = 1.0f - Clampf(w.reloadTimer / WEAPON_RELOAD_TIME, 0.0f, 1.0f);
        float barW = 150 * sc;
        float barX = right - barW;
        float barY = y + 80 * sc;
        DrawRectangle((int)barX, (int)barY, (int)barW, (int)(4 * sc), Color{38, 42, 40, 210});
        DrawRectangle((int)barX, (int)barY, (int)(barW * progress), (int)(4 * sc), kAmber);
        DrawMono(font, "RELOADING", barX, barY + 7 * sc, 10 * sc, 1.5f * sc, kAmber);
    }
    else if (w.mag <= 5)
    {
        float pulse = 0.5f + 0.5f * std::sinf(g.time * 9.0f);
        DrawMono(font, "RELOAD [R]", right - MonoWidth(font, "RELOAD [R]", 12 * sc, 1.5f * sc), y + 82 * sc, 12 * sc,
                 1.5f * sc, TextColor(236, 84, 62, (unsigned char)(150 + 100 * pulse)));
    }
}

} // namespace

void PostFX::init(int width, int height)
{
    target = LoadRenderTexture(width, height);
    SetTextureFilter(target.texture, TEXTURE_FILTER_BILINEAR);

    shader = LoadShaderFromMemory(kVertexShader, kFragmentShader);
    ready = (shader.id != 0);

    locResolution = GetShaderLocation(shader, "resolution");
    locTime = GetShaderLocation(shader, "uTime");
    locDamage = GetShaderLocation(shader, "uDamage");
    locFlash = GetShaderLocation(shader, "uFlash");
    locFisheye = GetShaderLocation(shader, "uFisheye");
    locGrain = GetShaderLocation(shader, "uGrain");
    locHurt = GetShaderLocation(shader, "uHurt");
    locVignette = GetShaderLocation(shader, "uVignette");
    locLean = GetShaderLocation(shader, "uLean");

    const char* candidates[] = {
        "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "C:/Windows/Fonts/consola.ttf",
    };

    fontIsDefault = true;
    for (const char* path : candidates)
    {
        if (!FileExists(path)) continue;
        Font loaded = LoadFontEx(path, 72, nullptr, 0);
        if (loaded.texture.id != 0 && loaded.glyphCount > 0)
        {
            font = loaded;
            SetTextureFilter(font.texture, TEXTURE_FILTER_BILINEAR);
            fontIsDefault = false;
            break;
        }
    }
    if (fontIsDefault) font = GetFontDefault();
}

void PostFX::unload()
{
    if (target.id != 0) UnloadRenderTexture(target);
    if (shader.id != 0) UnloadShader(shader);
    if (!fontIsDefault && font.texture.id != 0) UnloadFont(font);
    target = RenderTexture2D{};
    shader = Shader{};
}

void PostFX::begin()
{
    BeginTextureMode(target);
    ClearBackground(Color{7, 9, 11, 255});
}

void PostFX::end(const Game& g, int width, int height)
{
    EndTextureMode();

    BeginDrawing();
    ClearBackground(BLACK);

    float time = g.elapsed;
    float damage = Clampf(1.0f - g.player.health / 100.0f, 0.0f, 1.0f) * 0.85f;
    float flash = Clampf(g.screenFlash, 0.0f, 1.0f);
    float fisheye = 1.0f;
    float grain = 0.62f + 0.35f * Clampf(g.player.hurt, 0.0f, 1.0f);
    float hurt = Clampf(g.player.hurt, 0.0f, 1.0f);
    float vignette = 0.82f;
    float lean = Clampf(g.player.lean, -1.0f, 1.0f);
    Vector2 resolution{(float)target.texture.width, (float)target.texture.height};

    if (shader.id != 0)
    {
        SetShaderValue(shader, locResolution, &resolution, SHADER_UNIFORM_VEC2);
        SetShaderValue(shader, locTime, &time, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locDamage, &damage, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locFlash, &flash, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locFisheye, &fisheye, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locGrain, &grain, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locHurt, &hurt, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locVignette, &vignette, SHADER_UNIFORM_FLOAT);
        SetShaderValue(shader, locLean, &lean, SHADER_UNIFORM_FLOAT);
    }

    BeginShaderMode(shader);
    DrawTexturePro(target.texture,
                   Rectangle{0, 0, (float)target.texture.width, -(float)target.texture.height},
                   Rectangle{0, 0, (float)width, (float)height}, Vector2{0, 0}, 0.0f, WHITE);
    EndShaderMode();

    drawHud(g, width, height);
}

void PostFX::drawHud(const Game& g, int width, int height)
{
    float sc = (float)height / 810.0f;
    float w = (float)width;
    float h = (float)height;

    // Readability gradients
    DrawRectangleGradientV(0, 0, width, (int)(104 * sc), Color{0, 0, 0, 120}, Color{0, 0, 0, 0});
    DrawRectangleGradientV(0, height - (int)(150 * sc), width, (int)(150 * sc), Color{0, 0, 0, 0},
                           Color{0, 0, 0, 155});

    // ------------------------------------------------------------------
    // Top-left branding block
    // ------------------------------------------------------------------
    float x = 28 * sc;
    float y = 24 * sc;

    DrawRectangle((int)x, (int)y + (int)(2 * sc), (int)(15 * sc), (int)(15 * sc), TextColor(236, 238, 230, 230));
    DrawRectangle((int)(x + 5 * sc), (int)(y + 7 * sc), (int)(5 * sc), (int)(5 * sc), TextColor(16, 18, 18, 255));

    DrawMonoShadow(font, "AXON BODY 4", x + 23 * sc, y - 2 * sc, 22 * sc, 1.6f * sc, kInk);
    DrawMono(font, "BODYCAM // EVIDENCE CAPTURE", x + 23 * sc, y + 22 * sc, 10 * sc, 1.2f * sc, kFaint);

    DrawMono(font, "CAM 04", x + 23 * sc, y + 38 * sc, 11 * sc, 1.4f * sc, kDim);
    DrawBatteryIcon(x + 76 * sc, y + 39 * sc, sc, 0.78f, kDim);
    DrawMono(font, "78%", x + 109 * sc, y + 38 * sc, 10 * sc, 1.0f * sc, kFaint);
    DrawMono(font, "LTE", x + 136 * sc, y + 38 * sc, 10 * sc, 1.0f * sc, kFaint);
    DrawSignalBars(x + 154 * sc, y + 47 * sc, sc, kDim);
    DrawMono(font, "GPS 37.7759N 122.4217W", x + 23 * sc, y + 53 * sc, 9 * sc, 0.8f * sc, TextColor(150, 158, 152, 120));

    // ------------------------------------------------------------------
    // Top-right recording block
    // ------------------------------------------------------------------
    float right = w - 28 * sc;
    bool recOn = std::fmod(g.elapsed, 1.0) < 0.62f;
    float recSize = 20 * sc;
    const char* recText = "REC";
    float recW = MonoWidth(font, recText, recSize, 1.6f * sc);
    AlignRight(font, recText, right, y, recSize, 1.6f * sc, kInk, false);
    if (recOn) DrawCircle((int)(right - recW - 14 * sc), (int)(y + 10 * sc), 5 * sc, kRed);

    int totalFrames = (int)(g.elapsed * 24.0f);
    int frames = totalFrames % 24;
    int seconds = (totalFrames / 24) % 60;
    int minutes = (totalFrames / (24 * 60)) % 60;
    int hours = (totalFrames / (24 * 3600)) % 100;
    const char* timecode = TextFormat("%02d:%02d:%02d:%02d", hours, minutes, seconds, frames);
    AlignRight(font, timecode, right, y + 24 * sc, 15 * sc, 1.3f * sc, kDim);

    AlignRight(font, "24 FPS   //   AUDIO ON", right, y + 42 * sc, 9 * sc, 1.2f * sc, kFaint);
    AlignRight(font, "AXON BODY 4", right, y + 56 * sc, 9 * sc, 1.2f * sc, TextColor(150, 158, 152, 100));

    // ------------------------------------------------------------------
    // Top-center objective
    // ------------------------------------------------------------------
    const char* objective = TextFormat("HOSTILES REMAINING  %02d", g.hostilesLeft);
    float objW = MonoWidth(font, objective, 11 * sc, 1.6f * sc);
    DrawRectangle((int)(w * 0.5f - objW * 0.5f - 12 * sc), (int)(22 * sc), (int)(objW + 24 * sc), (int)(22 * sc),
                  Color{8, 12, 12, 105});
    DrawMono(font, objective, w * 0.5f - objW * 0.5f, 27 * sc, 11 * sc, 1.6f * sc,
             g.hostilesLeft <= 2 ? kAmber : kDim);
    DrawRectangle((int)(w * 0.5f - 42 * sc), (int)(45 * sc), (int)(84 * sc), 1, Color{190, 198, 190, 60});

    // ------------------------------------------------------------------
    // Bottom-left identity, timestamp and vitals
    // ------------------------------------------------------------------
    float bottom = h - 30 * sc;

    std::time_t now = std::time(nullptr);
    std::tm local{};
    localtime_r(&now, &local);
    char stamp[64] = {0};
    std::strftime(stamp, sizeof(stamp), "%Y-%m-%d  %H:%M:%S", &local);

    DrawMonoShadow(font, stamp, x, bottom - 57 * sc, 16 * sc, 1.4f * sc, kInk);
    DrawMono(font, "BAY 3 // WAREHOUSE 07", x, bottom - 37 * sc, 10 * sc, 1.3f * sc, kDim);
    DrawMono(font, "OFFICER 117 // SHIFT 2", x, bottom - 24 * sc, 9 * sc, 1.1f * sc, kFaint);
    DrawVitals(g, font, x, bottom + 2 * sc, sc);

    // ------------------------------------------------------------------
    // Bottom-right ammo
    // ------------------------------------------------------------------
    DrawAmmo(g, font, right, h - 26 * sc, sc);

    // ------------------------------------------------------------------
    // Center reticle, damage and hit feedback
    // ------------------------------------------------------------------
    float cx = w * 0.5f;
    float cy = h * 0.5f;
    DrawCrosshair(g, cx, cy, sc);
    DrawDamageMarks(g, cx, cy, sc);

    if (g.hitMarker > 0.0f)
    {
        float alpha = Clampf(g.hitMarker / 0.35f, 0.0f, 1.0f);
        Color color = g.lastKill ? TextColor(255, 58, 48, (unsigned char)(240 * alpha))
                                 : TextColor(244, 246, 238, (unsigned char)(220 * alpha));
        float inner = 6 * sc;
        float outer = (12 + (1.0f - alpha) * 7) * sc;
        for (int i = 0; i < 4; i++)
        {
            float sx = (i == 0 || i == 3) ? -1.0f : 1.0f;
            float sy = (i < 2) ? -1.0f : 1.0f;
            DrawLineEx(Vector2{cx + sx * inner, cy + sy * inner}, Vector2{cx + sx * outer, cy + sy * outer},
                       2.0f * sc, color);
        }
    }

    if (g.killFeed > 0.0f)
    {
        float alpha = Clampf(g.killFeed / 0.8f, 0.0f, 1.0f);
        const char* killText = "HOSTILE DOWN";
        float kSize = 14 * sc;
        float kW = MonoWidth(font, killText, kSize, 3 * sc);
        DrawMonoShadow(font, killText, cx - kW * 0.5f, cy + 74 * sc, kSize, 3 * sc,
                       TextColor(240, 226, 210, (unsigned char)(210 * alpha)));
        DrawRectangle((int)(cx - 34 * sc), (int)(cy + 96 * sc), (int)(68 * sc), 1,
                      TextColor(220, 90, 60, (unsigned char)(140 * alpha)));
    }

    if (g.weapon.reloading && g.player.alive)
    {
        float reloadSize = 11 * sc;
        const char* text = "RELOADING";
        float tw = MonoWidth(font, text, reloadSize, 2 * sc);
        DrawMono(font, text, cx - tw * 0.5f, cy + 46 * sc, reloadSize, 2 * sc, kAmber);
    }

    if (g.weapon.mag == 0 && !g.weapon.reloading && g.player.alive)
    {
        const char* text = "PRESS  R  TO  RELOAD";
        float size = 12 * sc;
        float tw = MonoWidth(font, text, size, 2 * sc);
        float pulse = 0.55f + 0.45f * std::sinf(g.time * 6.0f);
        DrawMono(font, text, cx - tw * 0.5f, cy + 42 * sc, size, 2 * sc,
                 TextColor(238, 92, 66, (unsigned char)(150 + 100 * pulse)));
    }

    // ------------------------------------------------------------------
    // Intro control hint
    // ------------------------------------------------------------------
    if (g.introTimer > 0.0f && !g.paused && !g.gameOver && !g.victory)
    {
        float alpha = Clampf(g.introTimer / 2.0f, 0.0f, 1.0f);
        const char* hint = "WASD MOVE   SHIFT SPRINT   Q/E LEAN   R RELOAD   RMB AIM";
        float size = 11 * sc;
        float tw = MonoWidth(font, hint, size, 1.4f * sc);
        DrawMono(font, hint, w * 0.5f - tw * 0.5f, h - 74 * sc, size, 1.4f * sc,
                 TextColor(214, 220, 212, (unsigned char)(150 * alpha)));
        const char* hint2 = "MOUSE LOOK   LMB FIRE   ESC PAUSE";
        float tw2 = MonoWidth(font, hint2, size, 1.4f * sc);
        DrawMono(font, hint2, w * 0.5f - tw2 * 0.5f, h - 59 * sc, size, 1.4f * sc,
                 TextColor(180, 188, 180, (unsigned char)(120 * alpha)));
    }

    // ------------------------------------------------------------------
    // States
    // ------------------------------------------------------------------
    if (g.paused)
    {
        DrawRectangle(0, 0, width, height, Color{4, 7, 8, 190});
        const char* title = "STANDBY";
        float titleSize = 42 * sc;
        float tw = MonoWidth(font, title, titleSize, 6 * sc);
        DrawMonoShadow(font, title, cx - tw * 0.5f, cy - 70 * sc, titleSize, 6 * sc, kInk);
        DrawRectangle((int)(cx - 90 * sc), (int)(cy - 18 * sc), (int)(180 * sc), 1, Color{190, 198, 190, 80});
        const char* sub = "CLICK TO RESUME";
        float subSize = 13 * sc;
        float sw = MonoWidth(font, sub, subSize, 2.5f * sc);
        DrawMono(font, sub, cx - sw * 0.5f, cy + 4 * sc, subSize, 2.5f * sc, kDim);
        const char* note = "TRANSMISSION HELD // BODYCAM 4";
        float nw = MonoWidth(font, note, 9 * sc, 1.2f * sc);
        DrawMono(font, note, cx - nw * 0.5f, cy + 28 * sc, 9 * sc, 1.2f * sc, kFaint);
    }

    if (g.gameOver)
    {
        DrawRectangle(0, 0, width, height, Color{20, 2, 2, 150});
        const char* title = "SIGNAL LOST";
        float titleSize = 46 * sc;
        float tw = MonoWidth(font, title, titleSize, 8 * sc);
        DrawMonoShadow(font, title, cx - tw * 0.5f, cy - 80 * sc, titleSize, 8 * sc, TextColor(236, 72, 54, 245));
        const char* sub = "OFFICER DOWN  //  CAM 04 FEED TERMINATED";
        float subSize = 12 * sc;
        float sw = MonoWidth(font, sub, subSize, 2 * sc);
        DrawMono(font, sub, cx - sw * 0.5f, cy - 18 * sc, subSize, 2 * sc, kDim);
        const char* prompt = "PRESS  R  TO REDEPLOY";
        float pSize = 16 * sc;
        float pw = MonoWidth(font, prompt, pSize, 3 * sc);
        float pulse = 0.6f + 0.4f * std::sinf(g.time * 4.0f);
        DrawMono(font, prompt, cx - pw * 0.5f, cy + 26 * sc, pSize, 3 * sc,
                 TextColor(238, 228, 212, (unsigned char)(180 + 60 * pulse)));
        DrawMono(font, TextFormat("FINAL SCORE  //  %02d HOSTILES", g.kills), cx - 90 * sc, cy + 58 * sc, 10 * sc,
                 1.5f * sc, kFaint);
    }

    if (g.victory)
    {
        DrawRectangle(0, 0, width, height, Color{2, 10, 8, 135});
        const char* title = "SECTOR CLEAR";
        float titleSize = 42 * sc;
        float tw = MonoWidth(font, title, titleSize, 7 * sc);
        DrawMonoShadow(font, title, cx - tw * 0.5f, cy - 74 * sc, titleSize, 7 * sc, TextColor(160, 226, 174, 240));
        const char* sub = "ALL HOSTILES NEUTRALISED  //  EVIDENCE SECURED";
        float subSize = 11 * sc;
        float sw = MonoWidth(font, sub, subSize, 2 * sc);
        DrawMono(font, sub, cx - sw * 0.5f, cy - 18 * sc, subSize, 2 * sc, kDim);
        const char* prompt = "PRESS  R  TO REDEPLOY";
        float pSize = 15 * sc;
        float pw = MonoWidth(font, prompt, pSize, 3 * sc);
        DrawMono(font, prompt, cx - pw * 0.5f, cy + 24 * sc, pSize, 3 * sc, kInk);
        DrawMono(font, TextFormat("KILLS  %02d  //  ACCURACY  %s", g.kills, "-"), cx - 80 * sc, cy + 54 * sc,
                 10 * sc, 1.5f * sc, kFaint);
    }

    // Boot fade
    if (g.startFade > 0.0f)
    {
        DrawRectangle(0, 0, width, height, Color{0, 0, 0, (unsigned char)(255 * Clampf(g.startFade, 0, 1))});
        if (g.startFade > 0.55f)
        {
            float alpha = Clampf((g.startFade - 0.55f) / 0.45f, 0.0f, 1.0f);
            const char* boot = "AXON BODY 4  //  BOOTING SENSOR";
            float bw = MonoWidth(font, boot, 11 * sc, 2 * sc);
            DrawMono(font, boot, cx - bw * 0.5f, cy + 120 * sc, 11 * sc, 2 * sc,
                     TextColor(190, 200, 192, (unsigned char)(180 * alpha)));
        }
    }

    // Subtle screen edge frame
    DrawRectangleLinesEx(Rectangle{1, 1, w - 2, h - 2}, 1.0f, Color{180, 190, 184, 18});
}
