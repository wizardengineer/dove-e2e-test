#pragma once

#include <array>

struct Profile {
  int best = 0;
  std::array<int, 5> topScores{0, 0, 0, 0, 0};
  int speedLevel = 2;
  bool wrap = true;
  bool sound = true;

  void load();
  void save() const;
  bool recordScore(int score);  // returns true when it is a new personal best
};
