#pragma once

#include <SDL3/SDL.h>

#include <array>
#include <cstdint>
#include <vector>

enum class Sfx { Move, Select, Back, Pause, Eat, Die, Start, NewBest, Count };

// Tiny procedural sound engine: every effect is synthesised at start-up and
// mixed into an SDL audio stream on the fly.
class Audio {
 public:
  bool init();
  void shutdown();
  void update(double dtSec);
  void play(Sfx sfx);
  void setEnabled(bool on);
  bool enabled() const { return enabled_; }

 private:
  void buildSounds();

  struct Voice {
    size_t index = 0;
    size_t pos = 0;
    float gain = 1.0f;
  };

  static constexpr size_t kSoundCount = static_cast<size_t>(Sfx::Count);

  SDL_AudioStream *stream_ = nullptr;
  bool enabled_ = true;
  std::array<std::vector<int16_t>, kSoundCount> sounds_;
  std::vector<Voice> voices_;
  std::vector<float> mix_;
  std::vector<int16_t> out_;
  double pending_ = 0.0;
};
