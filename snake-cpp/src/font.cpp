#include "font.h"

#include <algorithm>
#include <cmath>
#include <string>

namespace font {
namespace {

struct GlyphEntry {
  char c;
  const char *art;  // 7 rows of 5 characters, each row followed by a space
};

constexpr int kStride = 6;

SDL_Color mixColor(SDL_Color a, SDL_Color b, float t) {
  t = std::clamp(t, 0.0f, 1.0f);
  auto blend = [t](Uint8 x, Uint8 y) {
    return static_cast<Uint8>(std::lround(x + (y - x) * t));
  };
  return {blend(a.r, b.r), blend(a.g, b.g), blend(a.b, b.b), blend(a.a, b.a)};
}

// Hand made 5x7 pixel font. Lowercase input is folded to uppercase.
const GlyphEntry kGlyphs[] = {
    {' ', "..... " "..... " "..... " "..... " "..... " "..... " "....."},
    {'A', ".###. " "#...# " "#...# " "##### " "#...# " "#...# " "#...#"},
    {'B', "####. " "#...# " "#...# " "####. " "#...# " "#...# " "####."},
    {'C', ".###. " "#...# " "#.... " "#.... " "#.... " "#...# " ".###."},
    {'D', "###.. " "#..#. " "#...# " "#...# " "#...# " "#..#. " "###.."},
    {'E', "##### " "#.... " "#.... " "####. " "#.... " "#.... " "#####"},
    {'F', "##### " "#.... " "#.... " "####. " "#.... " "#.... " "#...."},
    {'G', ".###. " "#...# " "#.... " "#.### " "#...# " "#...# " ".###."},
    {'H', "#...# " "#...# " "#...# " "##### " "#...# " "#...# " "#...#"},
    {'I', ".###. " "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " ".###."},
    {'J', "..### " "...#. " "...#. " "...#. " "...#. " "#..#. " ".##.."},
    {'K', "#...# " "#..#. " "#.#.. " "##... " "#.#.. " "#..#. " "#...#"},
    {'L', "#.... " "#.... " "#.... " "#.... " "#.... " "#.... " "#####"},
    {'M', "#...# " "##.## " "#.#.# " "#...# " "#...# " "#...# " "#...#"},
    {'N', "#...# " "##..# " "#.#.# " "#.#.# " "#..## " "#...# " "#...#"},
    {'O', ".###. " "#...# " "#...# " "#...# " "#...# " "#...# " ".###."},
    {'P', "####. " "#...# " "#...# " "####. " "#.... " "#.... " "#...."},
    {'Q', ".###. " "#...# " "#...# " "#...# " "#.#.# " "#..#. " ".##.#"},
    {'R', "####. " "#...# " "#...# " "####. " "#.#.. " "#..#. " "#...#"},
    {'S', ".###. " "#...# " "#.... " ".###. " "....# " "#...# " ".###."},
    {'T', "##### " "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "..#.."},
    {'U', "#...# " "#...# " "#...# " "#...# " "#...# " "#...# " ".###."},
    {'V', "#...# " "#...# " "#...# " "#...# " "#...# " ".#.#. " "..#.."},
    {'W', "#...# " "#...# " "#...# " "#...# " "#.#.# " "##.## " "#...#"},
    {'X', "#...# " "#...# " ".#.#. " "..#.. " ".#.#. " "#...# " "#...#"},
    {'Y', "#...# " "#...# " ".#.#. " "..#.. " "..#.. " "..#.. " "..#.."},
    {'Z', "##### " "....# " "...#. " "..#.. " ".#... " "#.... " "#####"},
    {'0', ".###. " "#...# " "#..## " "#.#.# " "##..# " "#...# " ".###."},
    {'1', "..#.. " ".##.. " "..#.. " "..#.. " "..#.. " "..#.. " ".###."},
    {'2', ".###. " "#...# " "....# " "...#. " "..#.. " ".#... " "#####"},
    {'3', "##### " "...#. " "..#.. " "...#. " "....# " "#...# " ".###."},
    {'4', "...#. " "..##. " ".#.#. " "#..#. " "##### " "...#. " "...#."},
    {'5', "##### " "#.... " "####. " "....# " "....# " "#...# " ".###."},
    {'6', "..##. " ".#... " "#.... " "####. " "#...# " "#...# " ".###."},
    {'7', "##### " "....# " "...#. " "..#.. " ".#... " ".#... " ".#..."},
    {'8', ".###. " "#...# " "#...# " ".###. " "#...# " "#...# " ".###."},
    {'9', ".###. " "#...# " "#...# " ".#### " "....# " "...#. " ".##.."},
    {'.', "..... " "..... " "..... " "..... " "..... " ".##.. " ".##.."},
    {',', "..... " "..... " "..... " "..... " ".##.. " ".##.. " ".#..."},
    {':', "..... " ".##.. " ".##.. " "..... " ".##.. " ".##.. " "....."},
    {';', "..... " ".##.. " ".##.. " "..... " ".##.. " ".##.. " ".#..."},
    {'!', "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "..... " "..#.."},
    {'?', ".###. " "#...# " "....# " "...#. " "..#.. " "..... " "..#.."},
    {'-', "..... " "..... " "..... " "##### " "..... " "..... " "....."},
    {'+', "..... " "..#.. " "..#.. " "##### " "..#.. " "..#.. " "....."},
    {'/', "....# " "....# " "...#. " "..#.. " ".#... " "#.... " "#...."},
    {'\\', "#.... " "#.... " ".#... " "..#.. " "...#. " "....# " "....#"},
    {'(', "...#. " "..#.. " ".#... " ".#... " ".#... " "..#.. " "...#."},
    {')', ".#... " "..#.. " "...#. " "...#. " "...#. " "..#.. " ".#..."},
    {'[', "..### " "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "..###"},
    {']', "###.. " "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "###.."},
    {'<', "....# " "...#. " "..#.. " ".#... " "..#.. " "...#. " "....#"},
    {'>', "#.... " ".#... " "..#.. " "...#. " "..#.. " ".#... " "#...."},
    {'=', "..... " "..... " "##### " "..... " "##### " "..... " "....."},
    {'*', "..... " "..#.. " "#.#.# " ".###. " "#.#.# " "..#.. " "....."},
    {'%', "##..# " "##.#. " "...#. " "..#.. " ".#... " ".#.## " "#..##"},
    {'#', ".#.#. " ".#.#. " "##### " ".#.#. " "##### " ".#.#. " ".#.#."},
    {'&', ".##.. " "#..#. " "#.#.. " ".#... " "#.#.# " "#..#. " ".##.#"},
    {'@', ".###. " "#...# " "#.### " "#.#.# " "#.### " "#.... " ".####"},
    {'|', "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "..#.. " "..#.."},
    {'_', "..... " "..... " "..... " "..... " "..... " "..... " "#####"},
    {'\'', "..#.. " "..#.. " "..... " "..... " "..... " "..... " "....."},
    {'"', ".#.#. " ".#.#. " "..... " "..... " "..... " "..... " "....."},
    {'^', "..#.. " ".#.#. " "#...# " "..... " "..... " "..... " "....."},
    {'~', "..... " "..... " ".##.# " "#..#. " "..... " "..... " "....."},
    {'`', ".#... " "..#.. " "..... " "..... " "..... " "..... " "....."},
};

const char *decode(char ch) {
  static const char *table[128] = {};
  static bool built = false;
  if (!built) {
    for (const auto &g : kGlyphs) {
      unsigned char u = static_cast<unsigned char>(g.c);
      if (u < 128) table[u] = g.art;
    }
    built = true;
  }
  unsigned char u = static_cast<unsigned char>(ch);
  return u < 128 ? table[u] : nullptr;
}

char normalize(char ch) {
  if (ch >= 'a' && ch <= 'z') return static_cast<char>(ch - 'a' + 'A');
  return ch;
}

float snapped(float scale) { return std::max(1.0f, std::round(scale)); }

}  // namespace

float width(std::string_view text, float scale) {
  if (text.empty()) return 0.0f;
  float s = snapped(scale);
  return (static_cast<float>(text.size()) * Advance - 1.0f) * s;
}

void draw(SDL_Renderer *r, std::string_view text, float x, float y, float scale, SDL_Color color) {
  const float s = snapped(scale);
  const float adv = Advance * s;
  float px = std::round(x);
  const float py = std::round(y);
  SDL_SetRenderDrawColor(r, color.r, color.g, color.b, color.a);

  for (char raw : text) {
    const char *art = decode(normalize(raw));
    if (art) {
      for (int row = 0; row < GlyphH; ++row) {
        for (int col = 0; col < GlyphW; ++col) {
          if (art[row * kStride + col] != '#') continue;
          SDL_FRect rc{px + static_cast<float>(col) * s, py + static_cast<float>(row) * s, s, s};
          SDL_RenderFillRect(r, &rc);
        }
      }
    }
    px += adv;
  }
}

void drawGradient(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                  SDL_Color top, SDL_Color bottom) {
  const float s = snapped(scale);
  const float adv = Advance * s;
  const float total = static_cast<float>(GlyphH) * s;
  float px = std::round(x);
  const float py = std::round(y);

  for (char raw : text) {
    const char *art = decode(normalize(raw));
    if (art) {
      for (int row = 0; row < GlyphH; ++row) {
        for (int pyi = 0; pyi < static_cast<int>(s); ++pyi) {
          float t = (static_cast<float>(row) * s + static_cast<float>(pyi) + 0.5f) / total;
          SDL_Color c = mixColor(top, bottom, t);
          SDL_SetRenderDrawColor(r, c.r, c.g, c.b, c.a);
          for (int col = 0; col < GlyphW; ++col) {
            if (art[row * kStride + col] != '#') continue;
            SDL_FRect rc{px + static_cast<float>(col) * s, py + static_cast<float>(row) * s + pyi, s, 1.0f};
            SDL_RenderFillRect(r, &rc);
          }
        }
      }
    }
    px += adv;
  }
}

void drawAligned(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                 SDL_Color color, Align align) {
  float w = width(text, scale);
  float start = x;
  if (align == Align::Center) start -= w * 0.5f;
  if (align == Align::Right) start -= w;
  draw(r, text, start, y, scale, color);
}

void drawGradientAligned(SDL_Renderer *r, std::string_view text, float x, float y, float scale,
                         SDL_Color top, SDL_Color bottom, Align align) {
  float w = width(text, scale);
  float start = x;
  if (align == Align::Center) start -= w * 0.5f;
  if (align == Align::Right) start -= w;
  drawGradient(r, text, start, y, scale, top, bottom);
}

}  // namespace font
