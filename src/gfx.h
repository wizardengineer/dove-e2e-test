#pragma once

#include <SDL3/SDL.h>

namespace gfx {

SDL_FColor toF(SDL_Color c);
void setColor(SDL_Renderer *r, SDL_Color c);
SDL_Color mix(SDL_Color a, SDL_Color b, float t);
SDL_Color alpha(SDL_Color c, int a);

void fillRect(SDL_Renderer *r, const SDL_FRect &rect, SDL_Color c);
void fillCircle(SDL_Renderer *r, float cx, float cy, float radius, SDL_Color c, int segments = 32);
void fillRoundedRect(SDL_Renderer *r, const SDL_FRect &rect, float radius, SDL_Color c);
void strokeRoundedRect(SDL_Renderer *r, const SDL_FRect &rect, float radius, SDL_Color c, float thickness);
void fillCapsule(SDL_Renderer *r, float x1, float y1, float x2, float y2, float radius, SDL_Color c);
void verticalGradient(SDL_Renderer *r, const SDL_FRect &rect, SDL_Color top, SDL_Color bottom);

}  // namespace gfx
