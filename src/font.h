#pragma once

#include <SDL3/SDL.h>
#include <string_view>

namespace font {

constexpr int GlyphW = 5;
constexpr int GlyphH = 7;
constexpr int Advance = 6;

enum class Align { Left, Center, Right };

void draw(SDL_Renderer *r, std::string_view text, float x, float y, float scale, SDL_Color color);
void drawGradient(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                  SDL_Color top, SDL_Color bottom);
void drawAligned(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                 SDL_Color color, Align align);
void drawGradientAligned(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                         SDL_Color top, SDL_Color bottom, Align align);
float width(std::string_view text, float scale);

}  // namespace font
