#pragma once

#include "core.h"

#include <deque>

enum class StepResult { Idle, Moved, Ate, Died };

constexpr int kSpeedLevels = 5;

// Grid based snake logic. Movement is done in discrete cells; the renderer
// interpolates the head from the current cell towards `target`.
struct Game {
  static constexpr int Cols = 25;
  static constexpr int Rows = 17;

  std::deque<IVec2> cells;      // cells.front() is the head
  std::deque<Dir> turns;        // buffered turns, at most two
  Dir dir = Dir::Right;
  IVec2 target{};               // next cell, possibly outside the grid when wrap is off
  IVec2 apple{};
  IVec2 deathCell{};
  int score = 0;
  int apples = 0;
  int speedLevel = 2;
  bool wrap = true;
  bool alive = true;
  double accMs = 0.0;
  Rng rng;

  void reset(uint32_t seed);
  void setSpeedLevel(int level);
  void setWrap(bool on) { wrap = on; }
  bool queueTurn(Dir d);

  StepResult tick(double dtMs);
  StepResult step();

  void beginMove();
  double intervalMs() const;
  float progress() const;
  IVec2 targetCell() const;
  bool willEat() const { return targetCell() == apple; }
  bool occupied(IVec2 p) const;
  IVec2 head() const { return cells.front(); }

  void spawnApple();

  static double baseIntervalMs(int level);
  static const char *speedName(int level);
};

// Headless logic checks used by `snake --selftest`. Returns 0 on success.
int runSelfTest();
