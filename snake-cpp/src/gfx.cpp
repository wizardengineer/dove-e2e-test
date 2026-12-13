#include "gfx.h"

#include <algorithm>
#include <cmath>
#include <vector>

namespace gfx {
namespace {

constexpr float kPi = 3.14159265358979323846f;

void geometry(SDL_Renderer *r, const std::vector<SDL_Vertex> &verts, const std::vector<int> &indices) {
  if (verts.empty() || indices.empty()) return;
  SDL_RenderGeometry(r, nullptr, verts.data(), static_cast<int>(verts.size()),
                     indices.data(), static_cast<int>(indices.size()));
}

void roundedPath(const SDL_FRect &rect, float radius, std::vector<SDL_FPoint> &out) {
  const float maxR = std::min(rect.w, rect.h) * 0.5f;
  const float rad = std::clamp(radius, 0.0f, maxR);
  if (rad <= 0.5f) {
    out = {{rect.x, rect.y}, {rect.x + rect.w, rect.y},
           {rect.x + rect.w, rect.y + rect.h}, {rect.x, rect.y + rect.h}};
    return;
  }

  constexpr int kSegments = 8;
  const SDL_FPoint centers[4] = {
      {rect.x + rad, rect.y + rad},
      {rect.x + rect.w - rad, rect.y + rad},
      {rect.x + rect.w - rad, rect.y + rect.h - rad},
      {rect.x + rad, rect.y + rect.h - rad},
  };
  const float starts[4] = {kPi, kPi * 1.5f, 0.0f, kPi * 0.5f};

  out.clear();
  out.reserve(4 * (kSegments + 1));
  for (int corner = 0; corner < 4; ++corner) {
    for (int i = 0; i <= kSegments; ++i) {
      float angle = starts[corner] + (kPi * 0.5f) * static_cast<float>(i) / kSegments;
      out.push_back({centers[corner].x + std::cos(angle) * rad,
                     centers[corner].y + std::sin(angle) * rad});
    }
  }
}

}  // namespace

SDL_FColor toF(SDL_Color c) {
  return {c.r / 255.0f, c.g / 255.0f, c.b / 255.0f, c.a / 255.0f};
}

void setColor(SDL_Renderer *r, SDL_Color c) { SDL_SetRenderDrawColor(r, c.r, c.g, c.b, c.a); }

SDL_Color mix(SDL_Color a, SDL_Color b, float t) {
  t = std::clamp(t, 0.0f, 1.0f);
  auto blend = [t](Uint8 x, Uint8 y) {
    return static_cast<Uint8>(std::lround(x + (y - x) * t));
  };
  return {blend(a.r, b.r), blend(a.g, b.g), blend(a.b, b.b), blend(a.a, b.a)};
}

SDL_Color alpha(SDL_Color c, int a) {
  c.a = static_cast<Uint8>(std::clamp(a, 0, 255));
  return c;
}

void fillRect(SDL_Renderer *r, const SDL_FRect &rect, SDL_Color c) {
  setColor(r, c);
  SDL_RenderFillRect(r, &rect);
}

void fillCircle(SDL_Renderer *r, float cx, float cy, float radius, SDL_Color c, int segments) {
  if (radius <= 0.0f) return;
  segments = std::max(segments, 6);
  const SDL_FColor fc = toF(c);

  std::vector<SDL_Vertex> verts;
  verts.reserve(static_cast<size_t>(segments) + 2);
  verts.push_back({{cx, cy}, fc, {0.0f, 0.0f}});
  for (int i = 0; i <= segments; ++i) {
    float angle = 2.0f * kPi * static_cast<float>(i) / static_cast<float>(segments);
    verts.push_back({{cx + std::cos(angle) * radius, cy + std::sin(angle) * radius}, fc, {0.0f, 0.0f}});
  }

  std::vector<int> indices;
  indices.reserve(static_cast<size_t>(segments) * 3);
  for (int i = 0; i < segments; ++i) {
    indices.push_back(0);
    indices.push_back(i + 1);
    indices.push_back(i + 2);
  }
  geometry(r, verts, indices);
}

void fillRoundedRect(SDL_Renderer *r, const SDL_FRect &rect, float radius, SDL_Color c) {
  if (rect.w <= 0.0f || rect.h <= 0.0f) return;
  std::vector<SDL_FPoint> path;
  roundedPath(rect, radius, path);
  if (path.size() == 4) {
    fillRect(r, rect, c);
    return;
  }

  const SDL_FColor fc = toF(c);
  std::vector<SDL_Vertex> verts;
  verts.reserve(path.size() + 1);
  verts.push_back({{rect.x + rect.w * 0.5f, rect.y + rect.h * 0.5f}, fc, {0.0f, 0.0f}});
  for (const auto &p : path) verts.push_back({p, fc, {0.0f, 0.0f}});

  std::vector<int> indices;
  indices.reserve(path.size() * 3);
  for (int i = 0; i < static_cast<int>(path.size()); ++i) {
    indices.push_back(0);
    indices.push_back(i + 1);
    indices.push_back((i + 1) % static_cast<int>(path.size()) + 1);
  }
  geometry(r, verts, indices);
}

void strokeRoundedRect(SDL_Renderer *r, const SDL_FRect &rect, float radius, SDL_Color c, float thickness) {
  const float half = thickness * 0.5f;
  if (half <= 0.0f) return;

  std::vector<SDL_FPoint> path;
  roundedPath(rect, radius, path);
  if (path.size() < 4) return;

  const float cx = rect.x + rect.w * 0.5f;
  const float cy = rect.y + rect.h * 0.5f;
  std::vector<SDL_FPoint> outer, inner;
  outer.reserve(path.size());
  inner.reserve(path.size());
  for (const auto &p : path) {
    float dx = p.x - cx;
    float dy = p.y - cy;
    float len = std::sqrt(dx * dx + dy * dy);
    if (len < 0.0001f) len = 1.0f;
    dx /= len;
    dy /= len;
    outer.push_back({p.x + dx * half, p.y + dy * half});
    inner.push_back({p.x - dx * half, p.y - dy * half});
  }

  const SDL_FColor fc = toF(c);
  std::vector<SDL_Vertex> verts;
  std::vector<int> indices;
  const int n = static_cast<int>(path.size());
  verts.reserve(static_cast<size_t>(n) * 4);
  indices.reserve(static_cast<size_t>(n) * 6);
  for (int i = 0; i < n; ++i) {
    verts.push_back({outer[static_cast<size_t>(i)], fc, {0.0f, 0.0f}});
    verts.push_back({inner[static_cast<size_t>(i)], fc, {0.0f, 0.0f}});
  }
  for (int i = 0; i < n; ++i) {
    int a = i * 2;
    int b = i * 2 + 1;
    int cNext = ((i + 1) % n) * 2;
    int dNext = ((i + 1) % n) * 2 + 1;
    indices.insert(indices.end(), {a, b, cNext, cNext, b, dNext});
  }
  geometry(r, verts, indices);
}

void fillCapsule(SDL_Renderer *r, float x1, float y1, float x2, float y2, float radius, SDL_Color c) {
  if (radius <= 0.0f) return;
  float dx = x2 - x1;
  float dy = y2 - y1;
  float len = std::sqrt(dx * dx + dy * dy);
  if (len < 0.001f) {
    fillCircle(r, x1, y1, radius, c);
    return;
  }
  float nx = -dy / len * radius;
  float ny = dx / len * radius;

  const SDL_FColor fc = toF(c);
  std::vector<SDL_Vertex> verts = {
      {{x1 + nx, y1 + ny}, fc, {0.0f, 0.0f}},
      {{x1 - nx, y1 - ny}, fc, {0.0f, 0.0f}},
      {{x2 - nx, y2 - ny}, fc, {0.0f, 0.0f}},
      {{x2 + nx, y2 + ny}, fc, {0.0f, 0.0f}},
  };
  std::vector<int> indices = {0, 1, 2, 0, 2, 3};
  geometry(r, verts, indices);
  fillCircle(r, x1, y1, radius, c);
  fillCircle(r, x2, y2, radius, c);
}

void verticalGradient(SDL_Renderer *r, const SDL_FRect &rect, SDL_Color top, SDL_Color bottom) {
  const SDL_FColor ft = toF(top);
  const SDL_FColor fb = toF(bottom);
  std::vector<SDL_Vertex> verts = {
      {{rect.x, rect.y}, ft, {0.0f, 0.0f}},
      {{rect.x + rect.w, rect.y}, ft, {0.0f, 0.0f}},
      {{rect.x + rect.w, rect.y + rect.h}, fb, {0.0f, 0.0f}},
      {{rect.x, rect.y + rect.h}, fb, {0.0f, 0.0f}},
  };
  std::vector<int> indices = {0, 1, 2, 0, 2, 3};
  geometry(r, verts, indices);
}

}  // namespace gfx
