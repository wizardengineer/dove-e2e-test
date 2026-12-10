#if defined(__clang__)
// raylib's raymath.h is not warning clean under -Wextra; keep the noise out of
// this module's build log without touching the vendored header.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wmissing-field-initializers"
#endif
#include "park.h"
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

#include <algorithm>
#include <cmath>

// ---------------------------------------------------------------------------
// Layout. These constants are the single source of truth for the plaza: the
// height field, the collision boxes and the renderer all read them, so they
// cannot drift apart.
// ---------------------------------------------------------------------------
namespace {

// --- palette ---------------------------------------------------------------
const Color kAsphalt      {74, 76, 82, 255};   // dark asphalt floor
const Color kMarking      {198, 190, 162, 255};// faded paint
const Color kConcrete     {176, 174, 168, 255};// concrete features
const Color kConcreteSkirt{150, 148, 142, 255};// ramp skirts, a shade below the decks
const Color kConcreteLit  {198, 196, 188, 255};// ledge lips
const Color kConcreteDark {142, 141, 137, 255};// walls, step risers
const Color kRamp         {158, 86, 62, 255};  // red-brown ramps
const Color kRampDark     {118, 62, 44, 255};
const Color kBowlStone    {150, 150, 152, 255};
const Color kSteel        {148, 152, 158, 255};// rails and coping
const Color kSeam         {64, 66, 72, 255};   // paving seams

// --- funbox: raised ledge with a ramp skirt all round it -------------------
// The plateau is 5.6 x 7.6 m; the 1.2 m skirt makes the footprint 8 x 10 m and
// the average slope ~34 degrees.
constexpr float kFunPX0 = -2.8f, kFunPX1 = 2.8f;
constexpr float kFunPZ0 = 26.2f, kFunPZ1 = 33.8f;
constexpr float kFunRun = 1.2f;
constexpr float kFunH   = 0.8f;

// --- kickers, both facing +Z so they are hit from the spawn area -----------
constexpr float kKick1X0 = -12.0f, kKick1X1 = -7.5f;
constexpr float kKick1Z0 = 19.0f,  kKick1Z1 = 22.0f;
constexpr float kKick1H  = 0.9f;
constexpr float kKick2X0 = 7.0f,   kKick2X1 = 12.0f;
constexpr float kKick2Z0 = 17.0f,  kKick2Z1 = 21.5f;
constexpr float kKick2H  = 1.5f;

// --- long bank rising to the south wall ------------------------------------
constexpr float kBankX0 = -12.0f, kBankX1 = 12.0f;
constexpr float kBankZBase = -36.0f, kBankZTop = -44.0f;
constexpr float kBankH  = 1.8f;

// --- quarter pipe against the east wall ------------------------------------
constexpr float kQpZ0 = 8.0f, kQpZ1 = 24.0f;
constexpr float kQpXBase = 38.5f, kQpXCop = 44.0f;
constexpr float kQpH = 2.2f;

// --- bowl ------------------------------------------------------------------
constexpr float kBowlX = -24.0f, kBowlZ = -20.0f;
constexpr float kBowlR = 9.0f, kBowlDepth = 2.5f;
constexpr int   kCopingSegments = 24;

// --- stair set -------------------------------------------------------------
constexpr float kStairX0 = -30.0f, kStairX1 = -24.0f;
constexpr float kStairZBottom = 0.0f;            // first riser of the set
constexpr float kStepDepth = 1.2f, kStepRise = 0.25f;
constexpr int   kStepCount = 3;
constexpr float kStairPlatformZ = kStairZBottom - kStepDepth * (float)kStepCount;
constexpr float kStairEndZ = kStairPlatformZ - 2.4f;

// --- rails -----------------------------------------------------------------
constexpr float kHandrailX = -23.55f;
constexpr float kHandrailZ0 = 0.0f, kHandrailZ1 = -3.9f;
constexpr float kHandrailY0 = 0.95f, kHandrailY1 = 1.65f;
constexpr float kRailX = 14.0f, kRailY = 0.55f;
constexpr float kRailZ0 = 0.0f, kRailZ1 = 10.0f;

// --- chase camera ----------------------------------------------------------
constexpr float kCamDistance = 6.8f;
constexpr float kCamHeight   = 3.6f;
constexpr float kCamMinY     = 1.0f;   // floor of the park is the lowest ground

// ---------------------------------------------------------------------------
// Height field building blocks
// ---------------------------------------------------------------------------

enum class Curve { Linear, Quad, Cubic, Smooth };

// Value of a normalised ramp profile at t in [0, 1].
float CurveAt(Curve c, float t) {
    switch (c) {
        case Curve::Linear: return t;
        case Curve::Quad:   return t * t;
        case Curve::Cubic:  return t * t * t;
        case Curve::Smooth: return t * t * (3.0f - 2.0f * t);
    }
    return 0.0f;
}

// d/dt of CurveAt, so the slope can be handed to the normal.
float CurveSlope(Curve c, float t) {
    switch (c) {
        case Curve::Linear: return 1.0f;
        case Curve::Quad:   return 2.0f * t;
        case Curve::Cubic:  return 3.0f * t * t;
        case Curve::Smooth: return 6.0f * t * (1.0f - t);
    }
    return 0.0f;
}

// One surface patch: height and its two partial derivatives.
struct Sample {
    float h = 0.0f;
    float dx = 0.0f;
    float dz = 0.0f;
};

// Ramp rising along +Z from z0 (ground) to z1, inside a rectangular footprint.
// z1 may sit below z0, which points the ramp the other way.
Sample RampAlongZ(float x, float z, float x0, float x1, float z0, float z1,
                  float height, Curve curve) {
    Sample s;
    if (x < x0 || x > x1 || z < std::min(z0, z1) || z > std::max(z0, z1)) return s;
    const float len = z1 - z0;
    const float t = (z - z0) / len;
    s.h = height * CurveAt(curve, t);
    s.dz = height * CurveSlope(curve, t) / len;
    return s;
}

// Same, rising along +X.
Sample RampAlongX(float x, float z, float x0, float x1, float z0, float z1,
                  float height, Curve curve) {
    Sample s;
    if (x < std::min(x0, x1) || x > std::max(x0, x1) || z < z0 || z > z1) return s;
    const float len = x1 - x0;
    const float t = (x - x0) / len;
    s.h = height * CurveAt(curve, t);
    s.dx = height * CurveSlope(curve, t) / len;
    return s;
}

// Flat deck: the plateau a ramp runs out onto against the park wall.
Sample Deck(float x, float z, float x0, float x1, float z0, float z1, float top) {
    Sample s;
    if (x < x0 || x > x1 || z < z0 || z > z1) return s;
    s.h = top;
    return s;
}

// Raised plateau with a skirt on every side and rounded corners. The ramp
// follows a smoothstep, so it meets both the ground and the plateau flat and
// the skater never sees a kink in the surface.
Sample FunboxShape(float x, float z) {
    Sample s;
    const float ox = (x > kFunPX1) ? (x - kFunPX1) : ((x < kFunPX0) ? (x - kFunPX0) : 0.0f);
    const float oz = (z > kFunPZ1) ? (z - kFunPZ1) : ((z < kFunPZ0) ? (z - kFunPZ0) : 0.0f);
    const float d = std::sqrt(ox * ox + oz * oz);
    if (d >= kFunRun) return s;

    const float t = 1.0f - d / kFunRun;   // 1 on the plateau, 0 at the skirt's foot
    s.h = kFunH * CurveAt(Curve::Smooth, t);
    if (d > 1e-5f) {
        const float grad = -kFunH * CurveSlope(Curve::Smooth, t) / (kFunRun * d);
        s.dx = grad * ox;
        s.dz = grad * oz;
    }
    return s;
}

// Bowl: an analytic paraboloid, 0 at the rim and -depth in the middle.
Sample BowlShape(float x, float z) {
    Sample s;
    const float dx = x - kBowlX;
    const float dz = z - kBowlZ;
    const float r2 = dx * dx + dz * dz;
    if (r2 >= kBowlR * kBowlR) return s;

    const float invR2 = 1.0f / (kBowlR * kBowlR);
    s.h = -kBowlDepth * (1.0f - r2 * invR2);
    const float k = 2.0f * kBowlDepth * invR2;
    s.dx = k * dx;
    s.dz = k * dz;
    return s;
}

// Height of the bowl wall at radius r, used by the renderer.
float BowlHeight(float r) {
    const float u = Clamp01(r / kBowlR);
    return -kBowlDepth * (1.0f - u * u);
}

Color BowlColour(float h) {
    const float k = Clamp01(-h / kBowlDepth);   // 0 at the rim, 1 in the pit
    return Color{
        (unsigned char)Lerpf((float)kBowlStone.r, 104.0f, k),
        (unsigned char)Lerpf((float)kBowlStone.g, 106.0f, k),
        (unsigned char)Lerpf((float)kBowlStone.b, 110.0f, k),
        255};
}

// Stair set: three treads climbing towards -Z onto a platform.
Sample StairShape(float x, float z) {
    Sample s;
    if (x < kStairX0 || x > kStairX1 || z < kStairEndZ || z > kStairZBottom) return s;
    const float drop = kStairZBottom - z;
    int step = (int)(drop / kStepDepth) + 1;
    if (step > kStepCount) step = kStepCount;
    s.h = kStepRise * (float)step;
    return s;
}

} // namespace

// ---------------------------------------------------------------------------
// Geometry: grindables and collision
// ---------------------------------------------------------------------------

void Park::AddRail(Vector3 a, Vector3 b) { grindables.push_back(Rail{a, b}); }

void Park::AddSolid(float x0, float x1, float z0, float z1, float top) {
    solids.push_back(Solid{x0, x1, z0, z1, top});
    AddRail(Vector3{x0, top, z0}, Vector3{x1, top, z0});
    AddRail(Vector3{x0, top, z1}, Vector3{x1, top, z1});
    AddRail(Vector3{x0, top, z0}, Vector3{x0, top, z1});
    AddRail(Vector3{x1, top, z0}, Vector3{x1, top, z1});
}

void Park::Init() {
    grindables.clear();
    solids.clear();

    // Flat ledges and manual pads: plateaus you ollie onto and grind along,
    // solid walls at ground level.
    AddSolid(-16.0f, -12.0f, 36.0f, 40.0f, 0.5f);
    AddSolid(12.0f, 18.0f, 30.0f, 36.0f, 0.8f);
    AddSolid(-40.0f, -34.0f, -2.0f, 4.0f, 0.6f);
    AddSolid(20.0f, 26.0f, -14.0f, -8.0f, 0.4f);
    AddSolid(kStairX0, kStairX1, kStairEndZ, kStairPlatformZ, kStepRise * (float)kStepCount);

    // Funbox: all four top edges are grindeable.
    AddRail(Vector3{kFunPX0, kFunH, kFunPZ0}, Vector3{kFunPX1, kFunH, kFunPZ0});
    AddRail(Vector3{kFunPX0, kFunH, kFunPZ1}, Vector3{kFunPX1, kFunH, kFunPZ1});
    AddRail(Vector3{kFunPX0, kFunH, kFunPZ0}, Vector3{kFunPX0, kFunH, kFunPZ1});
    AddRail(Vector3{kFunPX1, kFunH, kFunPZ0}, Vector3{kFunPX1, kFunH, kFunPZ1});

    // Coping of the bank and of the quarter pipe.
    AddRail(Vector3{kBankX0, kBankH, kBankZTop}, Vector3{kBankX1, kBankH, kBankZTop});
    AddRail(Vector3{kQpXCop, kQpH, kQpZ0}, Vector3{kQpXCop, kQpH, kQpZ1});

    // Metal rails: one down the stair set, one flat out in the open.
    AddRail(Vector3{kHandrailX, kHandrailY0, kHandrailZ0},
            Vector3{kHandrailX, kHandrailY1, kHandrailZ1});
    AddRail(Vector3{kRailX, kRailY, kRailZ0}, Vector3{kRailX, kRailY, kRailZ1});

    // Bowl coping: the rim of the bowl, as a ring of short segments.
    for (int i = 0; i < kCopingSegments; ++i) {
        const float a0 = 2.0f * PI * (float)i / (float)kCopingSegments;
        const float a1 = 2.0f * PI * (float)(i + 1) / (float)kCopingSegments;
        AddRail(Vector3{kBowlX + kBowlR * std::cos(a0), 0.0f, kBowlZ + kBowlR * std::sin(a0)},
                Vector3{kBowlX + kBowlR * std::cos(a1), 0.0f, kBowlZ + kBowlR * std::sin(a1)});
    }
}

bool Park::GroundAt(float x, float z, float& outHeight, Vector3& outNormal) const {
    float h = 0.0f;
    float gx = 0.0f;
    float gz = 0.0f;

    // The plaza features are laid out apart, so the tallest one under the
    // skater owns the surface.
    const Sample patches[7] = {
        FunboxShape(x, z),
        RampAlongZ(x, z, kKick1X0, kKick1X1, kKick1Z0, kKick1Z1, kKick1H, Curve::Quad),
        RampAlongZ(x, z, kKick2X0, kKick2X1, kKick2Z0, kKick2Z1, kKick2H, Curve::Quad),
        RampAlongZ(x, z, kBankX0, kBankX1, kBankZBase, kBankZTop, kBankH, Curve::Quad),
        Deck(x, z, kBankX0, kBankX1, -kParkHalf, kBankZTop, kBankH),
        RampAlongX(x, z, kQpXBase, kQpXCop, kQpZ0, kQpZ1, kQpH, Curve::Cubic),
        Deck(x, z, kQpXCop, kParkHalf, kQpZ0, kQpZ1, kQpH),
    };
    for (const Sample& s : patches) {
        if (s.h > h) {
            h = s.h;
            gx = s.dx;
            gz = s.dz;
        }
    }

    const Sample stairs = StairShape(x, z);
    if (stairs.h > h) {
        h = stairs.h;
        gx = stairs.dx;
        gz = stairs.dz;
    }

    for (const Solid& s : solids) {
        if (x >= s.x0 && x <= s.x1 && z >= s.z0 && z <= s.z1 && s.top > h) {
            h = s.top;
            gx = 0.0f;
            gz = 0.0f;
        }
    }

    // The bowl is the only feature that digs below the ground plane.
    const Sample bowl = BowlShape(x, z);
    h += bowl.h;
    gx += bowl.dx;
    gz += bowl.dz;

    const float inv = 1.0f / std::sqrt(gx * gx + 1.0f + gz * gz);
    outHeight = h;
    outNormal = Vector3{-gx * inv, inv, -gz * inv};
    return true;
}

Vector3 Park::Resolve(Vector3 pos) const {
    const float r = kSkaterRadius;

    for (const Solid& s : solids) {
        // Standing on top of the box there is no face to push against.
        if (pos.y > s.top - 0.05f) continue;

        const float cx = Clampf(pos.x, s.x0, s.x1);
        const float cz = Clampf(pos.z, s.z0, s.z1);
        const float dx = pos.x - cx;
        const float dz = pos.z - cz;
        const float d2 = dx * dx + dz * dz;
        if (d2 >= r * r) continue;

        if (d2 > 1e-8f) {
            const float d = std::sqrt(d2);
            pos.x = cx + (dx / d) * r;
            pos.z = cz + (dz / d) * r;
        } else {
            // Centre inside the footprint: leave by the nearest face.
            const float toX0 = pos.x - s.x0;
            const float toX1 = s.x1 - pos.x;
            const float toZ0 = pos.z - s.z0;
            const float toZ1 = s.z1 - pos.z;
            const float m = std::min(std::min(toX0, toX1), std::min(toZ0, toZ1));
            if (m == toX0) pos.x = s.x0 - r;
            else if (m == toX1) pos.x = s.x1 + r;
            else if (m == toZ0) pos.z = s.z0 - r;
            else pos.z = s.z1 + r;
        }
    }

    const float lim = kParkHalf - r;
    pos.x = Clampf(pos.x, -lim, lim);
    pos.z = Clampf(pos.z, -lim, lim);
    return pos;
}

int Park::NearestGrind(Vector3 pos, float tolerance, Vector3& outPoint,
                       Vector3& outDir) const {
    int best = -1;
    float bestD2 = tolerance * tolerance;

    outPoint = pos;
    outDir = Vector3{0.0f, 0.0f, 1.0f};
    if (tolerance <= 0.0f) return -1;

    for (size_t i = 0; i < grindables.size(); ++i) {
        const Rail& rail = grindables[i];
        const float abx = rail.b.x - rail.a.x;
        const float aby = rail.b.y - rail.a.y;
        const float abz = rail.b.z - rail.a.z;
        const float len2 = abx * abx + aby * aby + abz * abz;
        if (len2 < 1e-8f) continue;

        const float apx = pos.x - rail.a.x;
        const float apy = pos.y - rail.a.y;
        const float apz = pos.z - rail.a.z;
        const float t = Clampf((apx * abx + apy * aby + apz * abz) / len2, 0.0f, 1.0f);

        const float px = rail.a.x + abx * t;
        const float py = rail.a.y + aby * t;
        const float pz = rail.a.z + abz * t;
        const float dx = px - pos.x;
        const float dy = py - pos.y;
        const float dz = pz - pos.z;
        const float d2 = dx * dx + dy * dy + dz * dz;
        if (d2 > bestD2) continue;

        const float inv = 1.0f / std::sqrt(len2);
        best = (int)i;
        bestD2 = d2;
        outPoint = Vector3{px, py, pz};
        outDir = Vector3{abx * inv, aby * inv, abz * inv};
    }
    return best;
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------
namespace {

// A quad, as two triangles whose front face looks along `outward` (raylib culls
// back faces, so the winding has to be right whichever way the corners came in).
void DrawQuad(Vector3 a, Vector3 b, Vector3 c, Vector3 d, Vector3 outward, Color col) {
    const float nx = (b.y - a.y) * (c.z - a.z) - (b.z - a.z) * (c.y - a.y);
    const float ny = (b.z - a.z) * (c.x - a.x) - (b.x - a.x) * (c.z - a.z);
    const float nz = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if (nx * outward.x + ny * outward.y + nz * outward.z < 0.0f) {
        const Vector3 t = b;
        b = d;
        d = t;
    }
    DrawTriangle3D(a, b, c, col);
    DrawTriangle3D(a, c, d, col);
}

void DrawTri(Vector3 a, Vector3 b, Vector3 c, Vector3 outward, Color col) {
    const float nx = (b.y - a.y) * (c.z - a.z) - (b.z - a.z) * (c.y - a.y);
    const float ny = (b.z - a.z) * (c.x - a.x) - (b.x - a.x) * (c.z - a.z);
    const float nz = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if (nx * outward.x + ny * outward.y + nz * outward.z < 0.0f) {
        const Vector3 t = b;
        b = c;
        c = t;
    }
    DrawTriangle3D(a, b, c, col);
}

void FlatQuad(float x0, float x1, float z0, float z1, float y, Color col) {
    const Vector3 up{0.0f, 1.0f, 0.0f};
    DrawQuad(Vector3{x0, y, z0}, Vector3{x0, y, z1}, Vector3{x1, y, z1}, Vector3{x1, y, z0},
             up, col);
}

// Sweeps a height profile along `axis`: the surface starts at `origin` (height
// 0) and runs `length` metres, `width` across `side`, rising to
// `height * CurveAt(curve, t)`. `flanks` closes the two long sides when the ramp
// does not come back down to the ground at its far end.
void DrawSweep(Vector3 origin, Vector3 axis, float length, Vector3 side, float width,
               float height, Curve curve, int steps, bool flanks, Color top, Color flankCol) {
    // Keep (axis x side) pointing up, so the surface faces the sky.
    if (axis.z * side.x - axis.x * side.z < 0.0f) {
        side.x = -side.x;
        side.z = -side.z;
    }
    const Vector3 half{side.x * width * 0.5f, 0.0f, side.z * width * 0.5f};
    const Vector3 up{0.0f, 1.0f, 0.0f};

    Vector3 prevL{origin.x - half.x, origin.y, origin.z - half.z};
    Vector3 prevR{origin.x + half.x, origin.y, origin.z + half.z};
    for (int i = 1; i <= steps; ++i) {
        const float t = (float)i / (float)steps;
        const float px = origin.x + axis.x * length * t;
        const float pz = origin.z + axis.z * length * t;
        const float y = origin.y + height * CurveAt(curve, t);
        const Vector3 curL{px - half.x, y, pz - half.z};
        const Vector3 curR{px + half.x, y, pz + half.z};

        DrawQuad(prevL, curL, curR, prevR, up, top);

        if (flanks) {
            const Vector3 footPrevL{prevL.x, origin.y, prevL.z};
            const Vector3 footCurL{curL.x, origin.y, curL.z};
            const Vector3 footPrevR{prevR.x, origin.y, prevR.z};
            const Vector3 footCurR{curR.x, origin.y, curR.z};
            DrawQuad(footPrevL, footCurL, curL, prevL, Vector3{-side.x, 0.0f, -side.z},
                     flankCol);
            DrawQuad(footPrevR, footCurR, curR, prevR, side, flankCol);
        }
        prevL = curL;
        prevR = curR;
    }
}

// One rounded corner of the funbox skirt: a fan from the plateau corner down to
// the arc where the skirt meets the ground.
void DrawFunboxCorner(float px, float pz, float sx, float sz, Color col) {
    const Vector3 up{0.0f, 1.0f, 0.0f};
    const Vector3 apex{px, kFunH, pz};
    Vector3 prev{px + sx * kFunRun, 0.0f, pz};
    const int segs = 4;
    for (int i = 1; i <= segs; ++i) {
        const float a = (PI * 0.5f) * (float)i / (float)segs;
        const Vector3 p{px + sx * kFunRun * std::cos(a), 0.0f,
                        pz + sz * kFunRun * std::sin(a)};
        DrawTri(apex, prev, p, up, col);
        prev = p;
    }
}

// The floor, with the bowl cut out of it: four rectangles around the bowl's
// bounding square, then the corner pieces between that square and the rim.
void DrawGround() {
    const float bx0 = kBowlX - kBowlR;
    const float bx1 = kBowlX + kBowlR;
    const float bz0 = kBowlZ - kBowlR;
    const float bz1 = kBowlZ + kBowlR;

    FlatQuad(-kParkHalf, bx0, -kParkHalf, kParkHalf, 0.0f, kAsphalt);
    FlatQuad(bx1, kParkHalf, -kParkHalf, kParkHalf, 0.0f, kAsphalt);
    FlatQuad(bx0, bx1, -kParkHalf, bz0, 0.0f, kAsphalt);
    FlatQuad(bx0, bx1, bz1, kParkHalf, 0.0f, kAsphalt);

    const Vector3 up{0.0f, 1.0f, 0.0f};
    const int segs = 6;
    for (int cx = 0; cx < 2; ++cx) {
        for (int cz = 0; cz < 2; ++cz) {
            const float sx = (cx == 0) ? -1.0f : 1.0f;
            const float sz = (cz == 0) ? -1.0f : 1.0f;
            const Vector3 corner{kBowlX + sx * kBowlR, 0.0f, kBowlZ + sz * kBowlR};
            const float aMid = std::atan2(sz, sx);
            Vector3 prev{kBowlX + kBowlR * std::cos(aMid - PI * 0.25f), 0.0f,
                         kBowlZ + kBowlR * std::sin(aMid - PI * 0.25f)};
            for (int i = 1; i <= segs; ++i) {
                const float a = aMid - PI * 0.25f + (PI * 0.5f) * (float)i / (float)segs;
                const Vector3 p{kBowlX + kBowlR * std::cos(a), 0.0f,
                                kBowlZ + kBowlR * std::sin(a)};
                DrawTri(corner, prev, p, up, kAsphalt);
                prev = p;
            }
        }
    }

    // Paving seams every 10 m: they break up the big plane and make speed read.
    const float bx0s = bx0, bx1s = bx1, bz0s = bz0, bz1s = bz1;
    for (int i = -4; i <= 4; ++i) {
        const float x = 10.0f * (float)i;
        if (x > bx0s && x < bx1s) {
            if (bz0s > -kParkHalf) DrawCubeV(Vector3{x, 0.002f, (bz0s - kParkHalf) * 0.5f},
                                             Vector3{0.08f, 0.004f, bz0s + kParkHalf}, kSeam);
            DrawCubeV(Vector3{x, 0.002f, (bz1s + kParkHalf) * 0.5f},
                      Vector3{0.08f, 0.004f, kParkHalf - bz1s}, kSeam);
        } else {
            DrawCubeV(Vector3{x, 0.002f, 0.0f}, Vector3{0.08f, 0.004f, 2.0f * kParkHalf}, kSeam);
        }

        const float z = 10.0f * (float)i;
        if (z > bz0s && z < bz1s) {
            DrawCubeV(Vector3{(bx0s - kParkHalf) * 0.5f, 0.002f, z},
                      Vector3{bx0s + kParkHalf, 0.004f, 0.08f}, kSeam);
            DrawCubeV(Vector3{(bx1s + kParkHalf) * 0.5f, 0.002f, z},
                      Vector3{kParkHalf - bx1s, 0.004f, 0.08f}, kSeam);
        } else {
            DrawCubeV(Vector3{0.0f, 0.002f, z}, Vector3{2.0f * kParkHalf, 0.004f, 0.08f}, kSeam);
        }
    }
}

void DrawMarkings() {
    // A quiet painted cross under the plaza; the two strips sit at slightly
    // different heights so they do not fight over the crossing.
    DrawCubeV(Vector3{0.0f, 0.008f, 0.0f},
              Vector3{0.16f, 0.016f, 2.0f * kParkHalf}, kMarking);
    DrawCubeV(Vector3{0.0f, 0.007f, 0.0f},
              Vector3{2.0f * kParkHalf, 0.014f, 0.16f}, kMarking);
}

void DrawBowlFloor() {
    const int segs = 24;
    const int rings = 5;
    const Vector3 up{0.0f, 1.0f, 0.0f};

    for (int ri = 0; ri < rings; ++ri) {
        const float r0 = kBowlR * (float)ri / (float)rings;
        const float r1 = kBowlR * (float)(ri + 1) / (float)rings;
        const float h0 = BowlHeight(r0);
        const float h1 = BowlHeight(r1);
        const Color col = BowlColour(0.5f * (h0 + h1));

        for (int si = 0; si < segs; ++si) {
            const float a0 = 2.0f * PI * (float)si / (float)segs;
            const float a1 = 2.0f * PI * (float)(si + 1) / (float)segs;
            const Vector3 p00{kBowlX + r0 * std::cos(a0), h0, kBowlZ + r0 * std::sin(a0)};
            const Vector3 p01{kBowlX + r0 * std::cos(a1), h0, kBowlZ + r0 * std::sin(a1)};
            const Vector3 p11{kBowlX + r1 * std::cos(a1), h1, kBowlZ + r1 * std::sin(a1)};
            const Vector3 p10{kBowlX + r1 * std::cos(a0), h1, kBowlZ + r1 * std::sin(a0)};
            DrawQuad(p00, p01, p11, p10, up, col);
        }
    }

    // Metal coping around the rim, one short cylinder per segment.
    for (int i = 0; i < kCopingSegments; ++i) {
        const float a0 = 2.0f * PI * (float)i / (float)kCopingSegments;
        const float a1 = 2.0f * PI * (float)(i + 1) / (float)kCopingSegments;
        DrawCylinderEx(
            Vector3{kBowlX + kBowlR * std::cos(a0), 0.03f, kBowlZ + kBowlR * std::sin(a0)},
            Vector3{kBowlX + kBowlR * std::cos(a1), 0.03f, kBowlZ + kBowlR * std::sin(a1)},
            0.055f, 0.055f, 6, kSteel);
    }
}

void DrawFunbox() {
    DrawCubeV(Vector3{0.0f, kFunH * 0.5f, (kFunPZ0 + kFunPZ1) * 0.5f},
              Vector3{kFunPX1 - kFunPX0, kFunH, kFunPZ1 - kFunPZ0}, kConcrete);

    const int steps = 5;
    const float w = kFunPX1 - kFunPX0;
    const float d = kFunPZ1 - kFunPZ0;

    DrawSweep(Vector3{0.0f, 0.0f, kFunPZ1 + kFunRun}, Vector3{0.0f, 0.0f, -1.0f}, kFunRun,
              Vector3{1.0f, 0.0f, 0.0f}, w, kFunH, Curve::Smooth, steps, false,
              kConcreteSkirt, kConcreteSkirt);
    DrawSweep(Vector3{0.0f, 0.0f, kFunPZ0 - kFunRun}, Vector3{0.0f, 0.0f, 1.0f}, kFunRun,
              Vector3{1.0f, 0.0f, 0.0f}, w, kFunH, Curve::Smooth, steps, false,
              kConcreteSkirt, kConcreteSkirt);
    DrawSweep(Vector3{kFunPX1 + kFunRun, 0.0f, 0.0f}, Vector3{-1.0f, 0.0f, 0.0f}, kFunRun,
              Vector3{0.0f, 0.0f, 1.0f}, d, kFunH, Curve::Smooth, steps, false,
              kConcreteSkirt, kConcreteSkirt);
    DrawSweep(Vector3{kFunPX0 - kFunRun, 0.0f, 0.0f}, Vector3{1.0f, 0.0f, 0.0f}, kFunRun,
              Vector3{0.0f, 0.0f, 1.0f}, d, kFunH, Curve::Smooth, steps, false,
              kConcreteSkirt, kConcreteSkirt);

    DrawFunboxCorner(kFunPX0, kFunPZ0, -1.0f, -1.0f, kConcreteSkirt);
    DrawFunboxCorner(kFunPX1, kFunPZ0, 1.0f, -1.0f, kConcreteSkirt);
    DrawFunboxCorner(kFunPX0, kFunPZ1, -1.0f, 1.0f, kConcreteSkirt);
    DrawFunboxCorner(kFunPX1, kFunPZ1, 1.0f, 1.0f, kConcreteSkirt);

    // Dark trim along the plateau rim so the deck reads as a separate surface.
    const float rim = 0.10f;
    DrawCubeV(Vector3{0.0f, kFunH + 0.005f, kFunPZ0 + rim * 0.5f},
              Vector3{w, 0.01f, rim}, kConcreteLit);
    DrawCubeV(Vector3{0.0f, kFunH + 0.005f, kFunPZ1 - rim * 0.5f},
              Vector3{w, 0.01f, rim}, kConcreteLit);
    DrawCubeV(Vector3{kFunPX0 + rim * 0.5f, kFunH + 0.005f, 0.0f},
              Vector3{rim, 0.01f, d}, kConcreteLit);
    DrawCubeV(Vector3{kFunPX1 - rim * 0.5f, kFunH + 0.005f, 0.0f},
              Vector3{rim, 0.01f, d}, kConcreteLit);
}

void DrawKicker(float x0, float x1, float z0, float z1, float height) {
    DrawSweep(Vector3{(x0 + x1) * 0.5f, 0.0f, z0}, Vector3{0.0f, 0.0f, 1.0f}, z1 - z0,
              Vector3{1.0f, 0.0f, 0.0f}, x1 - x0, height, Curve::Quad, 5, true,
              kRamp, kRampDark);
    // Vertical back of the lip.
    DrawQuad(Vector3{x0, 0.0f, z1}, Vector3{x1, 0.0f, z1}, Vector3{x1, height, z1},
             Vector3{x0, height, z1}, Vector3{0.0f, 0.0f, 1.0f}, kRampDark);
}

void DrawBank() {
    DrawSweep(Vector3{0.0f, 0.0f, kBankZBase}, Vector3{0.0f, 0.0f, -1.0f},
              kBankZBase - kBankZTop, Vector3{1.0f, 0.0f, 0.0f}, kBankX1 - kBankX0,
              kBankH, Curve::Quad, 6, true, kRamp, kRampDark);
    // Deck along the top, against the wall.
    FlatQuad(kBankX0, kBankX1, -kParkHalf, kBankZTop, kBankH, kConcrete);
    DrawCylinderEx(Vector3{kBankX0, kBankH, kBankZTop}, Vector3{kBankX1, kBankH, kBankZTop},
                   0.06f, 0.06f, 8, kSteel);
}

void DrawQuarterPipe() {
    DrawSweep(Vector3{kQpXBase, 0.0f, (kQpZ0 + kQpZ1) * 0.5f}, Vector3{1.0f, 0.0f, 0.0f},
              kQpXCop - kQpXBase, Vector3{0.0f, 0.0f, 1.0f}, kQpZ1 - kQpZ0, kQpH,
              Curve::Cubic, 7, true, kRamp, kRampDark);
    FlatQuad(kQpXCop, kParkHalf, kQpZ0, kQpZ1, kQpH, kConcrete);
    DrawCylinderEx(Vector3{kQpXCop, kQpH, kQpZ0}, Vector3{kQpXCop, kQpH, kQpZ1},
                   0.06f, 0.06f, 8, kSteel);
}

void DrawLedgeBox(float x0, float x1, float z0, float z1, float top) {
    DrawCubeV(Vector3{(x0 + x1) * 0.5f, top * 0.5f, (z0 + z1) * 0.5f},
              Vector3{x1 - x0, top, z1 - z0}, kConcrete);
    // Ledge lip, sitting just under the grind height.
    DrawCubeV(Vector3{(x0 + x1) * 0.5f, top - 0.025f, (z0 + z1) * 0.5f},
              Vector3{x1 - x0 + 0.06f, 0.05f, z1 - z0 + 0.06f}, kConcreteLit);
}

void DrawSteps() {
    for (int i = 0; i < kStepCount; ++i) {
        const float zHigh = kStairZBottom - kStepDepth * (float)i;
        const float zLow = zHigh - kStepDepth;
        const float top = kStepRise * (float)(i + 1);
        DrawCubeV(Vector3{(kStairX0 + kStairX1) * 0.5f, top * 0.5f, (zLow + zHigh) * 0.5f},
                  Vector3{kStairX1 - kStairX0, top, kStepDepth}, kConcrete);
    }
}

void DrawPost(Vector3 foot, float top) {
    DrawCylinderEx(foot, Vector3{foot.x, top, foot.z}, 0.04f, 0.04f, 6, kSteel);
}

void DrawRails() {
    DrawCylinderEx(Vector3{kHandrailX, kHandrailY0, kHandrailZ0},
                   Vector3{kHandrailX, kHandrailY1, kHandrailZ1},
                   0.05f, 0.05f, 8, kSteel);
    DrawPost(Vector3{kHandrailX, 0.0f, kHandrailZ0}, kHandrailY0);
    DrawPost(Vector3{kHandrailX, 0.0f, kHandrailZ1}, kHandrailY1);

    DrawCylinderEx(Vector3{kRailX, kRailY, kRailZ0}, Vector3{kRailX, kRailY, kRailZ1},
                   0.05f, 0.05f, 8, kSteel);
    DrawPost(Vector3{kRailX, 0.0f, kRailZ0 + 0.6f}, kRailY);
    DrawPost(Vector3{kRailX, 0.0f, kRailZ1 - 0.6f}, kRailY);
}

void DrawBoundary() {
    const float h = 0.8f;
    const float t = 0.6f;
    const float side = kParkHalf + t * 0.5f;
    DrawCubeV(Vector3{0.0f, h * 0.5f, side}, Vector3{2.0f * kParkHalf + 2.0f * t, h, t},
              kConcreteDark);
    DrawCubeV(Vector3{0.0f, h * 0.5f, -side}, Vector3{2.0f * kParkHalf + 2.0f * t, h, t},
              kConcreteDark);
    DrawCubeV(Vector3{side, h * 0.5f, 0.0f}, Vector3{t, h, 2.0f * kParkHalf},
              kConcreteDark);
    DrawCubeV(Vector3{-side, h * 0.5f, 0.0f}, Vector3{t, h, 2.0f * kParkHalf},
              kConcreteDark);
}

} // namespace

void Park::Draw() const {
    DrawGround();
    DrawMarkings();
    DrawBowlFloor();
    DrawFunbox();
    DrawKicker(kKick1X0, kKick1X1, kKick1Z0, kKick1Z1, kKick1H);
    DrawKicker(kKick2X0, kKick2X1, kKick2Z0, kKick2Z1, kKick2H);
    DrawBank();
    DrawQuarterPipe();
    for (const Solid& s : solids) DrawLedgeBox(s.x0, s.x1, s.z0, s.z1, s.top);
    DrawSteps();
    DrawRails();
    DrawBoundary();
}

// ---------------------------------------------------------------------------
// Chase camera
// ---------------------------------------------------------------------------

void ChaseCamera::Init(Vector3 target, float heading) {
    focus = target;
    aimYaw = heading;
    orbit = 0.0f;
    orbitTarget = 0.0f;
    shake = 0.0f;

    const Vector3 fwd{std::sin(heading), 0.0f, std::cos(heading)};
    camera.position = Vector3{focus.x - fwd.x * kCamDistance,
                              focus.y + kCamHeight,
                              focus.z - fwd.z * kCamDistance};
    camera.up = Vector3{0.0f, 1.0f, 0.0f};
    camera.fovy = 60.0f;
    camera.projection = CAMERA_PERSPECTIVE;
    camera.target = Vector3{focus.x + fwd.x * 3.5f, focus.y + 1.35f,
                            focus.z + fwd.z * 3.5f};
}

void ChaseCamera::Update(float dt, Vector3 target, float heading, float speed,
                         bool mouseLook, const Park& park) {
    // Long frames must not teleport the camera.
    dt = Clampf(dt, 0.0f, 0.1f);

    // Exponential damping: the same lag at any frame rate.
    const float follow = 1.0f - std::exp(-8.0f * dt);
    focus.x = Lerpf(focus.x, target.x, follow);
    focus.y = Lerpf(focus.y, target.y, follow);
    focus.z = Lerpf(focus.z, target.z, follow);

    aimYaw = WrapPi(aimYaw + WrapPi(heading - aimYaw) * (1.0f - std::exp(-4.0f * dt)));

    // Orbiting: the drag accumulates into a target angle, and the camera eases
    // towards it. Letting go recentres behind the skater.
    if (mouseLook) {
        orbitTarget = Clampf(orbitTarget + GetMouseDelta().x * 0.006f, -2.2f, 2.2f);
    } else {
        orbitTarget = 0.0f;
    }
    orbit += (orbitTarget - orbit) * (1.0f - std::exp(-7.0f * dt));

    const float yaw = aimYaw + orbit;
    const Vector3 fwd{std::sin(yaw), 0.0f, std::cos(yaw)};

    Vector3 want{focus.x - fwd.x * kCamDistance, focus.y + kCamHeight,
                 focus.z - fwd.z * kCamDistance};
    if (want.y < kCamMinY) want.y = kCamMinY;

    // Lift the camera over any terrain that would come between it and the
    // skater (the funbox skirt, a bank, the lip of the bowl).
    for (int i = 1; i <= 4; ++i) {
        const float t = 0.25f * (float)i;
        const float px = Lerpf(focus.x, want.x, t);
        const float pz = Lerpf(focus.z, want.z, t);
        const float py = Lerpf(focus.y, want.y, t);
        float groundY = 0.0f;
        Vector3 groundN{};
        if (park.GroundAt(px, pz, groundY, groundN) && py < groundY + 0.5f)
            want.y = std::max(want.y, groundY + 2.0f);
    }

    const float posK = 1.0f - std::exp(-9.0f * dt);
    camera.position.x = Lerpf(camera.position.x, want.x, posK);
    camera.position.y = Lerpf(camera.position.y, want.y, posK);
    camera.position.z = Lerpf(camera.position.z, want.z, posK);

    // Aim slightly ahead of and above the board.
    camera.target = Vector3{focus.x + fwd.x * 3.5f, focus.y + 1.35f,
                            focus.z + fwd.z * 3.5f};

    // FOV opens up with speed.
    const float wantFov = 60.0f + Clampf(speed * 0.6f, 0.0f, 12.0f);
    camera.fovy = Lerpf(camera.fovy, wantFov, 1.0f - std::exp(-3.0f * dt));

    // Decaying positional shake.
    shake *= std::exp(-7.0f * dt);
    if (shake > 0.0f) {
        const float amp = shake * 0.35f;
        camera.position.x += (float)GetRandomValue(-1000, 1000) * 0.001f * amp;
        camera.position.y += (float)GetRandomValue(-1000, 1000) * 0.001f * amp;
        camera.position.z += (float)GetRandomValue(-1000, 1000) * 0.001f * amp;
    } else {
        shake = 0.0f;
    }

    // Never dip under the floor of the plaza (the bowl only digs below y = 0).
    if (camera.position.y < kCamMinY) camera.position.y = kCamMinY;
    {
        float groundY = 0.0f;
        Vector3 groundN{};
        if (park.GroundAt(camera.position.x, camera.position.z, groundY, groundN) &&
            camera.position.y < groundY + 1.0f)
            camera.position.y = groundY + 1.0f;
    }
}

Vector3 ChaseCamera::Forward() const {
    const float yaw = aimYaw + orbit;
    return Vector3{std::sin(yaw), 0.0f, std::cos(yaw)};
}

void ChaseCamera::Shake(float amount) { shake = Clampf(shake + amount, 0.0f, 1.0f); }
