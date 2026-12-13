#pragma once

#include "raylib.h"

// Procedural audio. All sounds are synthesised at startup, no external assets.
namespace Sfx
{
    void Init();
    void Shutdown();

    void SetListener(Vector3 position, Vector3 forward);

    void RifleShot();
    void DryFire();
    void ReloadOut();
    void ReloadIn();
    void AdsIn();

    void EnemyShot(Vector3 position);
    void ImpactWall(Vector3 position);
    void ImpactFlesh(Vector3 position);

    void Footstep(bool sprinting);
    void PlayerHurt();
    void PlayerDeath();
    void EnemyDown(Vector3 position);
    void HitMarker(bool kill);
    void AmbientStart();
    void AmbientStop();

    // Call once per frame; keeps the ambient loop alive.
    void Update();
}
