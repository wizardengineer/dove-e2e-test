#include "audio.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <initializer_list>

namespace {

constexpr int kRate = 48000;
constexpr double kPi = 3.14159265358979323846;

enum class Wave { Sine, Chip, Saw, Triangle };

struct Note {
  double start;
  double dur;
  double f0;
  double f1;
  float gain;
  Wave wave;
  float noise;
};

void addNote(std::vector<float> &buf, const Note &n) {
  if (n.dur <= 0.0) return;
  const int offset = static_cast<int>(n.start * kRate);
  const int count = static_cast<int>(n.dur * kRate);
  if (count <= 0) return;
  if (static_cast<int>(buf.size()) < offset + count) {
    buf.resize(static_cast<size_t>(offset + count), 0.0f);
  }

  double phase = 0.0;
  uint32_t noiseState = 0x9E3779B9u ^ static_cast<uint32_t>(offset * 1103 + 7);
  const double attack = std::min(0.006, n.dur * 0.25);
  const double releaseStart = n.dur * 0.55;

  for (int i = 0; i < count; ++i) {
    const double t = static_cast<double>(i) / kRate;
    const double f = n.f0 + (n.f1 - n.f0) * (t / n.dur);
    phase += 2.0 * kPi * f / kRate;
    if (phase > 2.0 * kPi * 4096.0) phase -= 2.0 * kPi * 4096.0;

    double s = 0.0;
    switch (n.wave) {
      case Wave::Sine:
        s = std::sin(phase);
        break;
      case Wave::Chip:
        s = std::sin(phase) + 0.33 * std::sin(phase * 3.0) + 0.12 * std::sin(phase * 5.0);
        break;
      case Wave::Saw: {
        double x = phase / (2.0 * kPi);
        s = 2.0 * (x - std::floor(x + 0.5));
        break;
      }
      case Wave::Triangle: {
        double x = phase / (2.0 * kPi);
        s = 4.0 * std::abs(x - std::floor(x + 0.5)) - 1.0;
        break;
      }
    }

    double env = 1.0;
    if (t < attack) env = t / attack;
    if (t > releaseStart) {
      env *= std::max(0.0, (n.dur - t) / (n.dur - releaseStart));
    }

    float sample = static_cast<float>(s * env * n.gain);
    if (n.noise > 0.0f) {
      noiseState = noiseState * 1664525u + 1013904223u;
      float noise = static_cast<float>((noiseState >> 8) & 0xFFFFFFu) / 8388608.0f - 1.0f;
      sample += noise * n.noise * static_cast<float>(env);
    }
    buf[static_cast<size_t>(offset + i)] += sample;
  }
}

std::vector<int16_t> finish(std::vector<float> &buf) {
  if (buf.empty()) return {};
  const int fade = std::min<int>(static_cast<int>(buf.size()), kRate / 100);
  for (int i = 0; i < fade; ++i) {
    buf[buf.size() - 1 - static_cast<size_t>(i)] *= static_cast<float>(i) / static_cast<float>(fade);
  }
  std::vector<int16_t> out(buf.size());
  for (size_t i = 0; i < buf.size(); ++i) {
    float v = std::clamp(buf[i], -1.0f, 1.0f);
    out[i] = static_cast<int16_t>(std::lround(v * 30000.0f));
  }
  return out;
}

std::vector<int16_t> render(std::initializer_list<Note> notes) {
  std::vector<float> buf;
  for (const auto &n : notes) addNote(buf, n);
  return finish(buf);
}

}  // namespace

bool Audio::init() {
  SDL_AudioSpec spec;
  SDL_zero(spec);
  spec.format = SDL_AUDIO_S16;
  spec.channels = 1;
  spec.freq = kRate;

  stream_ = SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, &spec, nullptr, nullptr);
  if (!stream_) {
    SDL_Log("audio unavailable: %s", SDL_GetError());
    enabled_ = false;
    return false;
  }
  SDL_ResumeAudioStreamDevice(stream_);
  buildSounds();
  return true;
}

void Audio::shutdown() {
  voices_.clear();
  if (stream_) {
    SDL_DestroyAudioStream(stream_);
    stream_ = nullptr;
  }
}

void Audio::setEnabled(bool on) {
  enabled_ = on;
  if (!on) voices_.clear();
}

void Audio::play(Sfx sfx) {
  if (!stream_ || !enabled_) return;
  size_t index = static_cast<size_t>(sfx);
  if (index >= kSoundCount || sounds_[index].empty()) return;
  if (voices_.size() >= 12) voices_.erase(voices_.begin());
  voices_.push_back({index, 0, 1.0f});
}

void Audio::update(double dtSec) {
  if (!stream_ || !enabled_) return;
  pending_ += dtSec * kRate;
  int frames = static_cast<int>(pending_);
  if (frames <= 0) return;
  pending_ -= frames;
  frames = std::min(frames, kRate / 8);
  if (frames <= 0) return;

  mix_.assign(static_cast<size_t>(frames), 0.0f);
  for (auto it = voices_.begin(); it != voices_.end();) {
    const auto &buf = sounds_[it->index];
    size_t i = 0;
    for (; i < static_cast<size_t>(frames) && it->pos < buf.size(); ++i, ++it->pos) {
      mix_[i] += (static_cast<float>(buf[it->pos]) / 32768.0f) * it->gain;
    }
    if (it->pos >= buf.size()) {
      it = voices_.erase(it);
    } else {
      ++it;
    }
  }

  out_.resize(static_cast<size_t>(frames));
  for (int i = 0; i < frames; ++i) {
    float v = std::clamp(mix_[static_cast<size_t>(i)], -1.0f, 1.0f);
    out_[static_cast<size_t>(i)] = static_cast<int16_t>(std::lround(v * 30000.0f));
  }
  SDL_PutAudioStreamData(stream_, out_.data(), frames * 2);
}

void Audio::buildSounds() {
  using W = Wave;
  sounds_[static_cast<size_t>(Sfx::Move)] = render({
      {0.0, 0.028, 1250, 1250, 0.16f, W::Sine, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Select)] = render({
      {0.0, 0.05, 660, 660, 0.28f, W::Chip, 0.0f},
      {0.045, 0.075, 990, 990, 0.24f, W::Chip, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Back)] = render({
      {0.0, 0.05, 520, 520, 0.24f, W::Chip, 0.0f},
      {0.045, 0.07, 340, 340, 0.22f, W::Chip, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Pause)] = render({
      {0.0, 0.11, 460, 320, 0.24f, W::Sine, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Eat)] = render({
      {0.0, 0.06, 780, 980, 0.42f, W::Chip, 0.0f},
      {0.045, 0.07, 1180, 1460, 0.30f, W::Chip, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Die)] = render({
      {0.0, 0.55, 340, 62, 0.32f, W::Saw, 0.10f},
      {0.0, 0.22, 92, 48, 0.34f, W::Sine, 0.0f},
      {0.0, 0.14, 1400, 300, 0.18f, W::Triangle, 0.45f},
      {0.12, 0.32, 220, 110, 0.16f, W::Saw, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::Start)] = render({
      {0.0, 0.07, 392, 392, 0.24f, W::Chip, 0.0f},
      {0.06, 0.07, 523, 523, 0.24f, W::Chip, 0.0f},
      {0.12, 0.09, 659, 659, 0.24f, W::Chip, 0.0f},
      {0.18, 0.12, 784, 784, 0.26f, W::Chip, 0.0f},
  });

  sounds_[static_cast<size_t>(Sfx::NewBest)] = render({
      {0.0, 0.09, 523, 523, 0.26f, W::Chip, 0.0f},
      {0.08, 0.09, 659, 659, 0.26f, W::Chip, 0.0f},
      {0.16, 0.09, 784, 784, 0.26f, W::Chip, 0.0f},
      {0.24, 0.22, 1047, 1047, 0.28f, W::Chip, 0.0f},
      {0.24, 0.22, 523, 523, 0.12f, W::Sine, 0.0f},
  });
}
