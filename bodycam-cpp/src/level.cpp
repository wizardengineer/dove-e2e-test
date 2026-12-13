#include "game.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <vector>

namespace
{
// ----------------------------------------------------------------------------
// Mesh building with baked lighting
// ----------------------------------------------------------------------------
struct BakeLight
{
    Vector3 pos;
    Vector3 color;
    float intensity;
};

std::vector<BakeLight> g_lights;

float Hash01(float x)
{
    float v = std::sinf(x * 12.9898f + 78.233f) * 43758.5453f;
    return v - std::floorf(v);
}

float Noise3(Vector3 p)
{
    return Hash01(p.x * 1.7f + p.y * 3.1f + p.z * 2.3f);
}

Color BakeColor(Color base, Vector3 point, Vector3 normal, float boost = 1.0f)
{
    float r = 0.27f;
    float g = 0.31f;
    float b = 0.37f;

    for (const BakeLight& light : g_lights)
    {
        Vector3 d = light.pos - point;
        float dist2 = d.x * d.x + d.y * d.y + d.z * d.z;
        float invLen = 1.0f / std::sqrtf(dist2 + 1e-4f);
        float ndl = (normal.x * d.x + normal.y * d.y + normal.z * d.z) * invLen;
        if (ndl <= 0.0f) continue;
        float energy = light.intensity * ndl / (1.0f + 0.035f * dist2);
        r += light.color.x * energy;
        g += light.color.y * energy;
        b += light.color.z * energy;
    }

    float noise = 0.94f + 0.10f * Noise3(point);
    r *= noise * boost;
    g *= noise * boost;
    b *= noise * boost;

    auto channel = [](float value, float tint) {
        float v = value * tint * 255.0f + 0.5f;
        return (unsigned char)Clampf(v, 0.0f, 255.0f);
    };

    return Color{channel((float)base.r / 255.0f, r), channel((float)base.g / 255.0f, g),
                 channel((float)base.b / 255.0f, b), base.a};
}

struct MeshBuilder
{
    std::vector<float> vertices;
    std::vector<float> normals;
    std::vector<float> texcoords;
    std::vector<unsigned char> colors;
    std::vector<unsigned short> indices;
    bool overflow = false;

    void quad(Vector3 a, Vector3 b, Vector3 c, Vector3 d, Vector3 normal, Color color)
    {
        if ((vertices.size() / 3) + 4 > 65000)
        {
            overflow = true;
            return;
        }

        unsigned short base = (unsigned short)(vertices.size() / 3);
        const Vector3 points[4] = {a, b, c, d};
        const float uvs[8] = {0.0f, 0.0f, 1.0f, 0.0f, 1.0f, 1.0f, 0.0f, 1.0f};

        for (int i = 0; i < 4; i++)
        {
            vertices.push_back(points[i].x);
            vertices.push_back(points[i].y);
            vertices.push_back(points[i].z);
            normals.push_back(normal.x);
            normals.push_back(normal.y);
            normals.push_back(normal.z);
            texcoords.push_back(uvs[i * 2 + 0]);
            texcoords.push_back(uvs[i * 2 + 1]);
            colors.push_back(color.r);
            colors.push_back(color.g);
            colors.push_back(color.b);
            colors.push_back(color.a);
        }

        indices.push_back(base + 0);
        indices.push_back(base + 1);
        indices.push_back(base + 2);
        indices.push_back(base + 0);
        indices.push_back(base + 2);
        indices.push_back(base + 3);
    }

    void triangle(Vector3 a, Vector3 b, Vector3 c, Vector3 normal, Color color)
    {
        if ((vertices.size() / 3) + 3 > 65000)
        {
            overflow = true;
            return;
        }

        unsigned short base = (unsigned short)(vertices.size() / 3);
        const Vector3 points[3] = {a, b, c};
        for (int i = 0; i < 3; i++)
        {
            vertices.push_back(points[i].x);
            vertices.push_back(points[i].y);
            vertices.push_back(points[i].z);
            normals.push_back(normal.x);
            normals.push_back(normal.y);
            normals.push_back(normal.z);
            texcoords.push_back(0.0f);
            texcoords.push_back(0.0f);
            colors.push_back(color.r);
            colors.push_back(color.g);
            colors.push_back(color.b);
            colors.push_back(color.a);
        }
        indices.push_back(base + 0);
        indices.push_back(base + 1);
        indices.push_back(base + 2);
    }

    Mesh build()
    {
        Mesh mesh{};
        mesh.vertexCount = (int)(vertices.size() / 3);
        mesh.triangleCount = (int)(indices.size() / 3);

        if (mesh.vertexCount == 0 || mesh.triangleCount == 0) return mesh;

        mesh.vertices = (float*)MemAlloc(vertices.size() * sizeof(float));
        std::memcpy(mesh.vertices, vertices.data(), vertices.size() * sizeof(float));
        mesh.normals = (float*)MemAlloc(normals.size() * sizeof(float));
        std::memcpy(mesh.normals, normals.data(), normals.size() * sizeof(float));
        mesh.texcoords = (float*)MemAlloc(texcoords.size() * sizeof(float));
        std::memcpy(mesh.texcoords, texcoords.data(), texcoords.size() * sizeof(float));
        mesh.colors = (unsigned char*)MemAlloc(colors.size() * sizeof(unsigned char));
        std::memcpy(mesh.colors, colors.data(), colors.size() * sizeof(unsigned char));
        mesh.indices = (unsigned short*)MemAlloc(indices.size() * sizeof(unsigned short));
        std::memcpy(mesh.indices, indices.data(), indices.size() * sizeof(unsigned short));

        UploadMesh(&mesh, false);
        return mesh;
    }
};

// ----------------------------------------------------------------------------
// Geometry helpers
// ----------------------------------------------------------------------------
void AddBox(MeshBuilder& mb, Vector3 center, Vector3 size, Color color, bool lit = true, float boost = 1.0f)
{
    Vector3 h = size * 0.5f;
    Vector3 mn = center - h;
    Vector3 mx = center + h;

    Vector3 p000{mn.x, mn.y, mn.z};
    Vector3 p100{mx.x, mn.y, mn.z};
    Vector3 p110{mx.x, mx.y, mn.z};
    Vector3 p010{mn.x, mx.y, mn.z};
    Vector3 p001{mn.x, mn.y, mx.z};
    Vector3 p101{mx.x, mn.y, mx.z};
    Vector3 p111{mx.x, mx.y, mx.z};
    Vector3 p011{mn.x, mx.y, mx.z};

    struct Face
    {
        Vector3 a, b, c, d;
        Vector3 normal;
    };

    const Face faces[6] = {
        {p000, p010, p110, p100, Vector3{0, 0, -1}},
        {p001, p101, p111, p011, Vector3{0, 0, 1}},
        {p000, p001, p011, p010, Vector3{-1, 0, 0}},
        {p100, p110, p111, p101, Vector3{1, 0, 0}},
        {p010, p011, p111, p110, Vector3{0, 1, 0}},
        {p000, p100, p101, p001, Vector3{0, -1, 0}},
    };

    for (const Face& f : faces)
    {
        Vector3 faceCenter = (f.a + f.c) * 0.5f;
        Color col = lit ? BakeColor(color, faceCenter, f.normal, boost) : color;
        mb.quad(f.a, f.b, f.c, f.d, f.normal, col);
    }
}

void AddCylinder(MeshBuilder& mb, Vector3 baseCenter, float radius, float height, Color color, int segments = 14,
                 bool lit = true)
{
    const float tau = 6.28318530718f;
    for (int i = 0; i < segments; i++)
    {
        float a0 = tau * (float)i / (float)segments;
        float a1 = tau * (float)(i + 1) / (float)segments;
        float mid = (a0 + a1) * 0.5f;

        Vector3 n{std::cosf(mid), 0.0f, std::sinf(mid)};
        Vector3 b0{baseCenter.x + std::cosf(a0) * radius, baseCenter.y, baseCenter.z + std::sinf(a0) * radius};
        Vector3 b1{baseCenter.x + std::cosf(a1) * radius, baseCenter.y, baseCenter.z + std::sinf(a1) * radius};
        Vector3 t0{b0.x, baseCenter.y + height, b0.z};
        Vector3 t1{b1.x, baseCenter.y + height, b1.z};

        Vector3 center = (b0 + t1) * 0.5f;
        Color col = lit ? BakeColor(color, center, n) : color;
        mb.quad(b0, t0, t1, b1, n, col);
    }

    Vector3 topCenter{baseCenter.x, baseCenter.y + height, baseCenter.z};
    Color topCol = lit ? BakeColor(color, topCenter, Vector3{0, 1, 0}) : color;
    for (int i = 0; i < segments; i++)
    {
        float a0 = tau * (float)i / (float)segments;
        float a1 = tau * (float)(i + 1) / (float)segments;
        Vector3 p0{topCenter.x + std::cosf(a0) * radius, topCenter.y, topCenter.z + std::sinf(a0) * radius};
        Vector3 p1{topCenter.x + std::cosf(a1) * radius, topCenter.y, topCenter.z + std::sinf(a1) * radius};
        mb.triangle(topCenter, p1, p0, Vector3{0, 1, 0}, topCol);
    }
}

void AddCrate(MeshBuilder& mb, std::vector<BoundingBox>& solids, Vector3 baseCenter, Vector3 size, Color base,
              bool collide)
{
    Vector3 center{baseCenter.x, baseCenter.y + size.y * 0.5f, baseCenter.z};
    AddBox(mb, center, size, base);

    float edge = 0.045f;
    Color edgeColor{24, 22, 19, 255};
    float halfX = size.x * 0.5f;
    float halfZ = size.z * 0.5f;

    for (int sx = -1; sx <= 1; sx += 2)
    {
        for (int sz = -1; sz <= 1; sz += 2)
        {
            AddBox(mb, Vector3{center.x + sx * (halfX - edge * 0.5f), center.y, center.z + sz * (halfZ - edge * 0.5f)},
                   Vector3{edge * 1.6f, size.y, edge * 1.6f}, edgeColor);
        }
    }

    float topY = baseCenter.y + size.y - edge * 0.5f + 0.004f;
    float bottomY = baseCenter.y + edge * 0.5f;
    for (float y : {topY, bottomY})
    {
        AddBox(mb, Vector3{center.x, y, center.z - halfZ + edge * 0.5f}, Vector3{size.x, edge, edge}, edgeColor);
        AddBox(mb, Vector3{center.x, y, center.z + halfZ - edge * 0.5f}, Vector3{size.x, edge, edge}, edgeColor);
        AddBox(mb, Vector3{center.x - halfX + edge * 0.5f, y, center.z}, Vector3{edge, edge, size.z}, edgeColor);
        AddBox(mb, Vector3{center.x + halfX - edge * 0.5f, y, center.z}, Vector3{edge, edge, size.z}, edgeColor);
    }

    // Shipping label / stencil plate
    AddBox(mb, Vector3{center.x, center.y + size.y * 0.12f, center.z + halfZ + 0.002f},
           Vector3{size.x * 0.42f, size.y * 0.18f, 0.012f}, Color{176, 168, 140, 255});

    if (collide)
    {
        solids.push_back(BoundingBox{
            Vector3{baseCenter.x - halfX, baseCenter.y, baseCenter.z - halfZ},
            Vector3{baseCenter.x + halfX, baseCenter.y + size.y, baseCenter.z + halfZ},
        });
    }
}

void AddPallet(MeshBuilder& mb, Vector3 baseCenter, float width, float depth)
{
    Color wood{96, 74, 46, 255};
    Color dark{64, 49, 31, 255};
    AddBox(mb, Vector3{baseCenter.x, baseCenter.y + 0.03f, baseCenter.z}, Vector3{width, 0.06f, depth}, dark);
    for (int i = -2; i <= 2; i++)
    {
        AddBox(mb, Vector3{baseCenter.x, baseCenter.y + 0.09f, baseCenter.z + i * depth * 0.2f},
               Vector3{width * 0.96f, 0.05f, depth * 0.1f}, wood);
    }
    for (int i = -1; i <= 1; i += 2)
    {
        AddBox(mb, Vector3{baseCenter.x + i * width * 0.38f, baseCenter.y + 0.03f, baseCenter.z},
               Vector3{0.1f, 0.09f, depth}, wood);
    }
}

void AddBarrel(MeshBuilder& mb, std::vector<BoundingBox>& solids, float x, float z, Color color)
{
    AddCylinder(mb, Vector3{x, 0.0f, z}, 0.30f, 0.92f, color);
    AddCylinder(mb, Vector3{x, 0.20f, z}, 0.315f, 0.035f, Color{32, 31, 28, 255});
    AddCylinder(mb, Vector3{x, 0.66f, z}, 0.315f, 0.035f, Color{32, 31, 28, 255});
    AddCylinder(mb, Vector3{x, 0.90f, z}, 0.312f, 0.03f, Color{54, 52, 46, 255});
    solids.push_back(BoundingBox{Vector3{x - 0.31f, 0.0f, z - 0.31f}, Vector3{x + 0.31f, 0.95f, z + 0.31f}});
}

void AddShelf(MeshBuilder& mb, std::vector<BoundingBox>& solids, float xCenter, float z0, float z1)
{
    const float depth = 1.6f;
    const float half = depth * 0.5f;
    Color frame{52, 57, 60, 255};
    Color board{64, 68, 68, 255};

    for (float z = z0 + 0.15f; z <= z1 - 0.1f; z += 3.4f)
    {
        for (int sx = -1; sx <= 1; sx += 2)
        {
            AddBox(mb, Vector3{xCenter + sx * (half - 0.1f), 3.1f, z}, Vector3{0.12f, 6.2f, 0.12f}, frame);
        }
        AddBox(mb, Vector3{xCenter, 5.95f, z}, Vector3{depth, 0.09f, 0.09f}, frame);
    }

    const float levels[5] = {0.30f, 1.45f, 2.60f, 3.75f, 4.90f};
    for (float y : levels)
    {
        AddBox(mb, Vector3{xCenter, y, (z0 + z1) * 0.5f}, Vector3{depth, 0.07f, z1 - z0}, board);
    }

    Color crateColors[3] = {Color{104, 84, 52, 255}, Color{82, 88, 68, 255}, Color{96, 72, 46, 255}};
    int crateIndex = (int)(xCenter * 3.0f + z0 * 5.0f);
    for (int level = 0; level < 2; level++)
    {
        float y = levels[level * 2 + 1] + 0.035f;
        for (float z = z0 + 0.95f; z < z1 - 0.55f; z += 2.0f)
        {
            float h = Hash01((float)crateIndex * 3.1f + z * 1.7f + xCenter);
            crateIndex++;
            if (h < 0.30f) continue;
            float sx = 1.18f + 0.1f * h;
            float sy = 0.72f + 0.18f * Hash01(z * 2.3f + (float)level);
            Color c = crateColors[(int)(h * 10.0f) % 3];
            AddCrate(mb, solids, Vector3{xCenter, y, z}, Vector3{sx, sy, 1.25f}, c, false);
        }
    }

    solids.push_back(BoundingBox{Vector3{xCenter - half, 0.0f, z0 - 0.05f}, Vector3{xCenter + half, 6.25f, z1 + 0.05f}});
}

void AddPillar(MeshBuilder& mb, std::vector<BoundingBox>& solids, float x, float z)
{
    Color concrete{96, 98, 94, 255};
    AddBox(mb, Vector3{x, 3.58f, z}, Vector3{0.72f, 7.16f, 0.72f}, concrete);
    AddBox(mb, Vector3{x, 0.62f, z}, Vector3{0.76f, 1.15f, 0.76f}, Color{148, 117, 26, 255});
    AddBox(mb, Vector3{x, 0.05f, z}, Vector3{1.05f, 0.10f, 1.05f}, Color{58, 60, 58, 255});
    solids.push_back(BoundingBox{Vector3{x - 0.4f, 0.0f, z - 0.4f}, Vector3{x + 0.4f, 7.2f, z + 0.4f}});
}

void AddWall(MeshBuilder& mb, std::vector<BoundingBox>& solids, Vector3 center, Vector3 size, Color color)
{
    AddBox(mb, center, size, color);
    solids.push_back(BoundingBox{center - size * 0.5f, center + size * 0.5f});
}

void PaintStrip(MeshBuilder& mb, float x0, float z0, float x1, float z1, Color base, float y = 0.012f)
{
    if (x1 < x0) std::swap(x0, x1);
    if (z1 < z0) std::swap(z0, z1);
    Vector3 p0{x0, y, z0};
    Vector3 p1{x0, y, z1};
    Vector3 p2{x1, y, z1};
    Vector3 p3{x1, y, z0};
    Vector3 center{(x0 + x1) * 0.5f, y, (z0 + z1) * 0.5f};
    Color col = BakeColor(base, center, Vector3{0, 1, 0});
    mb.quad(p0, p1, p2, p3, Vector3{0, 1, 0}, col);
}

void AddFloor(MeshBuilder& mb)
{
    const float cell = 1.0f;
    for (float x = -24.0f; x < 24.0f; x += cell)
    {
        for (float z = -24.0f; z < 24.0f; z += cell)
        {
            float n = Noise3(Vector3{x * 0.37f, 0.0f, z * 0.41f});
            int tint = 66 + (int)(n * 22.0f);
            float stain = Noise3(Vector3{x * 0.11f + 7.0f, 3.0f, z * 0.13f});
            Color base{ (unsigned char)tint, (unsigned char)(tint + 2), (unsigned char)(tint + 1), 255 };
            if (stain > 0.80f)
            {
                base = Color{(unsigned char)(tint - 6), (unsigned char)(tint - 5), (unsigned char)(tint - 8), 255};
            }
            else if (stain < 0.12f)
            {
                base = Color{(unsigned char)(tint + 6), (unsigned char)(tint + 5), (unsigned char)(tint + 2), 255};
            }

            Vector3 p0{x, 0.0f, z};
            Vector3 p1{x, 0.0f, z + cell};
            Vector3 p2{x + cell, 0.0f, z + cell};
            Vector3 p3{x + cell, 0.0f, z};
            Vector3 center{x + cell * 0.5f, 0.0f, z + cell * 0.5f};
            mb.quad(p0, p1, p2, p3, Vector3{0, 1, 0}, BakeColor(base, center, Vector3{0, 1, 0}));
        }
    }

    // Ceiling shell
    Color ceiling = BakeColor(Color{46, 48, 50, 255}, Vector3{0, 7.18f, 0}, Vector3{0, -1, 0}, 0.45f);
    mb.quad(Vector3{-24, 7.18f, -24}, Vector3{24, 7.18f, -24}, Vector3{24, 7.18f, 24}, Vector3{-24, 7.18f, 24},
            Vector3{0, -1, 0}, ceiling);

    // Expansion joints
    for (float x : {-12.0f, 0.0f, 12.0f})
    {
        PaintStrip(mb, x - 0.035f, -24.0f, x + 0.035f, 24.0f, Color{42, 43, 42, 255}, 0.015f);
    }
    for (float z : {-12.0f, 0.0f, 12.0f})
    {
        PaintStrip(mb, -24.0f, z - 0.035f, 24.0f, z + 0.035f, Color{42, 43, 42, 255}, 0.015f);
    }

    // Lane markings
    for (float x : {-3.55f, 3.4f})
    {
        PaintStrip(mb, x, -21.0f, x + 0.14f, 21.0f, Color{140, 118, 44, 255}, 0.016f);
    }
    PaintStrip(mb, -21.0f, -3.4f, 21.0f, -3.26f, Color{132, 112, 42, 255}, 0.016f);
    PaintStrip(mb, -21.0f, 3.26f, 21.0f, 3.4f, Color{132, 112, 42, 255}, 0.016f);

    // Hazard stripes at the shelf ends
    for (int side = -1; side <= 1; side += 2)
    {
        for (int i = 0; i < 5; i++)
        {
            float x0 = 9.3f + i * 0.36f;
            float x1 = x0 + 0.36f;
            float z = side > 0 ? 21.0f : -21.45f;
            float z1 = side > 0 ? 21.45f : -21.0f;
            Color c = (i % 2 == 0) ? Color{156, 126, 28, 255} : Color{30, 30, 28, 255};
            PaintStrip(mb, -x1, z, -x0, z1, c, 0.018f);
            PaintStrip(mb, x0, z, x1, z1, c, 0.018f);
        }
    }

    // Painted spawn box
    PaintStrip(mb, -2.2f, 16.6f, 2.2f, 16.75f, Color{118, 120, 112, 255}, 0.018f);
    PaintStrip(mb, -2.2f, 21.2f, 2.2f, 21.35f, Color{118, 120, 112, 255}, 0.018f);
    PaintStrip(mb, -2.2f, 16.6f, -2.05f, 21.35f, Color{118, 120, 112, 255}, 0.018f);
    PaintStrip(mb, 2.05f, 16.6f, 2.2f, 21.35f, Color{118, 120, 112, 255}, 0.018f);
}

void AddOuterWalls(MeshBuilder& mb, std::vector<BoundingBox>& solids, std::vector<Vector3>& lamps)
{
    Color wallColor{92, 95, 92, 255};
    const float t = 0.7f;

    AddWall(mb, solids, Vector3{0, 3.6f, -23.65f}, Vector3{48.0f, 7.2f, t}, wallColor);
    AddWall(mb, solids, Vector3{0, 3.6f, 23.65f}, Vector3{48.0f, 7.2f, t}, wallColor);
    AddWall(mb, solids, Vector3{-23.65f, 3.6f, 0}, Vector3{t, 7.2f, 47.0f}, wallColor);
    AddWall(mb, solids, Vector3{23.65f, 3.6f, 0}, Vector3{t, 7.2f, 47.0f}, wallColor);

    // Skirting, corrugated ribs, top trim
    Color skirt{48, 53, 55, 255};
    Color rib{82, 86, 84, 255};
    Color trim{66, 71, 70, 255};

    for (int side = -1; side <= 1; side += 2)
    {
        float z = side * 23.25f;
        AddBox(mb, Vector3{0, 0.5f, z}, Vector3{47.0f, 1.0f, 0.10f}, skirt);
        AddBox(mb, Vector3{0, 6.75f, z}, Vector3{47.0f, 0.26f, 0.12f}, trim);
        for (float x = -22.0f; x <= 22.0f; x += 2.0f)
        {
            AddBox(mb, Vector3{x, 3.3f, z}, Vector3{0.07f, 5.3f, 0.06f}, rib);
        }

        float xw = side * 23.25f;
        AddBox(mb, Vector3{xw, 0.5f, 0}, Vector3{0.10f, 1.0f, 47.0f}, skirt);
        AddBox(mb, Vector3{xw, 6.75f, 0}, Vector3{0.12f, 0.26f, 47.0f}, trim);
        for (float zz = -22.0f; zz <= 22.0f; zz += 2.0f)
        {
            AddBox(mb, Vector3{xw, 3.3f, zz}, Vector3{0.06f, 5.3f, 0.07f}, rib);
        }
    }

    // High windows on the north wall, cool daylight leaks in
    for (float x = -16.0f; x <= 16.0f; x += 4.0f)
    {
        AddBox(mb, Vector3{x, 5.85f, -23.27f}, Vector3{2.4f, 0.62f, 0.04f}, Color{178, 208, 222, 255}, false);
        AddBox(mb, Vector3{x, 6.18f, -23.24f}, Vector3{2.56f, 0.06f, 0.03f}, Color{36, 38, 40, 255});
        AddBox(mb, Vector3{x, 5.52f, -23.24f}, Vector3{2.56f, 0.06f, 0.03f}, Color{36, 38, 40, 255});
        AddBox(mb, Vector3{x - 1.25f, 5.85f, -23.24f}, Vector3{0.06f, 0.72f, 0.03f}, Color{36, 38, 40, 255});
        AddBox(mb, Vector3{x + 1.25f, 5.85f, -23.24f}, Vector3{0.06f, 0.72f, 0.03f}, Color{36, 38, 40, 255});
    }

    // Ceiling beams, ducts and lamps
    Color steel{72, 75, 74, 255};
    for (float z = -20.0f; z <= 20.0f; z += 5.0f)
    {
        AddBox(mb, Vector3{0, 6.88f, z}, Vector3{47.6f, 0.28f, 0.30f}, steel);
        AddBox(mb, Vector3{0, 6.55f, z}, Vector3{47.6f, 0.10f, 0.10f}, Color{50, 53, 53, 255});
    }
    for (float x : {-20.2f, 20.2f})
    {
        AddBox(mb, Vector3{x, 6.35f, 0}, Vector3{0.62f, 0.48f, 46.0f}, Color{78, 80, 78, 255});
        for (float z = -20.0f; z <= 20.0f; z += 8.0f)
        {
            AddBox(mb, Vector3{x, 6.62f, z}, Vector3{0.10f, 0.22f, 0.10f}, Color{46, 48, 48, 255});
        }
    }

    const Vector3 lampPositions[9] = {
        {-16, 6.10f, -14}, {0, 6.10f, -14}, {16, 6.10f, -14},
        {-16, 6.10f, 0},   {0, 6.10f, 0},   {16, 6.10f, 0},
        {-16, 6.10f, 14},  {0, 6.10f, 14},  {16, 6.10f, 14},
    };
    for (const Vector3& lamp : lampPositions)
    {
        AddBox(mb, Vector3{lamp.x, lamp.y + 0.14f, lamp.z}, Vector3{1.02f, 0.14f, 0.5f}, Color{44, 44, 42, 255});
        AddBox(mb, Vector3{lamp.x, lamp.y, lamp.z}, Vector3{0.86f, 0.05f, 0.34f}, Color{255, 238, 198, 255}, false);
        AddBox(mb, Vector3{lamp.x, lamp.y + 0.32f, lamp.z}, Vector3{0.03f, 0.5f, 0.03f}, Color{40, 42, 42, 255});
        lamps.push_back(Vector3{lamp.x, lamp.y - 0.05f, lamp.z});
    }
}

void AddCatwalk(MeshBuilder& mb, std::vector<BoundingBox>& solids)
{
    // Narrow maintenance catwalk along the east wall
    Color grate{58, 61, 61, 255};
    AddBox(mb, Vector3{22.5f, 4.15f, 0}, Vector3{1.7f, 0.10f, 40.0f}, grate);
    AddBox(mb, Vector3{21.75f, 4.55f, 0}, Vector3{0.05f, 0.7f, 40.0f}, Color{120, 105, 40, 255});
    for (float z = -19.0f; z <= 19.0f; z += 4.0f)
    {
        AddBox(mb, Vector3{22.5f, 2.05f, z}, Vector3{0.08f, 4.2f, 0.08f}, Color{48, 51, 51, 255});
    }
    for (float z = -20.0f; z <= 20.0f; z += 1.0f)
    {
        AddBox(mb, Vector3{22.5f, 4.22f, z}, Vector3{1.55f, 0.05f, 0.06f}, Color{44, 47, 47, 255});
    }
    solids.push_back(BoundingBox{Vector3{21.6f, 4.05f, -20.0f}, Vector3{23.35f, 4.25f, 20.0f}});
}

void AddDetailCrates(MeshBuilder& mb, std::vector<BoundingBox>& solids)
{
    Color wood = {100, 79, 49, 255};
    Color green = {78, 88, 64, 255};
    Color blue = {62, 74, 84, 255};

    AddPallet(mb, Vector3{-2.3f, 0.0f, -8.6f}, 1.7f, 1.5f);
    AddCrate(mb, solids, Vector3{-2.3f, 0.12f, -8.6f}, Vector3{1.45f, 1.25f, 1.35f}, wood, true);
    AddCrate(mb, solids, Vector3{-2.35f, 1.37f, -8.65f}, Vector3{1.05f, 0.85f, 1.0f}, green, true);

    AddPallet(mb, Vector3{2.4f, 0.0f, 5.6f}, 1.8f, 1.6f);
    AddCrate(mb, solids, Vector3{2.4f, 0.12f, 5.6f}, Vector3{1.55f, 1.35f, 1.45f}, green, true);
    AddCrate(mb, solids, Vector3{2.35f, 1.47f, 5.55f}, Vector3{1.1f, 0.8f, 1.05f}, blue, true);

    AddCrate(mb, solids, Vector3{0.1f, 0.0f, -16.2f}, Vector3{1.25f, 1.1f, 1.2f}, blue, true);
    AddCrate(mb, solids, Vector3{-2.6f, 0.0f, 13.4f}, Vector3{1.1f, 0.95f, 1.05f}, wood, true);
    AddPallet(mb, Vector3{1.7f, 0.0f, 16.2f}, 1.4f, 1.3f);
    AddCrate(mb, solids, Vector3{1.7f, 0.12f, 16.2f}, Vector3{1.2f, 1.0f, 1.15f}, green, true);

    // Wall-side stacks
    AddCrate(mb, solids, Vector3{-20.6f, 0.0f, -12.4f}, Vector3{1.4f, 1.2f, 1.35f}, wood, true);
    AddCrate(mb, solids, Vector3{-20.55f, 1.2f, -12.45f}, Vector3{1.05f, 0.8f, 1.0f}, blue, true);

    AddCrate(mb, solids, Vector3{20.7f, 0.0f, -6.2f}, Vector3{1.3f, 1.1f, 1.25f}, green, true);
    AddCrate(mb, solids, Vector3{-19.8f, 0.0f, 6.8f}, Vector3{1.2f, 1.0f, 1.2f}, green, true);
    AddCrate(mb, solids, Vector3{18.9f, 0.0f, 17.2f}, Vector3{1.35f, 1.15f, 1.3f}, wood, true);

    // Fence of pallets along the west wall
    AddPallet(mb, Vector3{-22.7f, 0.0f, -2.4f}, 1.2f, 1.5f);
    AddPallet(mb, Vector3{-22.7f, 0.0f, -0.8f}, 1.2f, 1.5f);

    // A little clutter
    AddCrate(mb, solids, Vector3{9.0f, 0.0f, 1.9f}, Vector3{0.8f, 0.6f, 0.7f}, wood, true);
    AddCrate(mb, solids, Vector3{-9.0f, 0.0f, -1.7f}, Vector3{0.8f, 0.55f, 0.7f}, blue, true);
}

} // namespace

// ----------------------------------------------------------------------------
// Level
// ----------------------------------------------------------------------------
void Level::build()
{
    if (loaded) unload();

    solids.clear();
    patrolPoints.clear();
    enemySpawns.clear();
    lamps.clear();
    g_lights.clear();

    const Vector3 lampPositions[9] = {
        {-16, 6.10f, -14}, {0, 6.10f, -14}, {16, 6.10f, -14},
        {-16, 6.10f, 0},   {0, 6.10f, 0},   {16, 6.10f, 0},
        {-16, 6.10f, 14},  {0, 6.10f, 14},  {16, 6.10f, 14},
    };
    for (const Vector3& lamp : lampPositions)
    {
        g_lights.push_back(BakeLight{lamp, Vector3{1.0f, 0.86f, 0.62f}, 2.8f});
    }
    g_lights.push_back(BakeLight{Vector3{0, 5.8f, -22.0f}, Vector3{0.30f, 0.48f, 0.66f}, 1.5f});
    g_lights.push_back(BakeLight{Vector3{-22.0f, 5.8f, 0}, Vector3{0.22f, 0.32f, 0.46f}, 1.1f});

    MeshBuilder mb;
    AddFloor(mb);
    AddOuterWalls(mb, solids, lamps);
    AddCatwalk(mb, solids);

    AddPillar(mb, solids, -15.5f, -15.5f);
    AddPillar(mb, solids, 15.5f, -15.5f);
    AddPillar(mb, solids, -15.5f, 15.5f);
    AddPillar(mb, solids, 15.5f, 15.5f);
    AddPillar(mb, solids, -15.5f, 0.0f);
    AddPillar(mb, solids, 15.5f, 0.0f);

    AddShelf(mb, solids, -10.0f, -21.0f, -3.3f);
    AddShelf(mb, solids, -10.0f, 3.3f, 21.0f);
    AddShelf(mb, solids, 10.0f, -21.0f, -3.3f);
    AddShelf(mb, solids, 10.0f, 3.3f, 21.0f);

    AddDetailCrates(mb, solids);

    AddBarrel(mb, solids, -14.4f, -19.6f, Color{112, 58, 40, 255});
    AddBarrel(mb, solids, 14.2f, -19.2f, Color{66, 78, 56, 255});
    AddBarrel(mb, solids, 15.0f, 8.1f, Color{48, 62, 78, 255});
    AddBarrel(mb, solids, -17.8f, 2.9f, Color{110, 56, 38, 255});
    AddBarrel(mb, solids, -6.6f, 20.2f, Color{66, 78, 56, 255});
    AddBarrel(mb, solids, 6.8f, -19.8f, Color{52, 64, 78, 255});

    // Sparse wall clutter: breaker boxes
    AddBox(mb, Vector3{-23.15f, 1.4f, 10.0f}, Vector3{0.14f, 0.7f, 0.5f}, Color{78, 82, 78, 255});
    AddBox(mb, Vector3{23.15f, 1.5f, -10.5f}, Vector3{0.14f, 0.55f, 0.4f}, Color{88, 82, 70, 255});

    patrolPoints = {
        Vector3{-19, 0, -20}, Vector3{0, 0, -21}, Vector3{19, 0, -20},
        Vector3{19, 0, -2},   Vector3{19, 0, 14}, Vector3{19, 0, 21},
        Vector3{0, 0, 21},    Vector3{-19, 0, 21}, Vector3{-19, 0, 14},
        Vector3{-19, 0, 2},   Vector3{-6, 0, -18}, Vector3{6, 0, -14},
        Vector3{-6, 0, -6},   Vector3{6, 0, -4},  Vector3{-6, 0, 4},
        Vector3{6, 0, 8},     Vector3{-6, 0, 12}, Vector3{6, 0, 16},
        Vector3{-6, 0, 20},   Vector3{6, 0, 21},  Vector3{12, 0, 0},
        Vector3{-12, 0, 0},
    };

    enemySpawns = {
        Vector3{-20.0f, 0, -19.0f}, Vector3{20.0f, 0, -20.0f}, Vector3{-20.0f, 0, 4.0f},
        Vector3{20.0f, 0, 12.0f},   Vector3{0.0f, 0, -21.0f},  Vector3{7.0f, 0, 0.5f},
        Vector3{-14.0f, 0, 18.0f},
    };

    playerSpawn = Vector3{0.0f, 0.0f, 19.0f};

    Mesh mesh = mb.build();
    if (mesh.vertexCount > 0)
    {
        model = LoadModelFromMesh(mesh);
        model.materials[0].maps[MATERIAL_MAP_DIFFUSE].color = WHITE;
        loaded = true;
    }

    g_lights.clear();
}

void Level::unload()
{
    if (loaded)
    {
        UnloadModel(model);
        model = Model{};
        loaded = false;
    }
}

void Level::draw() const
{
    if (loaded) DrawModel(model, Vector3{0, 0, 0}, 1.0f, WHITE);
}

bool Level::raycast(Vector3 origin, Vector3 dir, float maxDist, RayHit& out, bool includeFloor) const
{
    out = RayHit{};
    float best = maxDist;

    for (int i = 0; i < (int)solids.size(); i++)
    {
        const BoundingBox& box = solids[i];
        float tmin = 0.0f;
        float tmax = best;
        int hitAxis = -1;
        float hitSign = 0.0f;
        bool miss = false;

        for (int axis = 0; axis < 3; axis++)
        {
            float o = axis == 0 ? origin.x : (axis == 1 ? origin.y : origin.z);
            float d = axis == 0 ? dir.x : (axis == 1 ? dir.y : dir.z);
            float mn = axis == 0 ? box.min.x : (axis == 1 ? box.min.y : box.min.z);
            float mx = axis == 0 ? box.max.x : (axis == 1 ? box.max.y : box.max.z);

            if (std::fabsf(d) < 1e-8f)
            {
                if (o < mn || o > mx)
                {
                    miss = true;
                    break;
                }
                continue;
            }

            float tNear = (mn - o) / d;
            float tFar = (mx - o) / d;
            float sign = -1.0f;
            if (tNear > tFar)
            {
                std::swap(tNear, tFar);
                sign = 1.0f;
            }

            if (tNear > tmin)
            {
                tmin = tNear;
                hitAxis = axis;
                hitSign = sign;
            }
            if (tFar < tmax) tmax = tFar;
            if (tmin > tmax)
            {
                miss = true;
                break;
            }
        }

        if (!miss && hitAxis >= 0 && tmin < best && tmin > 0.0f)
        {
            best = tmin;
            out.hit = true;
            out.dist = tmin;
            out.index = i;
            out.point = origin + dir * tmin;
            out.normal = Vector3{0, 0, 0};
            if (hitAxis == 0) out.normal.x = hitSign;
            else if (hitAxis == 1) out.normal.y = hitSign;
            else out.normal.z = hitSign;
        }
    }

    if (includeFloor && dir.y < -1e-6f && origin.y > 0.0f)
    {
        float t = -origin.y / dir.y;
        if (t > 0.0f && t < best)
        {
            best = t;
            out.hit = true;
            out.dist = t;
            out.index = -1;
            out.point = origin + dir * t;
            out.normal = Vector3{0, 1, 0};
        }
    }

    if (includeFloor && dir.y > 1e-6f && origin.y < WORLD_CEILING)
    {
        float t = (WORLD_CEILING - origin.y) / dir.y;
        if (t > 0.0f && t < best)
        {
            best = t;
            out.hit = true;
            out.dist = t;
            out.index = -2;
            out.point = origin + dir * t;
            out.normal = Vector3{0, -1, 0};
        }
    }

    return out.hit;
}

bool Level::blocked(Vector3 feet, float radius) const
{
    for (const BoundingBox& box : solids)
    {
        if (feet.x + radius > box.min.x && feet.x - radius < box.max.x &&
            feet.z + radius > box.min.z && feet.z - radius < box.max.z &&
            feet.y + 0.05f < box.max.y && feet.y + PLAYER_HEIGHT > box.min.y)
        {
            return true;
        }
    }
    return false;
}

void Level::move(Vector3& feet, float radius, Vector3 delta) const
{
    const int steps = std::max(1, (int)std::ceil(LengthXZ(delta) / 0.15f));
    Vector3 step = delta / (float)steps;

    for (int i = 0; i < steps; i++)
    {
        Vector3 test = feet;
        test.x += step.x;
        if (!blocked(test, radius)) feet.x = test.x;

        test = feet;
        test.z += step.z;
        if (!blocked(test, radius)) feet.z = test.z;
    }
}
