#include "game.h"

#include "profile.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

double Game::baseIntervalMs(int level) {
  static const double table[kSpeedLevels] = {190.0, 158.0, 132.0, 110.0, 92.0};
  return table[std::clamp(level, 0, kSpeedLevels - 1)];
}

const char *Game::speedName(int level) {
  static const char *names[kSpeedLevels] = {"CHILL", "EASY", "NORMAL", "FAST", "INSANE"};
  return names[std::clamp(level, 0, kSpeedLevels - 1)];
}

double Game::intervalMs() const {
  double base = baseIntervalMs(speedLevel);
  double ramp = 1.0 - 0.012 * static_cast<double>(apples);
  if (ramp < 0.72) ramp = 0.72;
  double ms = base * ramp;
  return ms < 65.0 ? 65.0 : ms;
}

float Game::progress() const {
  if (!alive) return 1.0f;
  double iv = intervalMs();
  if (iv <= 0.0) return 1.0f;
  return std::clamp(static_cast<float>(accMs / iv), 0.0f, 1.0f);
}

IVec2 Game::targetCell() const {
  if (wrap) return {wrapInt(target.x, Cols), wrapInt(target.y, Rows)};
  return target;
}

bool Game::occupied(IVec2 p) const {
  for (const auto &c : cells) {
    if (c == p) return true;
  }
  return false;
}

void Game::setSpeedLevel(int level) {
  level = std::clamp(level, 0, kSpeedLevels - 1);
  if (level == speedLevel) return;
  float p = progress();
  speedLevel = level;
  accMs = static_cast<double>(p) * intervalMs();
}

void Game::reset(uint32_t seed) {
  rng = Rng(seed);
  cells.clear();
  turns.clear();
  dir = Dir::Right;
  speedLevel = std::clamp(speedLevel, 0, kSpeedLevels - 1);
  alive = true;
  accMs = 0.0;
  score = 0;
  apples = 0;
  deathCell = {};

  const int cy = Rows / 2;
  const int cx = Cols / 2 - 2;
  cells.push_back({cx, cy});
  cells.push_back({cx - 1, cy});
  cells.push_back({cx - 2, cy});

  spawnApple();
  beginMove();
}

void Game::spawnApple() {
  int freeCells[Cols * Rows];
  int count = 0;
  for (int y = 0; y < Rows; ++y) {
    for (int x = 0; x < Cols; ++x) {
      IVec2 c{x, y};
      if (!occupied(c)) freeCells[count++] = y * Cols + x;
    }
  }
  if (count == 0) {
    apple = {-1, -1};
    return;
  }
  int idx = freeCells[rng.range(count)];
  apple = {idx % Cols, idx / Cols};
}

bool Game::queueTurn(Dir d) {
  if (!alive) return false;
  Dir last = turns.empty() ? dir : turns.back();
  if (d == last || d == opposite(last)) return false;
  if (turns.size() >= 2) return false;
  turns.push_back(d);
  return true;
}

void Game::beginMove() {
  if (!turns.empty()) {
    Dir d = turns.front();
    turns.pop_front();
    if (d != dir && d != opposite(dir)) dir = d;
  }
  target = cells.front() + dirVec(dir);
}

StepResult Game::step() {
  if (!alive) return StepResult::Idle;

  IVec2 next = targetCell();
  if (!wrap && (next.x < 0 || next.x >= Cols || next.y < 0 || next.y >= Rows)) {
    deathCell = next;
    alive = false;
    return StepResult::Died;
  }

  bool eats = (next == apple);
  size_t solid = cells.size() - (eats ? 0 : 1);  // the tail cell is vacated
  for (size_t i = 0; i < solid; ++i) {
    if (cells[i] == next) {
      deathCell = next;
      alive = false;
      return StepResult::Died;
    }
  }

  cells.push_front(next);
  if (!eats) {
    cells.pop_back();
  } else {
    score += 10;
    ++apples;
    spawnApple();
  }
  beginMove();
  return eats ? StepResult::Ate : StepResult::Moved;
}

StepResult Game::tick(double dtMs) {
  if (!alive || dtMs <= 0.0) return StepResult::Idle;
  accMs += dtMs;

  StepResult out = StepResult::Idle;
  int guard = 0;
  while (alive && accMs >= intervalMs() && guard++ < 4) {
    accMs -= intervalMs();
    StepResult r = step();
    if (r == StepResult::Died) {
      accMs = 0.0;
      return StepResult::Died;
    }
    if (r != StepResult::Idle) out = r;
  }
  if (accMs >= intervalMs()) accMs = 0.0;  // only when the step guard cut a backlog short
  return out;
}

namespace {
int checks = 0;
int failures = 0;

void check(bool ok, const char *what, int line) {
  ++checks;
  if (!ok) {
    ++failures;
    std::printf("selftest: FAIL line %d: %s\n", line, what);
  }
}
}  // namespace

#define CHECK(cond) check((cond), #cond, __LINE__)

int runSelfTest() {
  checks = 0;
  failures = 0;

  Game g;
  g.reset(1);
  CHECK(g.cells.size() == 3);
  CHECK(!g.occupied(g.apple));
  CHECK((g.cells.front() == IVec2{10, Game::Rows / 2}));
  CHECK((g.target == IVec2{g.head().x + 1, g.head().y}));

  Game e;
  e.reset(2);
  e.apple = {e.head().x + 1, e.head().y};
  StepResult r = e.step();
  CHECK(r == StepResult::Ate);
  CHECK(e.score == 10);
  CHECK(e.apples == 1);
  CHECK(e.cells.size() == 4);
  CHECK(!e.occupied(e.apple));

  Game w;
  w.reset(3);
  w.apple = {-1, -1};
  w.wrap = true;
  w.cells = {{0, 5}, {1, 5}, {2, 5}};
  w.turns.clear();
  w.dir = Dir::Left;
  w.beginMove();
  CHECK((w.target == IVec2{-1, 5}));
  CHECK((w.targetCell() == IVec2{Game::Cols - 1, 5}));
  r = w.step();
  CHECK(r == StepResult::Moved);
  CHECK((w.cells.front() == IVec2{Game::Cols - 1, 5}));

  Game d;
  d.reset(4);
  d.apple = {-1, -1};
  d.wrap = false;
  d.cells = {{0, 5}, {1, 5}, {2, 5}};
  d.turns.clear();
  d.dir = Dir::Left;
  d.beginMove();
  r = d.step();
  CHECK(r == StepResult::Died);
  CHECK(!d.alive);
  CHECK((d.deathCell == IVec2{-1, 5}));

  Game s;
  s.reset(5);
  s.apple = {-1, -1};
  s.cells = {{5, 5}, {5, 6}, {5, 7}, {4, 7}, {4, 6}, {4, 5}};
  s.turns.clear();
  s.dir = Dir::Down;
  s.beginMove();
  r = s.step();
  CHECK(r == StepResult::Died);

  Game t;
  t.reset(6);
  t.apple = {-1, -1};
  t.cells = {{5, 5}, {5, 6}, {4, 6}, {4, 5}};
  t.turns.clear();
  t.dir = Dir::Left;
  t.beginMove();
  r = t.step();
  CHECK(r == StepResult::Moved);  // the tail vacates its cell as the head arrives
  CHECK((t.cells.front() == IVec2{4, 5}));

  Game q;
  q.reset(7);
  CHECK(!q.queueTurn(Dir::Left));
  CHECK(q.queueTurn(Dir::Up));
  CHECK(!q.queueTurn(Dir::Down));
  CHECK(q.queueTurn(Dir::Right));
  CHECK(!q.queueTurn(Dir::Down));  // both slots are full
  q.tick(q.intervalMs() + 0.01);
  CHECK(q.dir == Dir::Up);

  Rng rng(9);
  static const Dir dirs[4] = {Dir::Up, Dir::Right, Dir::Down, Dir::Left};
  for (int run = 0; run < 30; ++run) {
    Game sim;
    sim.reset(100 + static_cast<uint32_t>(run));
    for (int i = 0; i < 400 && sim.alive; ++i) {
      if (rng.range(3) == 0) sim.queueTurn(dirs[rng.range(4)]);
      sim.tick(sim.intervalMs() + 0.001);

      bool unique = true;
      for (size_t a = 0; a < sim.cells.size(); ++a) {
        for (size_t b = a + 1; b < sim.cells.size(); ++b) {
          if (sim.cells[a] == sim.cells[b]) unique = false;
        }
      }
      CHECK(unique);
      CHECK(sim.cells.size() == static_cast<size_t>(3 + sim.apples));
      CHECK(sim.score == 10 * sim.apples);
      CHECK(sim.apple.x < 0 || !sim.occupied(sim.apple));
      for (const auto &c : sim.cells) {
        CHECK(c.x >= 0 && c.x < Game::Cols && c.y >= 0 && c.y < Game::Rows);
      }
    }
  }

  CHECK(std::abs(Game::baseIntervalMs(0) - 190.0) < 1e-9);
  CHECK(std::abs(Game::baseIntervalMs(4) - 92.0) < 1e-9);

  Profile profile;
  CHECK(!profile.recordScore(0));
  CHECK(profile.recordScore(50));
  CHECK(profile.best == 50);
  CHECK(!profile.recordScore(40));
  CHECK(profile.best == 50);
  CHECK((profile.topScores[0] == 50 && profile.topScores[1] == 40));
  CHECK(profile.recordScore(90));
  CHECK(profile.best == 90);
  CHECK(profile.topScores[0] == 90);
  CHECK(profile.topScores[1] == 50);
  CHECK(!profile.recordScore(10));
  CHECK(!profile.recordScore(70));
  CHECK(!profile.recordScore(30));
  CHECK(!profile.recordScore(60));
  CHECK(!profile.recordScore(80));
  CHECK(profile.topScores[0] == 90);
  CHECK(profile.topScores[1] == 80);
  CHECK(profile.topScores[2] == 70);
  CHECK(profile.topScores[3] == 60);
  CHECK(profile.topScores[4] == 50);
  CHECK(profile.best == 90);


  std::printf("selftest: %d checks, %d failures\n", checks, failures);
  return failures == 0 ? 0 : 1;
}

#undef CHECK
