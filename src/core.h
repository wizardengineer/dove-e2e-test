#pragma once

#include <cstdint>

struct IVec2 {
  int x = 0;
  int y = 0;
};

inline bool operator==(IVec2 a, IVec2 b) { return a.x == b.x && a.y == b.y; }
inline bool operator!=(IVec2 a, IVec2 b) { return !(a == b); }

inline IVec2 operator+(IVec2 a, IVec2 b) { return {a.x + b.x, a.y + b.y}; }

enum class Dir { Up, Right, Down, Left };

inline IVec2 dirVec(Dir d) {
  switch (d) {
    case Dir::Up: return {0, -1};
    case Dir::Right: return {1, 0};
    case Dir::Down: return {0, 1};
    case Dir::Left: return {-1, 0};
  }
  return {0, 0};
}

inline Dir opposite(Dir d) {
  switch (d) {
    case Dir::Up: return Dir::Down;
    case Dir::Right: return Dir::Left;
    case Dir::Down: return Dir::Up;
    case Dir::Left: return Dir::Right;
  }
  return d;
}

inline int wrapInt(int v, int n) {
  v %= n;
  return v < 0 ? v + n : v;
}

// Small deterministic xorshift generator so a run can be replayed in tests.
struct Rng {
  uint32_t state = 0x2545F491u;

  explicit Rng(uint32_t seed = 0x2545F491u) : state(seed ? seed : 0x2545F491u) {}

  uint32_t next() {
    uint32_t x = state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    state = x;
    return x;
  }

  int range(int n) {
    return n > 0 ? static_cast<int>(next() % static_cast<uint32_t>(n)) : 0;
  }

  float unit() { return static_cast<float>(next() >> 8) / 16777216.0f; }
};
