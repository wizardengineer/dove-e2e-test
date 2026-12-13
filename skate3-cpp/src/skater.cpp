#include "skater.h"

#include "raylib.h"
#include "raymath.h"
#include "rlgl.h"

#include <cmath>
#include <vector>

// ---------------------------------------------------------------------------
// Tuning. Everything here is in metres, seconds and radians.
// ---------------------------------------------------------------------------
namespace {

constexpr float kTwoPi = 2.0f * PI;

// riding
constexpr float kPushAccel    = 7.0f;   // m/s^2 while forward is held
constexpr float kPushCadence  = 1.15f;  // push strokes per second
constexpr float kMaxPushSpeed = 14.0f;  // pushing alone tops out here
constexpr float kMaxSpeed     = 22.0f;  // hard cap, ramps and drops can exceed push
constexpr float kBrakeAccel   = 11.0f;  // m/s^2 with back held
constexpr float kReverseAccel = 3.5f;
constexpr float kReverseSpeed = 2.5f;   // backwards rolling
constexpr float kRollFriction = 0.55f;  // m/s^2 of rolling resistance
constexpr float kAirDrag      = 0.010f; // m/s^2 per (m/s)^2
constexpr float kTurnRate     = 2.5f;   // rad/s standing still
constexpr float kTurnFalloff  = 0.13f;  // rad/s of turn lost per m/s
constexpr float kAirTurn      = 1.1f;   // rad/s of air steering
constexpr float kStepDown     = 0.35f;  // a lip this tall under the wheels drops you
constexpr float kDropSpeed    = 3.0f;   // ... if you are rolling this fast
constexpr float kStepUpAbs    = 0.45f;  // a step taller than this is a wall
constexpr float kStepUpSlope  = 1.5f;   // ... if it also rises faster than this per metre

// ollie
constexpr float kCrouchTime    = 0.30f;  // s from standing to a full crouch
constexpr float kMinCrouch     = 0.20f;  // no pop below this
constexpr float kOllieBase     = 6.0f;   // m/s at the minimum crouch
constexpr float kOllieCrouch   = 1.2f;   // extra m/s at full crouch
constexpr float kOlliePerSpeed = 0.03f;  // extra m/s per m/s of rolling speed
constexpr float kOllieMax      = 7.5f;

// flicks
constexpr float kFlipDuration = 0.35f;  // one full rotation takes this long
constexpr float kFlipDone     = 0.80f;  // fraction of the spin that must happen
constexpr float kDiagonal     = 0.42f;  // |component| that counts as a diagonal

// landing
constexpr float kLandTolerance = 0.50f; // rad from flat that still lands
constexpr float kYawTolerance  = 0.80f; // rad from nose/tail forward that lands
constexpr float kMaxLandImpact = 13.0f; // vertical m/s that always slams
constexpr float kSteepNormal   = 0.55f; // n.y below this is a steep face
constexpr float kSteepSpeed    = 7.0f;  // ... that slams above this speed

// grind
constexpr float kGrindTolerance = 0.75f;
constexpr float kGrindMinSpeed  = 4.0f;
constexpr float kGrindFriction  = 0.35f; // m/s^2 of wax drag
constexpr float kGrindStallSpeed = 0.4f; // below this on a flat rail you drop off
constexpr float kGrindTick      = 0.40f;
constexpr float kGrindHop       = 5.5f;
constexpr float kBalanceDrift   = 0.22f; // the rail always pushes one way
constexpr float kBalanceFall    = 0.75f; // ... and the lean feeds itself
constexpr float kBalancePush    = 2.00f; // m/s per second of A / D
constexpr float kMaxRail        = 18.0f;

// manual
constexpr float kManualMinSpeed = 2.0f;
constexpr float kManualTick    = 0.50f;
constexpr float kManualRecover = 2.20f;  // wheels want to drop back flat
constexpr float kManualPush    = 2.40f;  // holding a side beats the recovery

// bail
constexpr float kBailTime = 1.6f;

int GrindTickPoints(int n) {
    const int points = 50 + 25 * n;
    return points > 400 ? 400 : points;
}

int ManualTickPoints(int n) {
    const int points = 50 + 20 * n;
    return points > 350 ? 350 : points;
}

float Signf(float v) { return v < 0.0f ? -1.0f : 1.0f; }

// --- the look of the rider -------------------------------------------------
const Color kSkin{226, 172, 130, 255};
const Color kHair{34, 28, 30, 255};
const Color kShirt{44, 128, 200, 255};
const Color kPants{38, 44, 62, 255};
const Color kShoe{238, 240, 246, 255};
const Color kDeckTop{28, 28, 32, 255};   // grip tape
const Color kDeckSide{232, 196, 64, 255};
const Color kGraphic{214, 62, 48, 255};  // underside graphic
const Color kTruck{178, 184, 192, 255};
const Color kWheel{242, 236, 222, 255};

void Limb(Vector3 a, Vector3 b, float ra, float rb, Color color) {
    DrawCylinderEx(a, b, ra, rb, 8, color);
}

} // namespace

// ---------------------------------------------------------------------------
// Small tween used for every board rotation.
// ---------------------------------------------------------------------------
void SkaterSim::Spin::Kick(float delta, float duration) {
    from = angle;
    target += delta;
    t = 0.0f;
    dur = duration > 0.05f ? duration : 0.05f;
}

void SkaterSim::Spin::Advance(float dt) {
    if (t >= 1.0f) {
        angle = target;
        return;
    }
    t = Clamp01(t + dt / dur);
    const float inv = 1.0f - t;
    angle = from + (target - from) * (1.0f - inv * inv * inv); // ease out
}

void SkaterSim::Spin::Settle(float duration) {
    if (std::fabs(target) < 1e-4f && std::fabs(angle - target) < 1e-4f) {
        from = angle = target = 0.0f;
        t = 1.0f;
        return;
    }
    from = angle;
    target = 0.0f;
    t = 0.0f;
    dur = duration > 0.05f ? duration : 0.05f;
}

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------
void SkaterSim::Reset(Vector3 pos, float heading) {
    sk = Skater{};
    sk.pos = pos;
    sk.heading = WrapPi(heading);
    sk.groundNormal = Vector3{0.0f, 1.0f, 0.0f};
    sk.state = SkaterState::Grounded;

    events.clear();
    events.reserve(16);

    rollSpin = Spin{};
    yawSpin = Spin{};
    for (int i = 0; i < kMaxFlicks; ++i) flicks[i] = AirFlick{};
    flickCount = 0;

    railDir = Vector3{};
    railTravel = 0.0f;
    railSpeed = 0.0f;
    tickTimer = 0.0f;
    tickCount = 0;

    jumpPrev = false;
    bailSpinPitch = 0.0f;
    bailSpinRoll = 0.0f;
    shadowY = pos.y;
    drawUp = Vector3{0.0f, 1.0f, 0.0f};
}

// ---------------------------------------------------------------------------
// Frame
// ---------------------------------------------------------------------------
void SkaterSim::Update(float dt, const SkaterInput& in, const Park& park) {
    events.clear();
    if (dt <= 0.0f) return;
    if (dt > 0.05f) dt = 0.05f;

    // Board rotations first: the landing check below judges the fresh angle.
    rollSpin.Advance(dt);
    yawSpin.Advance(dt);
    if (sk.state != SkaterState::Bailed) {
        sk.boardRoll = rollSpin.angle;
        sk.boardYaw = yawSpin.angle;
        sk.boardPitch = 0.0f;
    }

    switch (sk.state) {
        case SkaterState::Bailed:   StepBail(dt, park);          break;
        case SkaterState::Grinding: StepGrind(dt, in, park);     break;
        case SkaterState::Airborne: StepAir(dt, in, park);       break;
        case SkaterState::Manual:   // fall through: a manual still rolls
        case SkaterState::Grounded:
        default:                    StepRide(dt, in, park);      break;
    }

    sk.crouch = Clamp01(sk.crouch);
    sk.lean = Clampf(sk.lean, -1.0f, 1.0f);

    // Smooth the surface orientation the drawing uses, so ramps and the bowl
    // tilt the whole rider and the transitions do not snap.
    Vector3 want{0.0f, 1.0f, 0.0f};
    if (sk.state == SkaterState::Grounded || sk.state == SkaterState::Manual) {
        want = sk.groundNormal;
    }
    drawUp = Vector3Lerp(drawUp, want, 1.0f - std::exp(-10.0f * dt));
    drawUp = Vector3Length(drawUp) < 0.5f ? Vector3{0.0f, 1.0f, 0.0f} : Vector3Normalize(drawUp);

    jumpPrev = in.jumpHeld;
}

// ---------------------------------------------------------------------------
// Rolling on the ground: Grounded and Manual
// ---------------------------------------------------------------------------
void SkaterSim::StepRide(float dt, const SkaterInput& in, const Park& park) {
    float height = 0.0f;
    Vector3 normal{0.0f, 1.0f, 0.0f};
    const bool hasGround = park.GroundAt(sk.pos.x, sk.pos.z, height, normal);
    if (hasGround) {
        sk.pos.y = height;
        sk.groundNormal = normal;
        shadowY = height;
    }

    // --- manual -------------------------------------------------------------
    if (sk.state == SkaterState::Manual) {
        if (!in.manualHeld || sk.speed < kManualMinSpeed) {
            sk.state = SkaterState::Grounded;
            sk.balance = 0.0f;
        }
    } else if (in.manualHeld && sk.speed > kManualMinSpeed && sk.crouch < 0.4f) {
        sk.state = SkaterState::Manual;
        sk.balance = 0.0f;
        tickTimer = 0.0f;
        tickCount = 0;
    }

    if (sk.state == SkaterState::Manual) {
        // The nose wants to drop back down, but a held side wins eventually.
        sk.balance *= 1.0f - Clamp01(kManualRecover * dt);
        if (in.left) sk.balance -= kManualPush * dt;
        if (in.right) sk.balance += kManualPush * dt;
        if (std::fabs(sk.balance) >= 1.0f) {
            StartBail();
            return;
        }
        tickTimer += dt;
        if (tickTimer >= kManualTick) {
            tickTimer -= kManualTick;
            PushEvent("Manual", ManualTickPoints(tickCount), false, true);
            ++tickCount;
        }
    } else {
        sk.balance = Lerpf(sk.balance, 0.0f, 1.0f - std::exp(-4.0f * dt));
    }

    // --- carve: a standing rider pivots, a fast one carves wide -------------
    const float speedAbs = std::fabs(sk.speed);
    float turn = kTurnRate / (1.0f + kTurnFalloff * speedAbs);
    if (sk.state == SkaterState::Manual) turn *= 0.75f;
    float steer = (in.left ? 1.0f : 0.0f) - (in.right ? 1.0f : 0.0f);
    if (sk.speed < -0.2f) steer = -steer; // riding switch mirrors the keys
    sk.heading = WrapPi(sk.heading + steer * turn * dt);

    const float leanWant = steer * Clampf(0.35f + speedAbs * 0.09f, 0.0f, 1.0f);
    sk.lean = Lerpf(sk.lean, leanWant, 1.0f - std::exp(-9.0f * dt));

    // --- push, brake, coast -------------------------------------------------
    const Vector3 fwd{std::sin(sk.heading), 0.0f, std::cos(sk.heading)};
    sk.pushing = false;
    if (in.forward && !in.jumpHeld && sk.state != SkaterState::Manual) {
        if (sk.speed < kMaxPushSpeed) {
            sk.speed = std::min(kMaxPushSpeed, sk.speed + kPushAccel * dt);
        }
        sk.pushing = true;
        sk.pushCycle += kPushCadence * dt;
        if (sk.pushCycle >= 1.0f) sk.pushCycle -= 1.0f;
    } else if (in.back) {
        if (sk.speed > 0.5f) {
            sk.speed = std::max(0.0f, sk.speed - kBrakeAccel * dt);
        } else if (sk.speed > -kReverseSpeed) {
            // walk it backwards, but never fight a rollback off a transition
            sk.speed = std::max(-kReverseSpeed, sk.speed - kReverseAccel * dt);
        }
        sk.pushCycle = Lerpf(sk.pushCycle, 0.0f, 1.0f - std::exp(-8.0f * dt));
    } else {
        sk.pushCycle = Lerpf(sk.pushCycle, 0.0f, 1.0f - std::exp(-8.0f * dt));
    }

    if (sk.speed != 0.0f) {
        const float resist = (kRollFriction + kAirDrag * sk.speed * sk.speed) * dt;
        sk.speed = sk.speed > 0.0f ? std::max(0.0f, sk.speed - resist)
                                   : std::min(0.0f, sk.speed + resist);
    }

    // gravity projected along the surface: ramps pull, the bowl works
    if (hasGround) {
        const Vector3 g{0.0f, kGravity, 0.0f};
        const Vector3 slope =
            Vector3Subtract(g, Vector3Scale(normal, Vector3DotProduct(g, normal)));
        sk.speed += Vector3DotProduct(slope, fwd) * dt;
    }
    sk.speed = Clampf(sk.speed, -kMaxSpeed, kMaxSpeed);
    sk.vel = Vector3Scale(fwd, sk.speed);

    // --- move ---------------------------------------------------------------
    const float fromY = sk.pos.y;
    Vector3 next = Vector3Add(sk.pos, Vector3Scale(sk.vel, dt));
    next = park.Resolve(next);

    float nextHeight = height;
    Vector3 nextNormal = normal;
    if (park.GroundAt(next.x, next.z, nextHeight, nextNormal)) {
        // A tall, near-vertical step is a wall or a lip face, not a ramp: stop
        // at it rather than teleporting the skater up onto it.
        const float step = nextHeight - fromY;
        const float run = std::sqrt((next.x - sk.pos.x) * (next.x - sk.pos.x) +
                                    (next.z - sk.pos.z) * (next.z - sk.pos.z));
        if (step > kStepUpAbs && step > kStepUpSlope * run) {
            sk.speed = 0.0f;
            sk.vel = Vector3{};
            return;
        }
        if (nextHeight < fromY - kStepDown && std::fabs(sk.speed) > kDropSpeed) {
            // rolled off a lip: keep the height, the wheels leave the ground
            sk.pos = Vector3{next.x, fromY, next.z};
            sk.state = SkaterState::Airborne;
            sk.airTime = 0.0f;
            flickCount = 0;
            sk.crouch = 0.0f;
            return;
        }
        sk.pos = Vector3{next.x, nextHeight, next.z};
        sk.groundNormal = nextNormal;
        shadowY = nextHeight;
    } else {
        sk.pos = next;
    }

    // --- ollie: crouch on the key, pop on the release -----------------------
    if (in.jumpHeld) {
        sk.crouch = Clamp01(sk.crouch + dt / kCrouchTime);
    } else {
        if (jumpPrev && sk.crouch > kMinCrouch) {
            Launch();
            return;
        }
        sk.crouch = std::max(0.0f, sk.crouch - 3.0f * dt);
    }
}

void SkaterSim::Launch() {
    const float crouch = Clamp01(sk.crouch);
    const float rolling = std::fabs(sk.speed);
    float pop = kOllieBase + kOllieCrouch * crouch + kOlliePerSpeed * rolling;
    pop = Clampf(pop, kOllieBase, kOllieMax);

    sk.vel = Vector3{std::sin(sk.heading) * sk.speed, pop, std::cos(sk.heading) * sk.speed};
    sk.crouch = std::max(0.0f, crouch - 0.25f); // legs extend on the pop
    sk.state = SkaterState::Airborne;
    sk.airTime = 0.0f;
    sk.pos.y += 0.02f;
    sk.pushing = false;
    flickCount = 0;
}

// ---------------------------------------------------------------------------
// In the air
// ---------------------------------------------------------------------------
void SkaterSim::StepAir(float dt, const SkaterInput& in, const Park& park) {
    sk.airTime += dt;

    // light air control: the shoulders steer the whole body
    const float steer = (in.left ? 1.0f : 0.0f) - (in.right ? 1.0f : 0.0f);
    sk.heading = WrapPi(sk.heading + steer * kAirTurn * dt);
    sk.lean = Lerpf(sk.lean, steer * 0.55f, 1.0f - std::exp(-6.0f * dt));

    if (in.flickReleased) ThrowFlick(in.flick);

    // tuck on the way up, reach for the ground coming down
    float tuck = 0.12f;
    if (in.jumpHeld) tuck = 0.75f;
    else if (sk.vel.y > 0.0f) tuck = 0.35f;
    sk.crouch = Lerpf(sk.crouch, tuck, 1.0f - std::exp(-7.0f * dt));

    sk.vel.y += kGravity * dt;
    const float drag = 1.0f - Clamp01(0.05f * dt);
    sk.vel.x *= drag;
    sk.vel.z *= drag;

    sk.pos = Vector3Add(sk.pos, Vector3Scale(sk.vel, dt));
    sk.pos.x = Clampf(sk.pos.x, -kParkHalf, kParkHalf);
    sk.pos.z = Clampf(sk.pos.z, -kParkHalf, kParkHalf);
    sk.speed = std::sqrt(sk.vel.x * sk.vel.x + sk.vel.z * sk.vel.z);

    float height = 0.0f;
    Vector3 normal{0.0f, 1.0f, 0.0f};
    const bool hasGround = park.GroundAt(sk.pos.x, sk.pos.z, height, normal);
    if (hasGround) shadowY = height;

    // --- catch a rail -------------------------------------------------------
    const std::vector<Rail>& rails = park.Grindables();
    Vector3 point{};
    Vector3 dir{};
    const int index = park.NearestGrind(sk.pos, kGrindTolerance, point, dir);
    if (index >= 0 && index < static_cast<int>(rails.size())) {
        const float above = sk.pos.y - point.y;
        const bool falling = sk.vel.y <= 0.6f;
        if (above > -0.5f && above < 0.6f && (in.grindHeld || falling)) {
            if (StartGrind(index, rails[static_cast<size_t>(index)], point, dir)) return;
        }
    }

    // --- touch down ---------------------------------------------------------
    if (hasGround && sk.pos.y <= height + 0.02f) Land(park);
}

void SkaterSim::Land(const Park& park) {
    float height = 0.0f;
    Vector3 normal{0.0f, 1.0f, 0.0f};
    if (!park.GroundAt(sk.pos.x, sk.pos.z, height, normal)) return;

    sk.pos.y = height;
    sk.groundNormal = normal;
    shadowY = height;

    const float impact = std::max(0.0f, -sk.vel.y);
    const float rolling = std::sqrt(sk.vel.x * sk.vel.x + sk.vel.z * sk.vel.z);

    // A flip caught halfway round rolls the ankle: the board must be flat.
    const float turns = rollSpin.angle / kTwoPi;
    const float rollMiss = std::fabs(turns - std::roundf(turns)) * kTwoPi;
    const float halfTurns = yawSpin.angle / PI;
    const float yawMiss = std::fabs(halfTurns - std::roundf(halfTurns)) * PI;
    const bool upright = rollMiss < kLandTolerance && yawMiss < kYawTolerance;

    const bool intoFace = normal.y < kSteepNormal && rolling > kSteepSpeed;
    const bool tooHard = impact > kMaxLandImpact;
    if (!upright || intoFace || tooHard) {
        StartBail();
        return;
    }

    ResolveFlicks();

    const float keep = Lerpf(1.0f, 0.86f, Clamp01(impact / kMaxLandImpact));
    sk.speed = rolling * keep;
    sk.vel.y = 0.0f;
    sk.state = SkaterState::Grounded;
    sk.airTime = 0.0f;
    sk.crouch = Clampf(0.12f + impact * 0.04f, 0.12f, 0.70f);
    sk.lean *= 0.5f;

    // snap the last few degrees flat so the deck reads as landed
    rollSpin.angle = WrapPi(rollSpin.angle);
    yawSpin.angle = WrapPi(yawSpin.angle);
    rollSpin.Settle(0.14f);
    yawSpin.Settle(0.14f);
}

// ---------------------------------------------------------------------------
// Flicks
// ---------------------------------------------------------------------------
void SkaterSim::ThrowFlick(Vector2 flick) {
    const float len = Vector2Length(flick);
    if (len < 1e-4f) return;
    const float x = flick.x / len;
    const float y = flick.y / len; // screen space: down is +y
    const float side = x >= 0.0f ? 1.0f : -1.0f;

    if (std::fabs(x) > kDiagonal && std::fabs(y) > kDiagonal) {
        // diagonal: flip and shove-it in one
        if (y < 0.0f) AddFlick("Tre Flip", 600, false, kTwoPi, side * PI);
        else AddFlick("Varial Kickflip", 400, false, kTwoPi, -side * PI);
        return;
    }
    if (std::fabs(y) >= std::fabs(x)) {
        if (y < 0.0f) AddFlick("Kickflip", 300, false, kTwoPi, 0.0f);
        else AddFlick("Heelflip", 300, false, -kTwoPi, 0.0f);
        return;
    }
    if (x > 0.0f) AddFlick("Pop Shove-It", 250, true, 0.0f, PI);
    else AddFlick("Pop Shove-It", 250, true, 0.0f, -PI);
}

void SkaterSim::AddFlick(const char* name, int points, bool yawAxis, float roll, float yaw) {
    if (flickCount >= kMaxFlicks) return;
    AirFlick& f = flicks[flickCount++];
    f.name = name;
    f.points = points;
    f.yawAxis = yawAxis;
    f.startAngle = yawAxis ? yawSpin.angle : rollSpin.angle;
    f.delta = yawAxis ? yaw : roll;
    if (roll != 0.0f) rollSpin.Kick(roll, kFlipDuration);
    if (yaw != 0.0f) yawSpin.Kick(yaw, kFlipDuration);
}

void SkaterSim::ResolveFlicks() {
    for (int i = 0; i < flickCount; ++i) {
        const AirFlick& f = flicks[i];
        if (std::fabs(f.delta) < 1e-4f) continue;
        const float angle = f.yawAxis ? yawSpin.angle : rollSpin.angle;
        const float progress = (angle - f.startAngle) / f.delta;
        if (progress >= kFlipDone) PushEvent(f.name, f.points, false, false);
    }
    flickCount = 0;
}

// ---------------------------------------------------------------------------
// Grinding
// ---------------------------------------------------------------------------
bool SkaterSim::StartGrind(int index, const Rail& rail, Vector3 point, Vector3 dir) {
    const float length = Vector3Distance(rail.a, rail.b);
    if (length < 0.1f) return false;

    railDir = Vector3Normalize(dir);
    if (Vector3Length(railDir) < 0.5f) return false;
    railTravel = Vector3DotProduct(Vector3Subtract(point, rail.a), railDir);

    float along = Vector3DotProduct(sk.vel, railDir);
    if (std::fabs(along) < kGrindMinSpeed) {
        // landed across the rail: slide the way the board already points
        const Vector3 fwd{std::sin(sk.heading), 0.0f, std::cos(sk.heading)};
        along = Vector3DotProduct(fwd, railDir);
        const float dirSign = std::fabs(along) < 0.2f ? 1.0f : Signf(along);
        along = dirSign * kGrindMinSpeed;
    }
    railSpeed = Clampf(along, -kMaxRail, kMaxRail);

    // a clean catch banks the flips that made it round
    ResolveFlicks();

    sk.state = SkaterState::Grinding;
    sk.grindIndex = index;
    sk.grindTimer = 0.0f;
    sk.balance = 0.0f;
    sk.airTime = 0.0f;
    sk.pos = Vector3Add(rail.a, Vector3Scale(railDir, railTravel));
    sk.vel = Vector3Scale(railDir, railSpeed);
    sk.speed = std::fabs(railSpeed);
    sk.crouch = Clampf(sk.crouch + 0.20f, 0.20f, 0.60f);
    sk.pushing = false;
    sk.heading = std::atan2(railDir.x * Signf(railSpeed), railDir.z * Signf(railSpeed));

    rollSpin.Settle(0.15f);
    yawSpin.Settle(0.15f);
    tickTimer = 0.0f;
    tickCount = 0;
    return true;
}

void SkaterSim::StepGrind(float dt, const SkaterInput& in, const Park& park) {
    const std::vector<Rail>& rails = park.Grindables();
    if (sk.grindIndex < 0 || sk.grindIndex >= static_cast<int>(rails.size())) {
        sk.state = SkaterState::Airborne;
        sk.airTime = 0.0f;
        return;
    }
    const Rail& rail = rails[static_cast<size_t>(sk.grindIndex)];
    const float length = Vector3Distance(rail.a, rail.b);

    sk.grindTimer += dt;

    // gravity pulls along the rail, wax drag eats a little of the rest
    const float slopePull = Vector3DotProduct(Vector3{0.0f, kGravity, 0.0f}, railDir);
    railSpeed += slopePull * dt;
    railSpeed -= Signf(railSpeed) * kGrindFriction * dt;

    // A flat rail can run out of push: drop off instead of parking on it.
    if (std::fabs(railSpeed) < kGrindStallSpeed && std::fabs(slopePull) < 0.5f) {
        railTravel = Clampf(railTravel, 0.0f, length);
        sk.pos = Vector3Add(rail.a, Vector3Scale(railDir, railTravel));
        sk.vel = Vector3Scale(railDir, railSpeed);
        sk.speed = std::fabs(railSpeed);
        sk.state = SkaterState::Airborne;
        sk.airTime = 0.0f;
        sk.grindIndex = -1;
        sk.balance = 0.0f;
        flickCount = 0;
        return;
    }

    railTravel += railSpeed * dt;
    sk.speed = std::fabs(railSpeed);

    // balance: the rail drifts you off centre and the lean feeds itself
    sk.balance += (kBalanceDrift + kBalanceFall * sk.balance) * dt;
    if (in.left) sk.balance -= kBalancePush * dt;
    if (in.right) sk.balance += kBalancePush * dt;
    sk.lean = Lerpf(sk.lean, sk.balance * 0.8f, 1.0f - std::exp(-9.0f * dt));
    sk.crouch = Lerpf(sk.crouch, 0.30f + 0.35f * std::fabs(sk.balance),
                      1.0f - std::exp(-6.0f * dt));
    if (std::fabs(sk.balance) > 1.0f) {
        StartBail();
        return;
    }

    // score ticks keep the chain alive
    tickTimer += dt;
    if (tickTimer >= kGrindTick) {
        tickTimer -= kGrindTick;
        PushEvent("50-50 Grind", GrindTickPoints(tickCount), false, true);
        ++tickCount;
    }

    // hop out
    if (in.jumpHeld && !jumpPrev) {
        sk.vel = Vector3Scale(railDir, railSpeed);
        sk.vel.y = kGrindHop;
        sk.state = SkaterState::Airborne;
        sk.airTime = 0.0f;
        sk.grindIndex = -1;
        sk.balance = 0.0f;
        sk.crouch = 0.2f;
        sk.pos.y += 0.04f;
        flickCount = 0;
        return;
    }

    // ran out of rail
    if (railTravel <= 0.0f || railTravel >= length) {
        railTravel = Clampf(railTravel, 0.0f, length);
        sk.pos = Vector3Add(rail.a, Vector3Scale(railDir, railTravel));
        sk.vel = Vector3Scale(railDir, railSpeed);
        sk.state = SkaterState::Airborne;
        sk.airTime = 0.0f;
        sk.grindIndex = -1;
        sk.balance = 0.0f;
        flickCount = 0;
        return;
    }

    sk.pos = Vector3Add(rail.a, Vector3Scale(railDir, railTravel));
    sk.vel = Vector3Scale(railDir, railSpeed);
    sk.groundNormal = Vector3{0.0f, 1.0f, 0.0f};

    float ground = sk.pos.y;
    Vector3 normal{0.0f, 1.0f, 0.0f};
    if (park.GroundAt(sk.pos.x, sk.pos.z, ground, normal)) shadowY = ground;
}

// ---------------------------------------------------------------------------
// Bailing
// ---------------------------------------------------------------------------
void SkaterSim::StartBail() {
    sk.state = SkaterState::Bailed;
    sk.bailTimer = kBailTime;
    sk.speed = 0.0f;
    sk.vel = Vector3{};
    sk.balance = 0.0f;
    sk.grindIndex = -1;
    sk.grindTimer = 0.0f;
    sk.pushing = false;
    sk.crouch = 1.0f;
    flickCount = 0;

    bailSpinPitch = -7.5f;
    bailSpinRoll = 3.5f;
    rollSpin.Settle(0.2f);
    yawSpin.Settle(0.2f);

    PushEvent("Bail", 0, true, false);
}

void SkaterSim::StepBail(float dt, const Park& park) {
    sk.bailTimer -= dt;
    sk.speed = 0.0f;
    sk.vel = Vector3{};
    sk.balance = 0.0f;
    sk.pushing = false;

    // tumble: the body keeps rolling while it is on the floor
    sk.boardPitch += bailSpinPitch * dt;
    sk.boardRoll += bailSpinRoll * dt;
    bailSpinPitch *= 1.0f - Clamp01(1.4f * dt);
    bailSpinRoll *= 1.0f - Clamp01(1.8f * dt);
    sk.crouch = Lerpf(sk.crouch, 0.85f, 1.0f - std::exp(-5.0f * dt));

    float height = 0.0f;
    Vector3 normal{0.0f, 1.0f, 0.0f};
    if (park.GroundAt(sk.pos.x, sk.pos.z, height, normal)) {
        sk.pos.y = height;
        sk.groundNormal = normal;
        shadowY = height;
    }

    if (sk.bailTimer > 0.0f) return;

    // stand back up where the tumble stopped, pushed clear of any geometry
    sk.bailTimer = 0.0f;
    sk.pos = park.Resolve(sk.pos);
    if (park.GroundAt(sk.pos.x, sk.pos.z, height, normal)) {
        sk.pos.y = height;
        sk.groundNormal = normal;
        shadowY = height;
    }
    sk.state = SkaterState::Grounded;
    sk.boardPitch = 0.0f;
    sk.boardRoll = 0.0f;
    sk.boardYaw = 0.0f;
    sk.lean = 0.0f;
    sk.crouch = 0.45f;
    sk.speed = 0.0f;
    sk.airTime = 0.0f;
    rollSpin = Spin{};
    yawSpin = Spin{};
    bailSpinPitch = 0.0f;
    bailSpinRoll = 0.0f;
    flickCount = 0;
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------
void SkaterSim::PushEvent(const char* name, int points, bool bail, bool continuesChain) {
    TrickEvent e;
    e.name = name;
    e.points = points;
    e.bail = bail;
    e.continuesChain = continuesChain;
    events.push_back(e);
}

// ---------------------------------------------------------------------------
// Drawing: a stylised rider at sk.pos, ~1.7 m tall with feet on the board.
// ---------------------------------------------------------------------------
void SkaterSim::Draw() const {
    const float headingDeg = sk.heading * RAD2DEG;
    const float airHeight = sk.pos.y - shadowY;

    // --- contact shadow -----------------------------------------------------
    const float fade = Clamp01(1.0f - airHeight / 3.5f);
    const float shadowRadius = 0.40f + 0.18f * fade;
    DrawCylinder(Vector3{sk.pos.x, shadowY + 0.012f, sk.pos.z}, shadowRadius, shadowRadius,
                 0.004f, 20,
                 Color{10, 14, 24, static_cast<unsigned char>(30.0f + 85.0f * fade)});

    // --- surface orientation in the skater's own frame ----------------------
    const float cosH = std::cos(sk.heading);
    const float sinH = std::sin(sk.heading);
    const float upSide = drawUp.x * cosH - drawUp.z * sinH;
    const float upFwd = drawUp.x * sinH + drawUp.z * cosH;
    const float tiltPitch = std::asin(Clampf(upFwd, -1.0f, 1.0f)) * RAD2DEG;
    const float tiltRoll = -std::asin(Clampf(upSide, -1.0f, 1.0f)) * RAD2DEG;

    // --- board --------------------------------------------------------------
    rlPushMatrix();
    rlTranslatef(sk.pos.x, sk.pos.y + 0.105f, sk.pos.z);
    rlRotatef(headingDeg, 0.0f, 1.0f, 0.0f);
    rlRotatef(tiltPitch, 1.0f, 0.0f, 0.0f);
    rlRotatef(tiltRoll, 0.0f, 0.0f, 1.0f);
    rlRotatef(sk.boardYaw * RAD2DEG, 0.0f, 1.0f, 0.0f);
    rlRotatef(sk.boardPitch * RAD2DEG, 1.0f, 0.0f, 0.0f);
    rlRotatef(sk.boardRoll * RAD2DEG, 0.0f, 0.0f, 1.0f);

    DrawCube(Vector3{0.0f, 0.0f, 0.0f}, 0.22f, 0.05f, 0.82f, kDeckSide);
    DrawCube(Vector3{0.0f, 0.030f, 0.0f}, 0.205f, 0.010f, 0.78f, kDeckTop);
    DrawCube(Vector3{0.0f, -0.030f, 0.0f}, 0.195f, 0.008f, 0.72f, kGraphic);

    const float truckZ[2] = {-0.27f, 0.27f};
    for (int i = 0; i < 2; ++i) {
        const float z = truckZ[i];
        DrawCube(Vector3{0.0f, -0.045f, z}, 0.15f, 0.036f, 0.05f, kTruck);
        DrawCylinderEx(Vector3{-0.145f, -0.067f, z}, Vector3{0.145f, -0.067f, z},
                       0.010f, 0.010f, 6, kTruck);
        DrawCylinderEx(Vector3{-0.155f, -0.067f, z}, Vector3{-0.110f, -0.067f, z},
                       0.038f, 0.038f, 12, kWheel);
        DrawCylinderEx(Vector3{0.110f, -0.067f, z}, Vector3{0.155f, -0.067f, z},
                       0.038f, 0.038f, 12, kWheel);
    }
    rlPopMatrix();

    // --- body ---------------------------------------------------------------
    const bool bailed = sk.state == SkaterState::Bailed;
    const float crouch = sk.crouch;
    const float deckTop = 0.135f;
    const float hipY = deckTop + 0.78f - 0.36f * crouch;
    const float shoulderY = hipY + 0.42f - 0.05f * crouch;
    const float headY = shoulderY + 0.20f;

    rlPushMatrix();
    rlTranslatef(sk.pos.x, sk.pos.y, sk.pos.z);
    rlRotatef(headingDeg, 0.0f, 1.0f, 0.0f);
    rlRotatef(tiltPitch, 1.0f, 0.0f, 0.0f);
    rlRotatef(tiltRoll, 0.0f, 0.0f, 1.0f);
    rlRotatef(sk.boardPitch * RAD2DEG, 1.0f, 0.0f, 0.0f);
    rlRotatef(-sk.lean * 14.0f, 0.0f, 0.0f, 1.0f);

    // feet: front foot stays over the front truck, back foot pushes
    Vector3 frontFoot{0.06f, deckTop, 0.20f};
    Vector3 backFoot{-0.05f, deckTop, -0.18f};
    if (sk.pushing) {
        const float p = sk.pushCycle;
        float fz = 0.0f;
        float fy = 0.0f;
        if (p < 0.62f) { // foot on the ground, sweeping back
            const float t = p / 0.62f;
            fz = Lerpf(0.10f, -0.46f, t);
            fy = 0.02f;
        } else { // swing forward again
            const float t = (p - 0.62f) / 0.38f;
            fz = Lerpf(-0.46f, 0.10f, t);
            fy = 0.02f + 0.26f * std::sin(t * PI);
        }
        backFoot = Vector3{-0.22f, fy, fz};
    } else if (bailed) {
        backFoot = Vector3{-0.30f, deckTop - 0.05f, -0.30f};
        frontFoot = Vector3{0.28f, deckTop - 0.05f, 0.16f};
    }

    const Vector3 hipL{0.085f, hipY, 0.0f};
    const Vector3 hipR{-0.085f, hipY, 0.0f};
    Vector3 kneeL = Vector3Lerp(frontFoot, hipL, 0.5f);
    Vector3 kneeR = Vector3Lerp(backFoot, hipR, 0.5f);
    kneeL.z += 0.10f;
    kneeR.z += 0.06f;

    // legs
    Limb(hipL, kneeL, 0.075f, 0.065f, kPants);
    Limb(kneeL, frontFoot, 0.065f, 0.055f, kPants);
    Limb(hipR, kneeR, 0.075f, 0.065f, kPants);
    Limb(kneeR, backFoot, 0.065f, 0.055f, kPants);
    DrawCube(Vector3{frontFoot.x, frontFoot.y + 0.045f, frontFoot.z + 0.02f},
             0.11f, 0.07f, 0.22f, kShoe);
    DrawCube(Vector3{backFoot.x, backFoot.y + 0.045f, backFoot.z + 0.02f},
             0.11f, 0.07f, 0.22f, kShoe);

    // hips and torso
    DrawCube(Vector3{0.0f, hipY, 0.0f}, 0.28f, 0.14f, 0.22f, kPants);
    const float torsoH = shoulderY - hipY + 0.12f;
    DrawCube(Vector3{0.0f, (hipY + shoulderY) * 0.5f, 0.0f}, 0.34f, torsoH, 0.24f, kShirt);

    // arms
    const Vector3 shL{0.17f, shoulderY - 0.02f, 0.0f};
    const Vector3 shR{-0.17f, shoulderY - 0.02f, 0.0f};
    const float swing = sk.pushing ? std::sin(sk.pushCycle * kTwoPi) : 0.0f;
    Vector3 handL{0.40f, hipY + 0.24f - 0.08f * crouch, 0.14f + 0.10f * swing};
    Vector3 handR{-0.36f, hipY + 0.12f, -0.18f - 0.10f * swing};
    if (bailed) {
        handL = Vector3{0.56f, shoulderY + 0.10f, 0.12f};
        handR = Vector3{-0.50f, shoulderY + 0.16f, -0.16f};
    }
    Vector3 elbowL = Vector3Lerp(shL, handL, 0.5f);
    Vector3 elbowR = Vector3Lerp(shR, handR, 0.5f);
    elbowL.x += 0.06f;
    elbowL.z -= 0.04f;
    elbowR.x -= 0.06f;
    elbowR.z -= 0.04f;
    Limb(shL, elbowL, 0.055f, 0.050f, kShirt);
    Limb(elbowL, handL, 0.048f, 0.040f, kSkin);
    Limb(shR, elbowR, 0.055f, 0.050f, kShirt);
    Limb(elbowR, handR, 0.048f, 0.040f, kSkin);

    // head
    DrawSphere(Vector3{0.0f, headY, 0.015f}, 0.115f, kSkin);
    DrawCube(Vector3{0.0f, headY + 0.075f, 0.015f}, 0.22f, 0.10f, 0.22f, kHair);

    rlPopMatrix();
}
