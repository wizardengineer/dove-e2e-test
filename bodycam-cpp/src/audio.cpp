#include "audio.h"

#include <cmath>
#include <vector>

namespace
{
constexpr int   kSampleRate   = 44100;
constexpr int   kLoopSeconds  = 8;
constexpr float kFalloffRange = 40.0f;
constexpr int   kMaxVoices    = 9;

using Buf = std::vector<float>;

struct Rng
{
    unsigned int state = 0x2545F491u;

    float Next()
    {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        return static_cast<float>(state >> 8) / 16777216.0f;
    }

    float Signed() { return Next() * 2.0f - 1.0f; }
    float Range(float lo, float hi) { return lo + Next() * (hi - lo); }
};

struct Pool { Sound snd[kMaxVoices] = {}; int count = 0; int next = 0; };
struct Spatial { float volume; float pan; };

bool    audioReady = false, initialised = false, ambientWanted = false, footstepHigh = false;
Vector3 listenerPos = { 0.0f, 0.0f, 0.0f }, listenerRight = { 1.0f, 0.0f, 0.0f };
Rng     rng;

Pool  rifle, enemyGun, wallHit, fleshHit, footstep;
Sound dryFire = {}, reloadOut = {}, reloadIn = {}, adsIn = {};
Sound playerHurt = {}, playerDeath = {}, enemyFall = {}, hitTick = {}, killTick = {}, ambient = {};

Buf MakeBuffer(float seconds) { return Buf(static_cast<size_t>(seconds * kSampleRate), 0.0f); }

void AddNoise(Buf &b, float start, float dur, float amp, float decay, float attack)
{
    const size_t off = static_cast<size_t>(start * kSampleRate);
    const size_t len = static_cast<size_t>(dur * kSampleRate);

    for (size_t i = 0; i < len && off + i < b.size(); ++i)
    {
        const float t = static_cast<float>(i) / kSampleRate;
        float env = expf(-t * decay);
        if (attack > 0.0f && t < attack) env *= t / attack;
        b[off + i] += rng.Signed() * amp * env;
    }
}

void AddTone(Buf &b, float start, float dur, float f0, float f1, float amp, float decay, float attack)
{
    const size_t off = static_cast<size_t>(start * kSampleRate);
    const size_t len = static_cast<size_t>(dur * kSampleRate);
    float phase = 0.0f;

    for (size_t i = 0; i < len && off + i < b.size(); ++i)
    {
        const float t = static_cast<float>(i) / kSampleRate;
        const float freq = f1 + (f0 - f1) * expf(-t * 8.0f);
        float env = expf(-t * decay);
        if (attack > 0.0f && t < attack) env *= t / attack;
        b[off + i] += sinf(phase) * amp * env;
        phase += 2.0f * PI * freq / kSampleRate;
    }
}

void LowPass(Buf &b, float cutoff)
{
    const float a = expf(-2.0f * PI * cutoff / static_cast<float>(kSampleRate));
    float y = 0.0f;
    for (float &x : b) { y = a * y + (1.0f - a) * x; x = y; }
}

void HighPass(Buf &b, float cutoff)
{
    const float a = expf(-2.0f * PI * cutoff / static_cast<float>(kSampleRate));
    float y = 0.0f;
    for (float &x : b) { y = a * y + (1.0f - a) * x; x -= y; }
}

bool SoundOk(Sound snd) { return snd.stream.buffer != nullptr; }

Sound BuildSound(const Buf &b)
{
    Sound snd = {};
    if (b.empty()) return snd;

    Wave wave = { static_cast<unsigned int>(b.size()), static_cast<unsigned int>(kSampleRate), 16, 1, nullptr };
    wave.data = MemAlloc(wave.frameCount * static_cast<unsigned int>(sizeof(short)));
    if (wave.data == nullptr) return snd;

    short *samples = static_cast<short *>(wave.data);
    for (size_t i = 0; i < b.size(); ++i) samples[i] = static_cast<short>(lrintf(tanhf(b[i]) * 32000.0f));

    snd = LoadSoundFromWave(wave);
    UnloadWave(wave);
    return snd;
}

void BuildPool(Pool &pool, const Buf &b, int voices)
{
    if (voices > kMaxVoices) voices = kMaxVoices;

    const Sound base = BuildSound(b);
    if (!SoundOk(base)) return;

    pool.snd[pool.count++] = base;
    while (pool.count < voices)
    {
        const Sound alias = LoadSoundAlias(base);
        if (!SoundOk(alias)) break;
        pool.snd[pool.count++] = alias;
    }
}

void FreePool(Pool &pool)
{
    for (int i = 1; i < pool.count; ++i) UnloadSoundAlias(pool.snd[i]);
    if (pool.count > 0) UnloadSound(pool.snd[0]);
    for (Sound &snd : pool.snd) snd = Sound{};
    pool.count = 0;
    pool.next  = 0;
}

void FreeSound(Sound &snd)
{
    if (SoundOk(snd)) UnloadSound(snd);
    snd = Sound{};
}

void Start(Sound &snd, float volume, float pitch, float pan)
{
    StopSound(snd);
    SetSoundVolume(snd, volume);
    SetSoundPitch(snd, pitch);
    SetSoundPan(snd, pan);
    PlaySound(snd);
}

void PlayFrom(Pool &pool, float volume, float pitch, float pan)
{
    if (!audioReady || pool.count == 0) return;

    Sound &snd = pool.snd[pool.next];
    pool.next = (pool.next + 1) % pool.count;
    Start(snd, volume, pitch, pan);
}

void PlayOne(Sound &snd, float volume, float pitch, float pan)
{
    if (!audioReady || !SoundOk(snd)) return;
    Start(snd, volume, pitch, pan);
}

Spatial PlaceAt(Vector3 position, float baseVolume)
{
    const float dx = position.x - listenerPos.x;
    const float dy = position.y - listenerPos.y;
    const float dz = position.z - listenerPos.z;
    const float dist = sqrtf(dx * dx + dy * dy + dz * dz);

    float atten = 1.0f - dist / kFalloffRange;
    if (atten < 0.0f) atten = 0.0f;

    Spatial out = { baseVolume * powf(atten, 1.5f), 0.5f };
    if (dist > 0.001f)
    {
        float dot = (dx / dist) * listenerRight.x + (dz / dist) * listenerRight.z;
        if (dot < -1.0f) dot = -1.0f;
        if (dot > 1.0f) dot = 1.0f;
        out.pan = 0.5f + 0.5f * (0.7f * dot);
    }

    return out;
}

void PlayAt(Pool &pool, Vector3 position, float baseVolume, float pitchLo, float pitchHi)
{
    const Spatial at = PlaceAt(position, baseVolume);
    PlayFrom(pool, at.volume * rng.Range(0.85f, 1.0f), rng.Range(pitchLo, pitchHi), at.pan);
}

Buf MakeGunshot(float dur, float bodyAmp, float thumpAmp, float thumpF0, float thumpF1)
{
    Buf b = MakeBuffer(dur);
    AddNoise(b, 0.0f, dur, bodyAmp, 32.0f, 0.0012f);
    AddNoise(b, 0.0f, 0.018f, bodyAmp * 0.9f, 280.0f, 0.0f);
    AddTone(b, 0.0f, dur, thumpF0, thumpF1, thumpAmp, 22.0f, 0.002f);
    return b;
}

Buf MakeDryFire()
{
    Buf b = MakeBuffer(0.08f);
    AddNoise(b, 0.0f, 0.008f, 0.70f, 700.0f, 0.0f);
    AddTone(b, 0.0f, 0.05f, 1500.0f, 1100.0f, 0.18f, 90.0f, 0.0005f);
    return b;
}

Buf MakeReload(float dur, float secondAt, float pingF0, float pingF1, float pingDur)
{
    Buf b = MakeBuffer(dur);
    AddNoise(b, 0.0f, 0.05f, 0.58f, 85.0f, 0.0f);
    AddTone(b, 0.0f, pingDur, pingF0, pingF1, 0.17f, 50.0f, 0.0f);
    AddNoise(b, secondAt, 0.05f, 0.42f, 110.0f, 0.0f);
    AddTone(b, secondAt, pingDur * 0.7f, pingF0 * 0.65f, pingF1 * 0.68f, 0.11f, 65.0f, 0.0f);
    return b;
}

Buf MakeAdsIn()
{
    Buf b = MakeBuffer(0.14f);
    AddNoise(b, 0.0f, 0.12f, 0.35f, 26.0f, 0.02f);
    LowPass(b, 1800.0f);
    AddTone(b, 0.0f, 0.09f, 210.0f, 160.0f, 0.12f, 40.0f, 0.004f);
    return b;
}

Buf MakeWallImpact()
{
    Buf b = MakeBuffer(0.09f);
    AddNoise(b, 0.0f, 0.06f, 0.70f, 120.0f, 0.0f);
    AddTone(b, 0.0f, 0.05f, 3200.0f, 2400.0f, 0.20f, 110.0f, 0.0f);
    HighPass(b, 700.0f);
    return b;
}

Buf MakeFleshImpact()
{
    Buf b = MakeBuffer(0.14f);
    AddNoise(b, 0.0f, 0.1f, 0.45f, 30.0f, 0.001f);
    LowPass(b, 900.0f);
    AddTone(b, 0.0f, 0.12f, 105.0f, 70.0f, 0.40f, 32.0f, 0.001f);
    return b;
}

Buf MakeFootstep()
{
    Buf b = MakeBuffer(0.16f);
    AddNoise(b, 0.0f, 0.1f, 0.55f, 45.0f, 0.004f);
    LowPass(b, 2200.0f);
    AddTone(b, 0.0f, 0.09f, 130.0f, 90.0f, 0.22f, 40.0f, 0.003f);
    return b;
}

Buf MakePlayerHurt()
{
    Buf b = MakeBuffer(0.40f);
    AddTone(b, 0.0f, 0.30f, 85.0f, 55.0f, 0.50f, 12.0f, 0.002f);
    AddNoise(b, 0.0f, 0.30f, 0.40f, 14.0f, 0.010f);
    LowPass(b, 700.0f);
    return b;
}

Buf MakePlayerDeath()
{
    Buf b = MakeBuffer(1.40f);
    AddTone(b, 0.0f, 1.40f, 240.0f, 45.0f, 0.50f, 1.6f, 0.01f);
    AddTone(b, 0.0f, 1.40f, 121.0f, 32.0f, 0.30f, 1.9f, 0.02f);
    AddNoise(b, 0.0f, 0.60f, 0.25f, 5.0f, 0.01f);
    LowPass(b, 900.0f);
    return b;
}

Buf MakeEnemyFall()
{
    Buf b = MakeBuffer(0.60f);
    AddTone(b, 0.0f, 0.35f, 95.0f, 55.0f, 0.55f, 14.0f, 0.002f);
    AddNoise(b, 0.0f, 0.20f, 0.40f, 22.0f, 0.002f);
    LowPass(b, 1000.0f);

    for (int i = 0; i < 6; ++i)
    {
        const float at = rng.Range(0.08f, 0.50f);
        const float freq = rng.Range(2500.0f, 4000.0f);
        AddNoise(b, at, 0.02f, rng.Range(0.10f, 0.20f), 200.0f, 0.0f);
        AddTone(b, at, 0.03f, freq, freq, 0.08f, 200.0f, 0.0f);
    }

    return b;
}

Buf MakeTick(bool kill)
{
    Buf b = MakeBuffer(kill ? 0.13f : 0.07f);
    AddTone(b, 0.0f, 0.06f, kill ? 2600.0f : 1900.0f, kill ? 2600.0f : 1900.0f, 0.20f, 80.0f, 0.0008f);
    if (kill) AddTone(b, 0.06f, 0.05f, 3400.0f, 3400.0f, 0.12f, 80.0f, 0.0008f);
    return b;
}

// The generated tail is crossfaded over the head so the loop seam matches.
Buf MakeAmbient()
{
    const size_t loopLen = static_cast<size_t>(kLoopSeconds) * kSampleRate;
    const size_t fadeLen = static_cast<size_t>(0.6f * kSampleRate);
    Buf gen(loopLen + fadeLen, 0.0f);

    for (size_t i = 0; i < gen.size(); ++i)
    {
        const float t = static_cast<float>(i) / kSampleRate;
        const float hum = sinf(2.0f * PI * 55.0f * t) * 0.18f +
                          sinf(2.0f * PI * 82.5f * t + 1.3f) * 0.07f +
                          sinf(2.0f * PI * 110.0f * t + 2.1f) * 0.04f;
        gen[i] = hum * (0.75f + 0.25f * sinf(2.0f * PI * 0.25f * t));
    }

    Buf rumble(gen.size(), 0.0f);
    for (float &x : rumble) x = rng.Signed();
    LowPass(rumble, 140.0f);
    LowPass(rumble, 140.0f);

    for (size_t i = 0; i < gen.size(); ++i)
    {
        const float t = static_cast<float>(i) / kSampleRate;
        gen[i] += rumble[i] * 5.0f * (0.6f + 0.4f * sinf(2.0f * PI * 0.125f * t));
    }

    for (size_t i = 0; i < fadeLen; ++i)
    {
        const float x = static_cast<float>(i) / static_cast<float>(fadeLen - 1);
        gen[i] = gen[i] * sinf(x * 0.5f * PI) + gen[loopLen + i] * cosf(x * 0.5f * PI);
    }

    gen.resize(loopLen);
    return gen;
}
} // namespace

namespace Sfx
{
void Init()
{
    if (initialised) return;
    initialised = true;

    InitAudioDevice();
    if (!IsAudioDeviceReady()) return;

    audioReady = true;
    SetMasterVolume(0.75f);

    BuildPool(rifle, MakeGunshot(0.18f, 0.90f, 0.55f, 82.0f, 46.0f), 9);
    BuildPool(enemyGun, MakeGunshot(0.16f, 0.60f, 0.42f, 118.0f, 70.0f), 7);
    BuildPool(wallHit, MakeWallImpact(), 5);
    BuildPool(fleshHit, MakeFleshImpact(), 5);
    BuildPool(footstep, MakeFootstep(), 5);

    dryFire     = BuildSound(MakeDryFire());
    reloadOut   = BuildSound(MakeReload(0.24f, 0.11f, 2200.0f, 1800.0f, 0.09f));
    reloadIn    = BuildSound(MakeReload(0.26f, 0.13f, 3100.0f, 2600.0f, 0.12f));
    adsIn       = BuildSound(MakeAdsIn());
    playerHurt  = BuildSound(MakePlayerHurt());
    playerDeath = BuildSound(MakePlayerDeath());
    enemyFall   = BuildSound(MakeEnemyFall());
    hitTick     = BuildSound(MakeTick(false));
    killTick    = BuildSound(MakeTick(true));
    ambient     = BuildSound(MakeAmbient());

    SetSoundVolume(ambient, 0.45f);
    SetSoundPan(ambient, 0.5f);
}

void Shutdown()
{
    if (!initialised) return;
    initialised = false;
    ambientWanted = false;
    if (!audioReady) return;

    for (Pool *pool : { &rifle, &enemyGun, &wallHit, &fleshHit, &footstep }) FreePool(*pool);
    for (Sound *snd : { &dryFire, &reloadOut, &reloadIn, &adsIn, &playerHurt, &playerDeath, &enemyFall,
                        &hitTick, &killTick, &ambient }) FreeSound(*snd);

    CloseAudioDevice();
    audioReady = false;
}

void SetListener(Vector3 position, Vector3 forward)
{
    listenerPos = position;

    float fx = forward.x;
    float fz = forward.z;
    const float len = sqrtf(fx * fx + fz * fz);
    if (len > 0.0001f)
    {
        fx /= len;
        fz /= len;
    }
    else
    {
        fx = 0.0f;
        fz = -1.0f;
    }

    listenerRight.x = -fz;
    listenerRight.z = fx;
}

void RifleShot() { PlayFrom(rifle, rng.Range(0.85f, 1.0f), rng.Range(0.94f, 1.05f), 0.5f); }
void DryFire() { PlayOne(dryFire, 0.8f, rng.Range(0.95f, 1.05f), 0.5f); }
void ReloadOut() { PlayOne(reloadOut, 0.8f, rng.Range(0.96f, 1.04f), 0.5f); }
void ReloadIn() { PlayOne(reloadIn, 0.8f, rng.Range(0.96f, 1.04f), 0.5f); }
void AdsIn() { PlayOne(adsIn, 0.75f, rng.Range(0.97f, 1.03f), 0.5f); }
void PlayerHurt() { PlayOne(playerHurt, 0.85f, rng.Range(0.95f, 1.05f), 0.5f); }
void PlayerDeath() { PlayOne(playerDeath, 0.9f, rng.Range(0.97f, 1.03f), 0.5f); }
void HitMarker(bool kill) { PlayOne(kill ? killTick : hitTick, 0.7f, rng.Range(0.98f, 1.02f), 0.5f); }

void EnemyShot(Vector3 position) { PlayAt(enemyGun, position, 0.8f, 0.94f, 1.06f); }
void ImpactWall(Vector3 position) { PlayAt(wallHit, position, 0.8f, 0.92f, 1.08f); }
void ImpactFlesh(Vector3 position) { PlayAt(fleshHit, position, 0.75f, 0.92f, 1.08f); }

void EnemyDown(Vector3 position)
{
    const Spatial at = PlaceAt(position, 0.85f);
    PlayOne(enemyFall, at.volume, rng.Range(0.94f, 1.04f), at.pan);
}

void Footstep(bool sprinting)
{
    footstepHigh = !footstepHigh;
    const float pitch = (footstepHigh ? 1.04f : 0.95f) + rng.Range(-0.02f, 0.02f);
    PlayFrom(footstep, sprinting ? 0.75f : 0.55f, pitch, 0.5f);
}

void AmbientStart()
{
    if (!audioReady || !SoundOk(ambient)) return;

    ambientWanted = true;
    StopSound(ambient);
    SetSoundVolume(ambient, 0.45f);
    SetSoundPan(ambient, 0.5f);
    PlaySound(ambient);
}

void AmbientStop()
{
    ambientWanted = false;
    if (audioReady && SoundOk(ambient)) StopSound(ambient);
}

void Update()
{
    if (!audioReady || !ambientWanted || !SoundOk(ambient)) return;
    if (!IsSoundPlaying(ambient)) PlaySound(ambient);
}
} // namespace Sfx
