#include "profile.h"

#include <SDL3/SDL.h>

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>

namespace {

std::string configPath() {
  static std::string cached;
  static bool resolved = false;
  if (resolved) return cached;
  resolved = true;

  char *pref = SDL_GetPrefPath("Flock", "Snake");
  if (pref) {
    cached = std::string(pref) + "profile.txt";
    SDL_free(pref);
  } else {
    cached = "snake-profile.txt";
  }
  return cached;
}

std::string trimmed(const std::string &s) {
  size_t a = s.find_first_not_of(" \t\r\n");
  if (a == std::string::npos) return "";
  size_t b = s.find_last_not_of(" \t\r\n");
  return s.substr(a, b - a + 1);
}

}  // namespace

void Profile::load() {
  std::ifstream in(configPath());
  if (!in) return;

  std::string line;
  while (std::getline(in, line)) {
    line = trimmed(line);
    if (line.empty() || line[0] == '#') continue;
    size_t eq = line.find('=');
    if (eq == std::string::npos) continue;
    std::string key = trimmed(line.substr(0, eq));
    std::string value = trimmed(line.substr(eq + 1));

    if (key == "top") {
      std::stringstream ss(value);
      std::string part;
      int i = 0;
      while (i < 5 && std::getline(ss, part, ',')) {
        topScores[static_cast<size_t>(i++)] = std::max(0, std::atoi(trimmed(part).c_str()));
      }
    } else if (key == "best") {
      best = std::max(0, std::atoi(value.c_str()));
    } else if (key == "speed") {
      speedLevel = std::clamp(std::atoi(value.c_str()), 0, 4);
    } else if (key == "wrap") {
      wrap = std::atoi(value.c_str()) != 0;
    } else if (key == "sound") {
      sound = std::atoi(value.c_str()) != 0;
    }
  }

  std::sort(topScores.begin(), topScores.end(), std::greater<int>());
  best = std::max(best, topScores[0]);
}

void Profile::save() const {
  std::string path = configPath();
  if (path.empty()) return;
  const std::string tmp = path + ".tmp";

  std::ofstream out(tmp, std::ios::trunc);
  if (!out) return;
  out << "# Snake profile\n";
  out << "best=" << best << "\n";
  out << "top=";
  for (size_t i = 0; i < topScores.size(); ++i) {
    if (i) out << ',';
    out << topScores[i];
  }
  out << "\n";
  out << "speed=" << speedLevel << "\n";
  out << "wrap=" << (wrap ? 1 : 0) << "\n";
  out << "sound=" << (sound ? 1 : 0) << "\n";
  out.close();

  if (std::rename(tmp.c_str(), path.c_str()) != 0) {
    std::remove(tmp.c_str());
  }
}

bool Profile::recordScore(int score) {
  if (score <= 0) return false;
  bool newBest = score > best;
  best = std::max(best, score);

  int pos = 5;
  for (int i = 0; i < 5; ++i) {
    if (score > topScores[static_cast<size_t>(i)]) {
      pos = i;
      break;
    }
  }
  if (pos < 5) {
    for (int i = 4; i > pos; --i) topScores[static_cast<size_t>(i)] = topScores[static_cast<size_t>(i - 1)];
    topScores[static_cast<size_t>(pos)] = score;
  }
  return newBest;
}
