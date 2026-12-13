#include <SDL3/SDL.h>

#include "audio.h"
#include "font.h"
#include "game.h"
#include "gfx.h"
#include "profile.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace {

constexpr int kWinW = 960;
constexpr int kWinH = 720;
constexpr float kCell = 32.0f;
constexpr float kBoardX = 80.0f;
constexpr float kBoardY = 88.0f;
constexpr float kBoardW = Game::Cols * kCell;
constexpr float kBoardH = Game::Rows * kCell;

constexpr SDL_Color kBgTop{5, 8, 16, 255};
constexpr SDL_Color kBgBottom{11, 20, 35, 255};
constexpr SDL_Color kPanel{8, 15, 26, 255};
constexpr SDL_Color kPanelSoft{13, 22, 38, 255};
constexpr SDL_Color kBorder{29, 44, 68, 255};
constexpr SDL_Color kText{232, 243, 255, 255};
constexpr SDL_Color kDim{122, 140, 166, 255};
constexpr SDL_Color kDimmer{72, 86, 107, 255};
constexpr SDL_Color kAccent{59, 224, 139, 255};
constexpr SDL_Color kAccentDeep{23, 150, 104, 255};
constexpr SDL_Color kGold{255, 209, 102, 255};
constexpr SDL_Color kRed{255, 90, 110, 255};
constexpr SDL_Color kCellA{12, 20, 33, 255};
constexpr SDL_Color kCellB{14, 24, 40, 255};
constexpr SDL_Color kHead{205, 255, 226, 255};
constexpr SDL_Color kHeadFill{138, 247, 188, 255};
constexpr SDL_Color kSnakeHead{110, 240, 170, 255};
constexpr SDL_Color kSnakeTail{18, 120, 82, 255};
constexpr SDL_Color kSnakeOutline{4, 32, 22, 255};
constexpr SDL_Color kApple{255, 85, 104, 255};
constexpr SDL_Color kAppleDark{130, 25, 45, 255};
constexpr SDL_Color kLeaf{108, 231, 154, 255};
constexpr SDL_Color kStem{138, 92, 58, 255};

constexpr float kPi = 3.14159265358979323846f;

enum class Screen { Title, Playing, Paused, GameOver };

struct Particle {
  float x = 0;
  float y = 0;
  float vx = 0;
  float vy = 0;
  float life = 0;
  float maxLife = 1;
  float size = 2;
  SDL_Color color{255, 255, 255, 255};
};

struct Popup {
  float x = 0;
  float y = 0;
  float life = 0;
  float maxLife = 1;
  int value = 0;
};

struct MenuRow {
  std::string label;
  std::string value;
};

struct App {
  SDL_Window *window = nullptr;
  SDL_Renderer *renderer = nullptr;
  Game game;
  Audio audio;
  Profile profile;
  Screen screen = Screen::Title;
  int menuSel = 0;
  int pauseSel = 0;
  float time = 0.0f;
  float flash = 0.0f;
  SDL_Color flashColor{kRed.r, kRed.g, kRed.b, 255};
  bool running = true;
  bool dying = false;
  float dyingT = 0.0f;
  bool newBest = false;
  uint32_t runCount = 0;
  std::vector<Particle> particles;
  std::vector<Popup> popups;
};

std::string scoreText(int value) {
  char buf[16];
  std::snprintf(buf, sizeof(buf), "%05d", std::clamp(value, 0, 99999));
  return buf;
}

float deathX(const Game &g) {
  float x = kBoardX + (g.deathCell.x + 0.5f) * kCell;
  return std::clamp(x, kBoardX + 4.0f, kBoardX + kBoardW - 4.0f);
}

float deathY(const Game &g) {
  float y = kBoardY + (g.deathCell.y + 0.5f) * kCell;
  return std::clamp(y, kBoardY + 4.0f, kBoardY + kBoardH - 4.0f);
}

SDL_FPoint cellCenter(IVec2 c) {
  return {kBoardX + (static_cast<float>(c.x) + 0.5f) * kCell,
          kBoardY + (static_cast<float>(c.y) + 0.5f) * kCell};
}

void spawnBurst(App &app, float x, float y, int count, float speed, float size, const SDL_Color *palette,
                int paletteCount) {
  Rng rng(static_cast<uint32_t>(SDL_GetTicks()) ^ static_cast<uint32_t>(x * 31.0f + y * 17.0f) ^
          static_cast<uint32_t>(count * 7919));
  for (int i = 0; i < count; ++i) {
    float angle = rng.unit() * 2.0f * kPi;
    float v = speed * (0.35f + rng.unit() * 0.65f);
    Particle p;
    p.x = x;
    p.y = y;
    p.vx = std::cos(angle) * v;
    p.vy = std::sin(angle) * v - 40.0f;
    p.maxLife = 0.35f + rng.unit() * 0.45f;
    p.life = p.maxLife;
    p.size = size * (0.6f + rng.unit() * 0.8f);
    p.color = palette[rng.range(paletteCount)];
    app.particles.push_back(p);
  }
}

void spawnEatParticles(App &app, float x, float y) {
  static const SDL_Color palette[] = {kApple, {255, 150, 165, 255}, {255, 235, 240, 255}, kLeaf};
  spawnBurst(app, x, y, 16, 190.0f, 3.0f, palette, 4);
}

void spawnDeathParticles(App &app, float x, float y) {
  static const SDL_Color palette[] = {kRed, kSnakeHead, kHead, kGold, {130, 30, 45, 255}};
  spawnBurst(app, x, y, 26, 300.0f, 3.6f, palette, 5);
}

void startGame(App &app) {
  app.game.setSpeedLevel(app.profile.speedLevel);
  app.game.setWrap(app.profile.wrap);
  ++app.runCount;
  uint32_t seed = static_cast<uint32_t>(SDL_GetTicks() * 2654435761u) ^ (app.runCount * 40503u);
  if (seed == 0) seed = 0x1234ABCDu;
  app.game.reset(seed);
  app.screen = Screen::Playing;
  app.dying = false;
  app.dyingT = 0.0f;
  app.newBest = false;
  app.flash = 0.0f;
  app.flashColor = kAccent;
  app.particles.clear();
  app.popups.clear();
  app.audio.play(Sfx::Start);
}

void beginDeath(App &app) {
  app.dying = true;
  app.dyingT = 0.0f;
  app.flash = 1.0f;
  app.flashColor = kRed;
  app.audio.play(Sfx::Die);
  spawnDeathParticles(app, deathX(app.game), deathY(app.game));
  app.newBest = app.profile.recordScore(app.game.score);
  app.profile.save();
}

void pauseGame(App &app) {
  if (app.screen != Screen::Playing || app.dying) return;
  app.screen = Screen::Paused;
  app.pauseSel = 0;
  app.audio.play(Sfx::Pause);
}

void resumeGame(App &app) {
  if (app.screen != Screen::Paused) return;
  app.screen = Screen::Playing;
  app.audio.play(Sfx::Select);
}

void setSpeed(App &app, int level) {
  level = std::clamp(level, 0, kSpeedLevels - 1);
  if (level == app.profile.speedLevel) return;
  app.profile.speedLevel = level;
  app.game.setSpeedLevel(level);
}

void toggleWrap(App &app) {
  app.profile.wrap = !app.profile.wrap;
  app.game.setWrap(app.profile.wrap);
  app.profile.save();
  app.audio.play(Sfx::Select);
}

void toggleSound(App &app) {
  app.profile.sound = !app.profile.sound;
  app.audio.setEnabled(app.profile.sound);
  if (app.profile.sound) app.audio.play(Sfx::Select);
  app.profile.save();
}

void toggleFullscreen(App &app) {
  bool full = (SDL_GetWindowFlags(app.window) & SDL_WINDOW_FULLSCREEN) != 0;
  if (!SDL_SetWindowFullscreen(app.window, !full)) {
    SDL_Log("fullscreen failed: %s", SDL_GetError());
  }
}

void adjustSetting(App &app, int index, int delta, bool titleMenu) {
  const int speedIndex = titleMenu ? 1 : 2;
  const int wrapIndex = titleMenu ? 2 : 3;
  const int soundIndex = titleMenu ? 3 : 4;

  if (index == speedIndex) {
    int before = app.profile.speedLevel;
    setSpeed(app, app.profile.speedLevel + delta);
    if (app.profile.speedLevel != before) {
      app.audio.play(Sfx::Select);
      app.profile.save();
    }
  } else if (index == wrapIndex) {
    toggleWrap(app);
  } else if (index == soundIndex) {
    toggleSound(app);
  }
}

void activateRow(App &app, int index, bool titleMenu) {
  const int speedIndex = titleMenu ? 1 : 2;
  const int wrapIndex = titleMenu ? 2 : 3;
  const int soundIndex = titleMenu ? 3 : 4;

  if (titleMenu) {
    if (index == 0) {
      startGame(app);
    } else if (index == speedIndex) {
      setSpeed(app, app.profile.speedLevel + 1);
      app.profile.save();
      app.audio.play(Sfx::Select);
    } else if (index == wrapIndex) {
      toggleWrap(app);
    } else if (index == soundIndex) {
      toggleSound(app);
    } else {
      app.audio.play(Sfx::Back);
      app.running = false;
    }
    return;
  }

  if (index == 0) {
    resumeGame(app);
  } else if (index == 1) {
    startGame(app);
  } else if (index == speedIndex) {
    setSpeed(app, app.profile.speedLevel + 1);
    app.profile.save();
    app.audio.play(Sfx::Select);
  } else if (index == wrapIndex) {
    toggleWrap(app);
  } else if (index == soundIndex) {
    toggleSound(app);
  } else {
    app.profile.save();
    app.screen = Screen::Title;
    app.audio.play(Sfx::Back);
  }
}

void handleKey(App &app, SDL_Keycode key) {
  if (key == SDLK_F11) {
    toggleFullscreen(app);
    return;
  }
  if (key == SDLK_M) {
    toggleSound(app);
    return;
  }
  if (key >= SDLK_1 && key <= SDLK_5) {
    if (app.screen == Screen::Title || app.screen == Screen::Paused) {
      setSpeed(app, static_cast<int>(key - SDLK_1));
      app.profile.save();
      app.audio.play(Sfx::Select);
    }
    return;
  }

  switch (app.screen) {
    case Screen::Title:
      switch (key) {
        case SDLK_UP:
        case SDLK_W:
          app.menuSel = (app.menuSel + 4) % 5;
          app.audio.play(Sfx::Move);
          break;
        case SDLK_DOWN:
        case SDLK_S:
          app.menuSel = (app.menuSel + 1) % 5;
          app.audio.play(Sfx::Move);
          break;
        case SDLK_LEFT:
        case SDLK_A:
          adjustSetting(app, app.menuSel, -1, true);
          break;
        case SDLK_RIGHT:
        case SDLK_D:
          adjustSetting(app, app.menuSel, 1, true);
          break;
        case SDLK_RETURN:
        case SDLK_SPACE:
          activateRow(app, app.menuSel, true);
          break;
        case SDLK_ESCAPE:
          app.audio.play(Sfx::Back);
          app.running = false;
          break;
        default:
          break;
      }
      break;

    case Screen::Playing:
      switch (key) {
        case SDLK_UP:
        case SDLK_W:
          app.game.queueTurn(Dir::Up);
          break;
        case SDLK_DOWN:
        case SDLK_S:
          app.game.queueTurn(Dir::Down);
          break;
        case SDLK_LEFT:
        case SDLK_A:
          app.game.queueTurn(Dir::Left);
          break;
        case SDLK_RIGHT:
        case SDLK_D:
          app.game.queueTurn(Dir::Right);
          break;
        case SDLK_P:
        case SDLK_ESCAPE:
          pauseGame(app);
          break;
        default:
          break;
      }
      break;

    case Screen::Paused:
      switch (key) {
        case SDLK_UP:
        case SDLK_W:
          app.pauseSel = (app.pauseSel + 5) % 6;
          app.audio.play(Sfx::Move);
          break;
        case SDLK_DOWN:
        case SDLK_S:
          app.pauseSel = (app.pauseSel + 1) % 6;
          app.audio.play(Sfx::Move);
          break;
        case SDLK_LEFT:
        case SDLK_A:
          adjustSetting(app, app.pauseSel, -1, false);
          break;
        case SDLK_RIGHT:
        case SDLK_D:
          adjustSetting(app, app.pauseSel, 1, false);
          break;
        case SDLK_RETURN:
        case SDLK_SPACE:
          activateRow(app, app.pauseSel, false);
          break;
        case SDLK_P:
        case SDLK_ESCAPE:
          resumeGame(app);
          break;
        default:
          break;
      }
      break;

    case Screen::GameOver:
      switch (key) {
        case SDLK_RETURN:
        case SDLK_SPACE:
          startGame(app);
          break;
        case SDLK_ESCAPE:
          app.screen = Screen::Title;
          app.audio.play(Sfx::Back);
          break;
        default:
          break;
      }
      break;
  }
}

void updateParticles(App &app, float dt) {
  for (auto &p : app.particles) {
    p.life -= dt;
    p.vy += 680.0f * dt;
    p.vx *= (1.0f - 1.2f * dt);
    p.x += p.vx * dt;
    p.y += p.vy * dt;
  }
  app.particles.erase(std::remove_if(app.particles.begin(), app.particles.end(),
                                     [](const Particle &p) { return p.life <= 0.0f; }),
                      app.particles.end());

  for (auto &p : app.popups) {
    p.life -= dt;
    p.y -= 24.0f * dt;
  }
  app.popups.erase(std::remove_if(app.popups.begin(), app.popups.end(),
                                  [](const Popup &p) { return p.life <= 0.0f; }),
                   app.popups.end());
}

void update(App &app, float dt) {
  app.time += dt;
  app.flash = std::max(0.0f, app.flash - dt * 1.5f);
  updateParticles(app, dt);

  if (app.screen == Screen::Playing && !app.dying) {
    StepResult result = app.game.tick(static_cast<double>(dt) * 1000.0);
    if (result == StepResult::Ate) {
      SDL_FPoint c = cellCenter(app.game.head());
      spawnEatParticles(app, c.x, c.y);
      app.popups.push_back({c.x, c.y - 10.0f, 0.85f, 0.85f, 10});
      app.flash = std::max(app.flash, 0.28f);
      app.flashColor = SDL_Color{200, 255, 225, 255};
      app.audio.play(Sfx::Eat);
    }
    if (!app.game.alive) beginDeath(app);
  }

  if (app.dying) {
    app.dyingT += dt;
    if (app.dyingT > 0.9f) {
      app.dying = false;
      app.screen = Screen::GameOver;
      if (app.newBest) app.audio.play(Sfx::NewBest);
    }
  }

  app.audio.update(static_cast<double>(dt));
}

// ---------------------------------------------------------------- drawing --

void drawBackground(App &app) {
  SDL_Renderer *r = app.renderer;
  gfx::verticalGradient(r, {0, 0, static_cast<float>(kWinW), static_cast<float>(kWinH)}, kBgTop, kBgBottom);

  struct Blob {
    float x, y, phase, speed, radius;
    SDL_Color color;
  };
  static const Blob blobs[] = {
      {0.18f, 0.26f, 0.4f, 0.11f, 250.0f, {23, 150, 104, 255}},
      {0.83f, 0.17f, 2.1f, 0.09f, 280.0f, {46, 74, 143, 255}},
      {0.58f, 0.94f, 4.0f, 0.07f, 320.0f, {106, 42, 90, 255}},
  };
  for (const auto &b : blobs) {
    float x = (b.x + std::sin(app.time * b.speed + b.phase) * 0.10f) * kWinW;
    float y = (b.y + std::cos(app.time * b.speed * 0.8f + b.phase) * 0.08f) * kWinH;
    gfx::fillCircle(r, x, y, b.radius, gfx::alpha(b.color, 16), 44);
    gfx::fillCircle(r, x, y, b.radius * 0.62f, gfx::alpha(b.color, 10), 40);
  }
}

void drawHud(App &app) {
  SDL_Renderer *r = app.renderer;
  font::drawGradient(r, "SNAKE", 32, 26, 4, kHead, kAccentDeep);

  font::drawAligned(r, "SCORE", 480, 14, 2, kDim, font::Align::Center);
  font::drawAligned(r, scoreText(app.game.score), 480, 30, 4, kText, font::Align::Center);

  font::drawAligned(r, "BEST", 928, 14, 2, kDim, font::Align::Right);
  font::drawAligned(r, scoreText(app.profile.best), 928, 30, 4,
                    app.newBest ? kGold : (app.profile.best > 0 ? kText : kDimmer), font::Align::Right);

  gfx::fillRect(r, {32, 74, 896, 1}, gfx::alpha(kBorder, 200));
}

void drawBoardBase(SDL_Renderer *r) {
  SDL_FRect outer{kBoardX - 8, kBoardY - 8, kBoardW + 16, kBoardH + 16};
  gfx::fillRoundedRect(r, {outer.x - 4, outer.y - 4, outer.w + 8, outer.h + 8}, 22, gfx::alpha(kAccent, 12));
  gfx::fillRoundedRect(r, outer, 18, kPanel);

  for (int y = 0; y < Game::Rows; ++y) {
    for (int x = 0; x < Game::Cols; ++x) {
      SDL_Color c = ((x + y) & 1) ? kCellA : kCellB;
      gfx::fillRect(r, {kBoardX + x * kCell, kBoardY + y * kCell, kCell, kCell}, c);
    }
  }

  gfx::strokeRoundedRect(r, outer, 18, kBorder, 2.0f);
}

void drawApple(SDL_Renderer *r, const Game &g, float t) {
  if (g.apple.x < 0) return;
  const float cx = kBoardX + (g.apple.x + 0.5f) * kCell;
  const float cy = kBoardY + (g.apple.y + 0.5f) * kCell;
  const float pulse = 1.0f + std::sin(t * 4.2f) * 0.045f;
  const float radius = 11.2f * pulse;

  gfx::fillCircle(r, cx, cy, radius + 11.0f, gfx::alpha(kApple, 24), 36);
  gfx::fillCircle(r, cx, cy + 1.5f, radius + 3.0f, kAppleDark);
  gfx::fillCircle(r, cx, cy, radius, kApple);
  gfx::fillCircle(r, cx - radius * 0.34f, cy - radius * 0.38f, radius * 0.24f,
                  SDL_Color{255, 240, 240, 190}, 16);
  gfx::fillCapsule(r, cx + 1.5f, cy - radius + 1.0f, cx + 3.5f, cy - radius - 7.0f, 2.0f, kStem);
  gfx::fillCapsule(r, cx + 4.0f, cy - radius - 6.0f, cx + 10.0f, cy - radius - 9.5f, 3.1f, kLeaf);
}

void drawSnake(App &app) {
  SDL_Renderer *r = app.renderer;
  const Game &g = app.game;
  const bool dead = app.dying || app.screen == Screen::GameOver;
  const size_t n = g.cells.size();
  if (n == 0) return;

  const float p = dead ? 1.0f : g.progress();
  const float bodyR = kCell * 0.36f;
  const SDL_Color deadTint{96, 48, 58, 255};

  auto bodyColor = [&](size_t i) {
    float f = static_cast<float>(i) / static_cast<float>(std::max<size_t>(1, n - 1));
    SDL_Color c = gfx::mix(kSnakeHead, kSnakeTail, std::pow(f, 0.72f));
    if (dead) c = gfx::mix(c, deadTint, 0.55f);
    return c;
  };

  SDL_FPoint head;
  if (dead) {
    head = {deathX(g), deathY(g)};
  } else {
    IVec2 d = dirVec(g.dir);
    head = cellCenter(g.cells.front());
    head.x += static_cast<float>(d.x) * p * kCell;
    head.y += static_cast<float>(d.y) * p * kCell;
  }
  const SDL_FPoint neck = cellCenter(g.cells.front());

  SDL_FPoint tail = cellCenter(g.cells.back());
  bool tailAtSeam = false;
  if (n >= 2) {
    IVec2 prev = g.cells[n - 2];
    IVec2 last = g.cells.back();
    bool adjacent = std::abs(prev.x - last.x) + std::abs(prev.y - last.y) == 1;
    tailAtSeam = !adjacent;
    if (!dead && adjacent && !g.willEat()) {
      SDL_FPoint prevCenter = cellCenter(prev);
      tail.x += (prevCenter.x - tail.x) * p;
      tail.y += (prevCenter.y - tail.y) * p;
    }
  }

  struct Segment {
    SDL_FPoint a;
    SDL_FPoint b;
    size_t color;
  };
  std::vector<Segment> segments;
  segments.reserve(n);
  for (size_t i = 0; i + 1 < n; ++i) {
    IVec2 ca = g.cells[i];
    IVec2 cb = g.cells[i + 1];
    SDL_FPoint a = cellCenter(ca);
    SDL_FPoint b = (i + 2 == n) ? tail : cellCenter(cb);
    int dx = cb.x - ca.x;
    int dy = cb.y - ca.y;
    if (std::abs(dx) + std::abs(dy) == 1) {
      segments.push_back({a, b, i});
      continue;
    }

    // The body crosses a wrap seam: draw the halves that leave and re-enter an edge.
    SDL_FPoint outEdge = a;
    SDL_FPoint inEdge = b;
    if (dx > 1) {
      outEdge.x = kBoardX;
      inEdge.x = kBoardX + kBoardW;
    } else if (dx < -1) {
      outEdge.x = kBoardX + kBoardW;
      inEdge.x = kBoardX;
    } else if (dy > 1) {
      outEdge.y = kBoardY;
      inEdge.y = kBoardY + kBoardH;
    } else if (dy < -1) {
      outEdge.y = kBoardY + kBoardH;
      inEdge.y = kBoardY;
    }
    segments.push_back({a, outEdge, i});
    segments.push_back({inEdge, b, i});
  }

  // Glow and outline pass.
  if (!dead) gfx::fillCircle(r, head.x, head.y, bodyR + 12.0f, gfx::alpha(kAccent, 18), 36);
  for (const auto &seg : segments) {
    gfx::fillCapsule(r, seg.a.x, seg.a.y, seg.b.x, seg.b.y, bodyR + 2.4f, kSnakeOutline);
  }
  gfx::fillCapsule(r, neck.x, neck.y, head.x, head.y, bodyR + 2.4f, kSnakeOutline);
  gfx::fillCircle(r, head.x, head.y, bodyR + 2.8f, kSnakeOutline);
  if (tailAtSeam && !dead) {
    float shrink = g.willEat() ? 1.0f : std::max(0.0f, 1.0f - p);
    gfx::fillCircle(r, tail.x, tail.y, (bodyR + 2.4f) * shrink, kSnakeOutline);
  }

  // Body colour pass.
  for (const auto &seg : segments) {
    gfx::fillCapsule(r, seg.a.x, seg.a.y, seg.b.x, seg.b.y, bodyR, bodyColor(seg.color));
  }
  if (tailAtSeam && !dead) {
    float shrink = g.willEat() ? 1.0f : std::max(0.0f, 1.0f - p);
    gfx::fillCircle(r, tail.x, tail.y, bodyR * shrink, bodyColor(n - 1));
  }
  gfx::fillCapsule(r, neck.x, neck.y, head.x, head.y, bodyR, bodyColor(0));
  gfx::fillCircle(r, head.x, head.y, bodyR + 1.4f, dead ? gfx::mix(kHeadFill, deadTint, 0.6f) : kHeadFill);

  auto drawEyes = [&](SDL_FPoint h) {
    IVec2 d = dirVec(g.dir);
    const float fx = static_cast<float>(d.x);
    const float fy = static_cast<float>(d.y);
    const float px = -fy;
    const float py = fx;
    for (int side = -1; side <= 1; side += 2) {
      float ex = h.x + fx * 4.0f + px * 5.8f * static_cast<float>(side);
      float ey = h.y + fy * 4.0f + py * 5.8f * static_cast<float>(side);
      if (dead) {
        gfx::fillCapsule(r, ex - 2.4f, ey - 2.4f, ex + 2.4f, ey + 2.4f, 1.3f, kHead);
        gfx::fillCapsule(r, ex - 2.4f, ey + 2.4f, ex + 2.4f, ey - 2.4f, 1.3f, kHead);
      } else {
        gfx::fillCircle(r, ex, ey, 3.6f, kSnakeOutline, 20);
        gfx::fillCircle(r, ex, ey, 2.9f, SDL_Color{246, 255, 251, 255}, 20);
        gfx::fillCircle(r, ex + fx * 1.2f, ey + fy * 1.2f, 1.55f, kSnakeOutline, 16);
      }
    }
  };
  drawEyes(head);

  // Wrapped head copy so crossing an edge reads as coming out the other side.
  if (!dead && g.wrap) {
    SDL_FPoint copy = head;
    bool visible = false;
    if (copy.x < kBoardX) {
      copy.x += kBoardW;
      visible = true;
    } else if (copy.x > kBoardX + kBoardW) {
      copy.x -= kBoardW;
      visible = true;
    }
    if (copy.y < kBoardY) {
      copy.y += kBoardH;
      visible = true;
    } else if (copy.y > kBoardY + kBoardH) {
      copy.y -= kBoardH;
      visible = true;
    }
    if (visible) {
      IVec2 d = dirVec(g.dir);
      SDL_FPoint back = {copy.x - static_cast<float>(d.x) * p * kCell,
                         copy.y - static_cast<float>(d.y) * p * kCell};
      gfx::fillCapsule(r, back.x, back.y, copy.x, copy.y, bodyR + 2.4f, kSnakeOutline);
      gfx::fillCapsule(r, back.x, back.y, copy.x, copy.y, bodyR, bodyColor(0));
      gfx::fillCircle(r, copy.x, copy.y, bodyR + 1.4f, kHeadFill);
      drawEyes(copy);
    }
  }
}

void drawParticles(App &app) {
  SDL_Renderer *r = app.renderer;
  for (const auto &p : app.particles) {
    float f = std::clamp(p.life / p.maxLife, 0.0f, 1.0f);
    gfx::fillCircle(r, p.x, p.y, p.size * (0.35f + 0.65f * f), gfx::alpha(p.color, static_cast<int>(250 * f)),
                    14);
  }
  for (const auto &p : app.popups) {
    float f = std::clamp(p.life / p.maxLife, 0.0f, 1.0f);
    font::drawAligned(r, "+" + std::to_string(p.value), p.x, p.y, 2, gfx::alpha(kGold, static_cast<int>(255 * f)),
                      font::Align::Center);
  }
}

void drawFooter(App &app) {
  SDL_Renderer *r = app.renderer;
  const float y = 660.0f;

  font::draw(r, "SPEED", 80, y, 2, kDim);
  float bx = 80.0f + font::width("SPEED", 2) + 12.0f;
  for (int i = 0; i < kSpeedLevels; ++i) {
    SDL_Color c = i <= app.game.speedLevel ? kAccent : gfx::alpha(kBorder, 255);
    gfx::fillRoundedRect(r, {bx + static_cast<float>(i) * 12.0f, y + 2.0f, 8.0f, 11.0f}, 2.0f, c);
  }

  const char *speedName = Game::speedName(app.game.speedLevel);
  float lx = bx + kSpeedLevels * 12.0f + 8.0f;
  font::draw(r, speedName, lx, y, 2, kText);

  float dotX = lx + font::width(speedName, 2) + 12.0f;
  gfx::fillCircle(r, dotX, y + 7.0f, 2.4f, kDimmer);

  float wx = dotX + 12.0f;
  if (app.game.wrap) {
    font::draw(r, "WRAP ON", wx, y, 2, kAccent);
  } else {
    font::draw(r, "WALLS", wx, y, 2, kRed);
  }

  std::string hint = "P PAUSE   F11 FULL   M SOUND ";
  hint += app.profile.sound ? "ON" : "OFF";
  font::drawAligned(r, hint, 880, y, 2, kDim, font::Align::Right);
}

void drawPanel(SDL_Renderer *r, const SDL_FRect &card, float radius) {
  gfx::fillRoundedRect(r, {card.x - 3, card.y - 3, card.w + 6, card.h + 6}, radius + 3, gfx::alpha(kAccent, 12));
  gfx::fillRoundedRect(r, card, radius, kPanel);
  gfx::strokeRoundedRect(r, card, radius, kBorder, 2.0f);
}

void drawMenuRows(SDL_Renderer *r, float x, float w, float startY, float rowH,
                  const std::vector<MenuRow> &rows, int selected, bool showValues) {
  for (size_t i = 0; i < rows.size(); ++i) {
    const bool sel = static_cast<int>(i) == selected;
    const float rowY = startY + static_cast<float>(i) * rowH;
    const float centerY = rowY + rowH * 0.5f;

    if (sel) {
      SDL_FRect pill{x + 12.0f, rowY + 4.0f, w - 24.0f, rowH - 8.0f};
      gfx::fillRoundedRect(r, pill, 10.0f, gfx::alpha(kAccent, 26));
      gfx::strokeRoundedRect(r, pill, 10.0f, gfx::alpha(kAccent, 95), 1.5f);
      gfx::fillRoundedRect(r, {x + 18.0f, rowY + 10.0f, 3.0f, rowH - 20.0f}, 1.5f, kAccent);
    }

    font::draw(r, rows[i].label, x + 34.0f, std::round(centerY - 10.5f), 3, sel ? kText : kDim);

    if (showValues && !rows[i].value.empty()) {
      std::string value = sel ? "< " + rows[i].value + " >" : rows[i].value;
      font::drawAligned(r, value, x + w - 26.0f, std::round(centerY - 7.0f), 2,
                        sel ? kAccent : kDimmer, font::Align::Right);
    } else if (sel && rows[i].value.empty()) {
      font::drawAligned(r, ">", x + w - 26.0f, std::round(centerY - 7.0f), 2, kAccent,
                        font::Align::Right);
    }
  }
}

void drawMascot(App &app) {
  SDL_Renderer *r = app.renderer;
  constexpr int count = 12;
  const float headX = 480.0f + 92.0f;
  const float baseY = 208.0f;

  SDL_FPoint pts[count];
  float radii[count];
  for (int i = 0; i < count; ++i) {
    float ph = static_cast<float>(i);
    pts[i].x = headX - ph * 15.0f + std::sin(app.time * 2.0f - ph * 0.5f) * 3.0f;
    pts[i].y = baseY + std::sin(app.time * 2.4f - ph * 0.42f) * 8.0f;
    radii[i] = 5.0f + (1.0f - ph / static_cast<float>(count)) * 6.0f;
  }

  for (int i = count - 1; i >= 0; --i) {
    gfx::fillCircle(r, pts[i].x, pts[i].y, radii[i] + 2.0f, kSnakeOutline);
  }
  for (int i = 0; i + 1 < count; ++i) {
    float rad = (radii[i] + radii[i + 1]) * 0.5f + 2.0f;
    gfx::fillCapsule(r, pts[i].x, pts[i].y, pts[i + 1].x, pts[i + 1].y, rad, kSnakeOutline);
  }
  for (int i = 0; i + 1 < count; ++i) {
    float rad = (radii[i] + radii[i + 1]) * 0.5f;
    float f = static_cast<float>(i) / static_cast<float>(count);
    gfx::fillCapsule(r, pts[i].x, pts[i].y, pts[i + 1].x, pts[i + 1].y, rad,
                     gfx::mix(kSnakeHead, kSnakeTail, f));
  }
  for (int i = count - 1; i >= 0; --i) {
    float f = static_cast<float>(i) / static_cast<float>(count);
    gfx::fillCircle(r, pts[i].x, pts[i].y, radii[i], gfx::mix(kSnakeHead, kSnakeTail, f));
  }

  const SDL_FPoint h = pts[0];
  gfx::fillCircle(r, h.x, h.y, radii[0] + 1.0f, kHeadFill);
  gfx::fillCircle(r, h.x + 2.5f, h.y - 3.4f, 2.1f, SDL_Color{246, 255, 251, 255}, 16);
  gfx::fillCircle(r, h.x + 2.5f, h.y + 3.4f, 2.1f, SDL_Color{246, 255, 251, 255}, 16);
  gfx::fillCircle(r, h.x + 3.6f, h.y - 3.4f, 1.0f, kSnakeOutline, 12);
  gfx::fillCircle(r, h.x + 3.6f, h.y + 3.4f, 1.0f, kSnakeOutline, 12);
}

void drawTitle(App &app) {
  SDL_Renderer *r = app.renderer;

  font::drawAligned(r, "A NEON SNAKE CLASSIC", 480, 48, 2, kDim, font::Align::Center);
  font::drawAligned(r, "SNAKE", 484, 92, 10, SDL_Color{2, 12, 8, 255}, font::Align::Center);
  font::drawGradientAligned(r, "SNAKE", 480, 88, 10, kHead, kAccentDeep, font::Align::Center);

  drawMascot(app);

  SDL_FRect pill{370, 246, 220, 34};
  gfx::fillRoundedRect(r, pill, 17, gfx::alpha(kPanelSoft, 230));
  gfx::strokeRoundedRect(r, pill, 17, kBorder, 1.5f);
  font::drawAligned(r, "BEST", 466, 256, 2, kDim, font::Align::Right);
  font::draw(r, scoreText(app.profile.best), 482, 256, 2,
             app.profile.best > 0 ? kGold : kDim);

  const SDL_FRect card{300, 306, 360, 268};
  drawPanel(r, card, 18);

  std::vector<MenuRow> rows = {
      {"PLAY", ""},
      {"SPEED", Game::speedName(app.profile.speedLevel)},
      {"WRAP", app.profile.wrap ? "ON" : "OFF"},
      {"SOUND", app.profile.sound ? "ON" : "OFF"},
      {"QUIT", ""},
  };
  drawMenuRows(r, card.x, card.w, 330, 44, rows, app.menuSel, true);

  font::drawAligned(r, "ARROWS SELECT   ENTER CONFIRM   M SOUND   ESC QUIT", 480, 664, 2, kDim,
                    font::Align::Center);
}

void drawPauseOverlay(App &app) {
  SDL_Renderer *r = app.renderer;
  gfx::fillRect(r, {0, 0, static_cast<float>(kWinW), static_cast<float>(kWinH)}, SDL_Color{3, 6, 12, 200});

  const SDL_FRect card{300, 170, 360, 400};
  drawPanel(r, card, 20);

  font::drawAligned(r, "PAUSED", 480, 196, 6, kText, font::Align::Center);
  gfx::fillRect(r, {340, 258, 280, 1}, gfx::alpha(kBorder, 255));

  std::vector<MenuRow> rows = {
      {"RESUME", ""},
      {"RESTART", ""},
      {"SPEED", Game::speedName(app.profile.speedLevel)},
      {"WRAP", app.profile.wrap ? "ON" : "OFF"},
      {"SOUND", app.profile.sound ? "ON" : "OFF"},
      {"MAIN MENU", ""},
  };
  drawMenuRows(r, card.x, card.w, 274, 40, rows, app.pauseSel, true);

  font::drawAligned(r, "ESC RESUME   ENTER SELECT", 480, 538, 2, kDim, font::Align::Center);
}

void drawGameOver(App &app) {
  SDL_Renderer *r = app.renderer;
  gfx::fillRect(r, {0, 0, static_cast<float>(kWinW), static_cast<float>(kWinH)}, SDL_Color{3, 5, 10, 205});

  const SDL_FRect card{160, 160, 640, 380};
  drawPanel(r, card, 20);
  gfx::fillRect(r, {520, 196, 1, 308}, gfx::alpha(kBorder, 220));

  font::drawAligned(r, "GAME OVER", 340, 190, 6, kText, font::Align::Center);

  font::drawAligned(r, "SCORE", 265, 270, 2, kDim, font::Align::Center);
  font::drawAligned(r, scoreText(app.game.score), 265, 288, 4, kText, font::Align::Center);
  font::drawAligned(r, "BEST", 415, 270, 2, kDim, font::Align::Center);
  font::drawAligned(r, scoreText(app.profile.best), 415, 288, 4,
                    app.profile.best > 0 ? kGold : kDimmer, font::Align::Center);

  if (app.newBest && std::sin(app.time * 6.0f) > -0.25f) {
    font::drawAligned(r, "NEW BEST!", 340, 336, 3, kGold, font::Align::Center);
  }

  font::drawAligned(r, "TOP RUNS", 660, 196, 2, kDim, font::Align::Center);
  for (int i = 0; i < 5; ++i) {
    int value = app.profile.topScores[static_cast<size_t>(i)];
    float y = 230.0f + static_cast<float>(i) * 34.0f;
    font::drawAligned(r, std::to_string(i + 1), 588, y, 3, kDimmer, font::Align::Right);
    font::drawAligned(r, value > 0 ? scoreText(value) : "-----", 748, y, 3,
                      value > 0 ? kText : kDimmer, font::Align::Right);
  }

  font::drawAligned(r, "ENTER PLAY AGAIN", 340, 424, 3, kAccent, font::Align::Center);
  font::drawAligned(r, "ESC MAIN MENU", 340, 456, 2, kDim, font::Align::Center);
}

void drawGame(App &app) {
  SDL_Renderer *r = app.renderer;
  drawHud(app);
  drawBoardBase(r);

  SDL_Rect clip{static_cast<int>(kBoardX), static_cast<int>(kBoardY), static_cast<int>(kBoardW),
                static_cast<int>(kBoardH)};
  SDL_SetRenderClipRect(r, &clip);
  drawApple(r, app.game, app.time);
  drawSnake(app);
  SDL_SetRenderClipRect(r, nullptr);

  drawParticles(app);
  drawFooter(app);

  if (app.flash > 0.001f) {
    gfx::fillRect(r, {0, 0, static_cast<float>(kWinW), static_cast<float>(kWinH)},
                  gfx::alpha(app.flashColor, static_cast<int>(app.flash * 80.0f)));
  }

  if (app.screen == Screen::Paused) drawPauseOverlay(app);
  if (app.screen == Screen::GameOver) drawGameOver(app);
}

void render(App &app) {
  SDL_Renderer *r = app.renderer;
  SDL_SetRenderDrawColor(r, 0, 0, 0, 255);
  SDL_RenderClear(r);

  drawBackground(app);

  if (app.screen == Screen::Title) {
    drawTitle(app);
  } else {
    drawGame(app);
  }
}

}  // namespace

int main(int argc, char **argv) {
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--selftest") == 0) {
      return runSelfTest();
    }
  }

  SDL_SetAppMetadata("Snake", "1.0", "com.flock.snake");

  if (!SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS)) {
    std::fprintf(stderr, "SDL init failed: %s\n", SDL_GetError());
    return 1;
  }
  if (!SDL_InitSubSystem(SDL_INIT_AUDIO)) {
    SDL_Log("audio subsystem unavailable: %s", SDL_GetError());
  }

  App app;
  if (!SDL_CreateWindowAndRenderer("Snake", kWinW, kWinH,
                                   SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY, &app.window,
                                   &app.renderer)) {
    std::fprintf(stderr, "window creation failed: %s\n", SDL_GetError());
    SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "Snake", "Could not create the game window.",
                             nullptr);
    SDL_Quit();
    return 1;
  }

  SDL_SetWindowMinimumSize(app.window, 640, 480);
  SDL_SetWindowPosition(app.window, SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED);
  SDL_SetRenderLogicalPresentation(app.renderer, kWinW, kWinH, SDL_LOGICAL_PRESENTATION_LETTERBOX);
  if (!SDL_SetRenderVSync(app.renderer, 1)) {
    SDL_Log("vsync unavailable: %s", SDL_GetError());
  }
  SDL_SetRenderDrawBlendMode(app.renderer, SDL_BLENDMODE_BLEND);

  app.profile.load();
  app.audio.init();
  app.audio.setEnabled(app.profile.sound);

  app.game.setSpeedLevel(app.profile.speedLevel);
  app.game.setWrap(app.profile.wrap);
  app.game.reset(0x5EED1234u);

  Uint64 last = SDL_GetPerformanceCounter();
  const double freq = static_cast<double>(SDL_GetPerformanceFrequency());

  while (app.running) {
    SDL_Event event;
    while (SDL_PollEvent(&event)) {
      switch (event.type) {
        case SDL_EVENT_QUIT:
          app.running = false;
          break;
        case SDL_EVENT_KEY_DOWN:
          if (!event.key.repeat) handleKey(app, event.key.key);
          break;
        case SDL_EVENT_WINDOW_FOCUS_LOST:
          if (app.screen == Screen::Playing && !app.dying) pauseGame(app);
          break;
        default:
          break;
      }
    }

    Uint64 now = SDL_GetPerformanceCounter();
    float dt = static_cast<float>((now - last) / freq);
    last = now;
    dt = std::clamp(dt, 0.0f, 0.05f);

    update(app, dt);
    render(app);
    SDL_RenderPresent(app.renderer);
  }

  app.profile.save();
  app.audio.shutdown();
  SDL_DestroyRenderer(app.renderer);
  SDL_DestroyWindow(app.window);
  SDL_Quit();
  return 0;
}
