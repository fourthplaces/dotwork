// Riptide basin: 3-D incompressible FLIP/PIC on a staggered grid, a near-breaking swell
// running obliquely over a shoaling beach and four boulders.
// Build: clang++ -std=c++17 -O3 -ffp-contract=off basin.cpp -o basin     Run: ./basin FILE.bin
// Env: DX HEIGHT SPEED SHEAR FPS SECONDS ROCKS(0 removes the boulders)
//      ORIGIN CENTER SKEW WIDTH (crest release z, x focus, obliqueness, x spread)
//      LEDGE(0..1, steep offshore rock faces) ROLL(0..1, initial under-surface push)
// World metres: x lateral, z grows toward shore, h up.
// Output (little-endian): u32 magic=0x33415657, N, F, FPS; then F*N records of 8 bytes:
// i16 x, i16 z, i16 h (millimetres), u8 surface (0 deep..255 exposed), u8 foam.
// Particle identity is its index, the same order in every frame.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace {

const float G = 9.81f;
const float XMIN = -9, XMAX = 9, ZMIN = -1, ZMAX = 25, HMIN = -2.6f, HMAX = 6;
const float VCAP = 12.f, FLIP = .97f;

float env(const char* n, float d) {
    const char* s = std::getenv(n);
    const float v = s && *s ? (float)std::atof(s) : d;
    return std::isfinite(v) ? v : d;
}
float clampf(float v, float a, float b) { return v < a ? a : v > b ? b : v; }
float mix(float a, float b, float t) { return a + (b - a) * t; }
float smooth(float a, float b, float v) {
    float t = clampf((v - a) / (b - a), 0, 1);
    return t * t * (3 - 2 * t);
}

// ---------------------------------------------------------------- solids (one height field)

struct Rock { float x, z, rx, rz, top, phase; };
const Rock ROCK[] = {{-4.76f, 14.62f, 2.65f, 2.05f, 1.48f, .7f},
                     {5.00f, 13.08f, 2.68f, 2.16f, 1.78f, 2.9f},
                     {1.30f, 16.77f, .88f, .80f, .50f, 4.4f},
                     {.27f, 14.08f, .76f, .69f, .50f, 1.9f}};
bool rocksOn = true;
float ledge = 0;  // 0..1: steepens the offshore face of the two main rocks

float bed(float x, float z) {
    const float shore = 18.6f - .38f * x;
    if (z <= 7) return -1.8f;
    if (z <= 13) return mix(-1.8f, -.55f, smooth(7, 13, z));
    if (z <= shore) return mix(-.55f, 0, (z - 13) / (shore - 13));
    return .30f * (z - shore);
}

float exactGround(float x, float z) {
    const float base = bed(x, z);
    float g = base;
    if (!rocksOn) return g;
    for (const Rock& r : ROCK) {
        const float a = (x - r.x) / r.rx, b = (z - r.z) / r.rz;
        float rho = std::sqrt(a * a + b * b);
        if (rho > 1.35f) continue;
        const float th = std::atan2(b, a);
        rho /= 1 + .08f * std::sin(3 * th + r.phase) + .05f * std::sin(5 * th + 2.3f * r.phase);
        if (rho >= 1) continue;
        // rounded shoulders with no flat cap, so water has somewhere downhill to go
        float s = std::pow(1 - rho * rho, .6f);
        // offshore ledge: full for b <= -.25, fading into the original shoreward side at b = 0
        const float w = r.rx > 2 ? ledge * smooth(0, -.25f, b) : 0;
        if (w > 0) s = mix(s, std::pow(1 - std::pow(rho, 5.f), .35f), w);
        const float lump = (.06f * std::sin(3.7f * x + r.phase) * std::sin(4.3f * z) +
                            .025f * std::sin(8.1f * x - 5.3f * z + r.phase)) * s * (1 + .6f * w);  // facets
        const float tilt = (.13f * a + .07f * b) * s;
        float top = base + (r.top - base) * s + lump - tilt;
        if (w > 0) top = std::min(top, r.top + .12f);
        g = std::max(g, top);
    }
    return g;
}

struct Ground {
    static constexpr float D = .08f;
    int nx = 0, nz = 0;
    std::vector<float> h;
    void build() {
        nx = (int)((XMAX - XMIN) / D) + 2;
        nz = (int)((ZMAX - ZMIN) / D) + 2;
        h.resize((size_t)nx * nz);
        for (int k = 0; k < nz; k++)
            for (int i = 0; i < nx; i++) h[i + nx * k] = exactGround(XMIN + i * D, ZMIN + k * D);
    }
    // height and gradient
    float at(float x, float z, float& gx, float& gz) const {
        const float u = clampf((x - XMIN) / D, 0, nx - 1.001f), w = clampf((z - ZMIN) / D, 0, nz - 1.001f);
        const int i = (int)u, k = (int)w;
        const float a = u - i, b = w - k;
        const float* c = &h[i + nx * k];
        gx = ((1 - b) * (c[1] - c[0]) + b * (c[nx + 1] - c[nx])) / D;
        gz = ((1 - a) * (c[nx] - c[0]) + a * (c[nx + 1] - c[1])) / D;
        return (1 - b) * ((1 - a) * c[0] + a * c[1]) + b * ((1 - a) * c[nx] + a * c[nx + 1]);
    }
} ground;

// ---------------------------------------------------------------- simulation

// axes: 0 = x, 1 = h (up), 2 = z. A loose particle is a droplet or thin film too sparse for
// the grid to resolve: it flies or slides on its own momentum until it meets water again.
struct Particle { float p[3], v[3], foam, hit, flight; bool loose; };

struct Sim {
    float dx, idx, org[3];
    int n[3], st[3], N;
    std::vector<Particle> P;
    std::vector<float> vel[3], old[3], wt[3], cen[3], dens, total, air, pr, rhs, curl;
    std::vector<uint8_t> solid, fluid, valid[3];
    std::vector<int> active;

    void init(float d) {
        dx = d;
        idx = 1 / d;
        const float lo[3] = {XMIN, HMIN, ZMIN}, hi[3] = {XMAX, HMAX, ZMAX};
        for (int a = 0; a < 3; a++) {
            org[a] = lo[a] - dx;  // one layer of wall cells outside the domain
            n[a] = (int)std::ceil((hi[a] - lo[a]) / dx) + 2;
        }
        st[0] = 1;
        st[1] = n[0] + 1;
        st[2] = (n[0] + 1) * (n[1] + 1);
        N = st[2] * (n[2] + 1);
        for (int a = 0; a < 3; a++) {
            vel[a].assign(N, 0);
            old[a] = wt[a] = cen[a] = vel[a];
            valid[a].assign(N, 0);
        }
        dens = total = air = pr = rhs = curl = vel[0];
        solid.assign(N, 1);
        fluid.assign(N, 0);
        for (int k = 1; k < n[2] - 1; k++)
            for (int j = 1; j < n[1] - 1; j++)
                for (int i = 1; i < n[0] - 1; i++) {
                    float gx, gz;
                    const float g = ground.at(org[0] + (i + .5f) * dx, org[2] + (k + .5f) * dx, gx, gz);
                    solid[id(i, j, k)] = org[1] + (j + .5f) * dx < g;
                }
    }
    int id(int i, int j, int k) const { return i + st[1] * j + st[2] * k; }

    // Trilinear stencil for a field whose samples sit at cell offset off (in cells).
    struct Stencil { int c[8]; float w[8]; };
    Stencil stencil(const float* p, float ox, float oy, float oz) const {
        const float off[3] = {ox, oy, oz};
        int i[3];
        float f[3];
        for (int a = 0; a < 3; a++) {
            const float g = clampf((p[a] - org[a]) * idx - off[a], 0, n[a] - 1.001f);
            i[a] = (int)g;
            f[a] = g - i[a];
        }
        Stencil s;
        const int base = id(i[0], i[1], i[2]);
        for (int c = 0; c < 8; c++) {
            s.c[c] = base + (c & 1) + ((c >> 1) & 1) * st[1] + ((c >> 2) & 1) * st[2];
            s.w[c] = ((c & 1) ? f[0] : 1 - f[0]) * ((c & 2) ? f[1] : 1 - f[1]) * ((c & 4) ? f[2] : 1 - f[2]);
        }
        return s;
    }
    Stencil face(const float* p, int a) const { return stencil(p, a == 0 ? 0 : .5f, a == 1 ? 0 : .5f, a == 2 ? 0 : .5f); }
    static float get(const std::vector<float>& f, const Stencil& s) {
        float v = 0;
        for (int c = 0; c < 8; c++) v += s.w[c] * f[s.c[c]];
        return v;
    }

    void step(float dt, float rest) {
        // particles to grid
        for (int a = 0; a < 3; a++) {
            std::fill(vel[a].begin(), vel[a].end(), 0.f);
            std::fill(wt[a].begin(), wt[a].end(), 0.f);
        }
        std::fill(dens.begin(), dens.end(), 0.f);
        std::fill(total.begin(), total.end(), 0.f);
        std::fill(fluid.begin(), fluid.end(), 0);
        for (const Particle& q : P) {
            const Stencil s = stencil(q.p, .5f, .5f, .5f);
            for (int c = 0; c < 8; c++) total[s.c[c]] += s.w[c];
            if (q.loose) continue;  // loose water neither fills cells nor drags the grid
            for (int c = 0; c < 8; c++) dens[s.c[c]] += s.w[c];
            for (int a = 0; a < 3; a++) {
                const Stencil s = face(q.p, a);
                for (int c = 0; c < 8; c++) {
                    vel[a][s.c[c]] += s.w[c] * q.v[a];
                    wt[a][s.c[c]] += s.w[c];
                }
            }
            const int cell = id((int)((q.p[0] - org[0]) * idx), (int)((q.p[1] - org[1]) * idx),
                                (int)((q.p[2] - org[2]) * idx));
            if (!solid[cell]) fluid[cell] = 1;
        }
        for (int a = 0; a < 3; a++) {
            for (int c = 0; c < N; c++) {
                valid[a][c] = wt[a][c] > 1e-6f;
                if (valid[a][c]) vel[a][c] /= wt[a][c];
            }
            old[a] = vel[a];
        }
        for (int c = 0; c < N; c++)
            if (valid[1][c]) vel[1][c] -= G * dt;

        active.clear();
        for (int k = 1; k < n[2] - 1; k++)
            for (int j = 1; j < n[1] - 1; j++)
                for (int i = 1; i < n[0] - 1; i++) {
                    const int c = id(i, j, k);
                    if (fluid[c]) active.push_back(c);
                    else pr[c] = 0;
                    for (int a = 0; a < 3; a++)
                        if (solid[c] || solid[c - st[a]]) vel[a][c] = 0;
                }
        project();
        extrapolate();

        // cell-centred velocity and vorticity, for churn
        for (int c : active)
            for (int a = 0; a < 3; a++) cen[a][c] = .5f * (vel[a][c] + vel[a][c + st[a]]);
        for (int c : active) {
            auto d = [&](int comp, int axis) {
                const int l = fluid[c - st[axis]] ? c - st[axis] : c, r = fluid[c + st[axis]] ? c + st[axis] : c;
                return r == l ? 0.f : (cen[comp][r] - cen[comp][l]) * idx / ((r - l) / st[axis]);
            };
            const float wx = d(2, 1) - d(1, 2), wy = d(0, 2) - d(2, 0), wz = d(1, 0) - d(0, 1);
            curl[c] = std::sqrt(wx * wx + wy * wy + wz * wz);
        }
        for (int c = 0; c < N; c++) air[c] = solid[c] ? 1.f : std::min(1.f, total[c] / rest);
        for (size_t i = 0; i < P.size(); i++) advance(P[i], (uint32_t)i, dt);
    }

    void project() {
        for (int c : active) {
            float div = 0;
            for (int a = 0; a < 3; a++) div += vel[a][c + st[a]] - vel[a][c];
            // push apart clumped particles so volume is not lost
            rhs[c] = div - 1.2f * clampf(dens[c] / restDensity - 1.05f, 0, 1.5f);
        }
        const int off[6] = {-st[0], st[0], -st[1], st[1], -st[2], st[2]};
        for (int it = 0; it < 28; it++)
            for (int c : active) {
                float sum = 0;
                int open = 0;
                for (int o : off)
                    if (!solid[c + o]) { sum += pr[c + o]; open++; }  // air cells hold p = 0
                if (open) pr[c] += 1.75f * ((sum - rhs[c]) / open - pr[c]);
            }
        for (int k = 1; k < n[2] - 1; k++)
            for (int j = 1; j < n[1] - 1; j++)
                for (int i = 1; i < n[0] - 1; i++) {
                    const int c = id(i, j, k);
                    for (int a = 0; a < 3; a++) {
                        const int l = c - st[a];
                        if (solid[c] || solid[l]) continue;
                        if (fluid[c] || fluid[l]) {
                            vel[a][c] -= pr[c] - pr[l];
                            valid[a][c] = 1;
                        }
                    }
                }
    }

    // Fill faces with no particles from their neighbours, for both new and old fields.
    void extrapolate() {
        std::vector<std::pair<int, float>> add, addOld;
        for (int a = 0; a < 3; a++) {
            add.clear();
            addOld.clear();
            for (int k = 1; k < n[2] - 1; k++)
                for (int j = 1; j < n[1] - 1; j++)
                    for (int i = 1; i < n[0] - 1; i++) {
                        const int c = id(i, j, k);
                        if (valid[a][c] || solid[c] || solid[c - st[a]]) continue;
                        float s = 0, so = 0;
                        int m = 0;
                        for (int b = 0; b < 3; b++)
                            for (int o : {c - st[b], c + st[b]})
                                if (valid[a][o]) { s += vel[a][o]; so += old[a][o]; m++; }
                        if (m) {
                            add.push_back({c, s / m});
                            addOld.push_back({c, so / m});
                        }
                    }
            for (auto& e : add) vel[a][e.first] = e.second;
            for (auto& e : addOld) old[a][e.first] = e.second;
        }
    }

    float exposure(const Particle& q) const {
        const float probe[5][3] = {{0, .34f, 0}, {.28f, .12f, 0}, {-.28f, .12f, 0}, {0, .12f, .28f}, {0, .12f, -.28f}};
        float e = 0;
        for (int s = 0; s < 5; s++) {
            const float p[3] = {q.p[0] + probe[s][0], q.p[1] + probe[s][1], q.p[2] + probe[s][2]};
            const float open = clampf((.88f - get(air, stencil(p, .5f, .5f, .5f))) / .6f, 0, 1);
            e = std::max(e, open * (s ? .7f : 1.f));
        }
        return e;
    }

    void advance(Particle& q, uint32_t index, float dt) {
        float mid[3];
        if (q.loose) {
            float gx, gz;
            const bool touching = q.p[1] - ground.at(q.p[0], q.p[2], gx, gz) < .05f;
            const float keep = std::exp(-(touching ? .5f : .06f) * dt);  // film friction or air drag
            q.v[1] -= G * dt;
            for (int a = 0; a < 3; a++) mid[a] = q.v[a] *= keep;
        } else {
            for (int a = 0; a < 3; a++) {
                const Stencil s = face(q.p, a);
                const float pic = get(vel[a], s), flip = q.v[a] + pic - get(old[a], s);
                q.v[a] = FLIP * flip + (1 - FLIP) * pic;
                mid[a] = pic;
            }
        }
        const float sp = std::sqrt(q.v[0] * q.v[0] + q.v[1] * q.v[1] + q.v[2] * q.v[2]);
        if (sp > VCAP)
            for (float& v : q.v) v *= VCAP / sp;
        // move with the particle velocity blended toward the divergence-free field
        for (int a = 0; a < 3; a++) q.p[a] += dt * clampf(.5f * (q.v[a] + mid[a]), -VCAP, VCAP);
        q.hit = 0;
        collide(q, index);

        const int cell = id((int)((q.p[0] - org[0]) * idx), (int)((q.p[1] - org[1]) * idx),
                            (int)((q.p[2] - org[2]) * idx));
        const float e = exposure(q);
        const float churn = fluid[cell] ? smooth(3.5f, 9.f, curl[cell]) : 0;
        const float crest = e * smooth(.6f, 2.8f, q.v[1]) * smooth(3.f, 6.5f, sp);
        const float lip = e * smooth(4.5f, 8.f, q.v[2]) * smooth(.1f, 1.f, q.p[1]);
        const float spray = e * e * smooth(4.5f, 9.f, sp) * smooth(.5f, 2.2f, q.p[1]);
        const float impact = smooth(1.2f, 4.5f, q.hit);
        const float target = clampf((.2f + .8f * e) * std::max({.85f * churn, crest, lip, spray, impact}), 0, 1);
        if (target > q.foam) q.foam += (target - q.foam) * (1 - std::exp(-9 * dt));
        else q.foam *= std::exp(-dt / (sp < 1.5f ? .5f : e > .4f ? 1.3f : .8f));

        // phase change, from the density of all water around the particle (hysteresis both ways)
        float gx, gz;
        const float clear = q.p[1] - ground.at(q.p[0], q.p[2], gx, gz);
        const float near = get(total, stencil(q.p, .5f, .5f, .5f)) / restDensity;
        if (q.loose) {
            q.flight += dt;
            if (q.flight > .08f && near > (q.v[1] > 1 ? .8f : .6f)) q.loose = false;
        } else {
            const bool sparse = near < .3f;
            const bool film = clear < .4f * dx && near < .5f;
            const bool launch = e > .55f && near < .62f && sp > 4 && q.v[1] > 1.2f && clear > .5f * dx;
            const bool thrown = q.hit > 2.5f && near < .7f;
            if (sparse || film || launch || thrown) {
                q.loose = true;
                q.flight = 0;
            }
        }
    }

    void bound(Particle& q) const {
        const float m = .02f;
        const float lo[3] = {XMIN + m, HMIN + m, ZMIN + m}, hi[3] = {XMAX - m, HMAX - m, ZMAX - m};
        for (int a = 0; a < 3; a++) {
            if (q.p[a] < lo[a]) { q.p[a] = lo[a]; q.v[a] = std::max(0.f, q.v[a]); }
            if (q.p[a] > hi[a]) { q.p[a] = hi[a]; q.v[a] = std::min(0.f, q.v[a]); }
        }
    }

    // Hard rock strike: keep a little more bounce and turn part of the lost normal energy along
    // the face, mostly upward. Outgoing kinetic energy never exceeds incoming.
    void strike(Particle& q, uint32_t index, const float* nrm, float vn) {
        const float e = .2f, hard = smooth(2.f, 6.f, -vn);
        float t[3], up[3], vt = 0, ul = 0;
        for (int a = 0; a < 3; a++) {
            t[a] = q.v[a] - vn * nrm[a];
            up[a] = (a == 1) - nrm[1] * nrm[a];
            vt += t[a] * t[a];
            ul += up[a] * up[a];
        }
        vt = std::sqrt(vt);
        ul = std::sqrt(ul);
        const float out = std::sqrt(vt * vt + .45f * hard * (1 - e * e) * vn * vn);
        float dir[3], len = 0;
        for (int a = 0; a < 3; a++) dir[a] = (vt > 1e-4f ? t[a] / vt : 0) + (ul > 1e-4f ? .9f * hard * up[a] / ul : 0);
        // rough stone breaks the sheet up: each particle leaves at its own slight angle
        const float twist = .45f * hard * (((index * 2654435761u) >> 16) / 65535.f * 2 - 1);
        const float side[3] = {nrm[1] * dir[2] - nrm[2] * dir[1], nrm[2] * dir[0] - nrm[0] * dir[2],
                               nrm[0] * dir[1] - nrm[1] * dir[0]};
        for (int a = 0; a < 3; a++) {
            dir[a] += twist * side[a];
            len += dir[a] * dir[a];
        }
        len = std::sqrt(len);
        const float scale = len > 1e-4f ? out / len : 0;
        for (int a = 0; a < 3; a++) q.v[a] = dir[a] * scale - e * vn * nrm[a];
    }

    void collide(Particle& q, uint32_t index) {
        bound(q);
        for (int it = 0; it < 4; it++) {
            float gx, gz;
            const float g = ground.at(q.p[0], q.p[2], gx, gz);
            const float depth = g + .01f - q.p[1];
            if (depth <= 0) break;
            const float len = std::sqrt(1 + gx * gx + gz * gz);
            const float nrm[3] = {-gx / len, 1 / len, -gz / len};
            // normal push, bounded so a steep flank cannot fling a particle
            const float push = std::min(depth / len, .5f * dx);
            for (int a = 0; a < 3; a++) q.p[a] += nrm[a] * push;
            const float vn = q.v[0] * nrm[0] + q.v[1] * nrm[1] + q.v[2] * nrm[2];
            if (vn < 0) {
                q.hit = std::max(q.hit, -vn);
                if (vn < -2 && rocksOn && g > bed(q.p[0], q.p[2]) + .05f)
                    strike(q, index, nrm, vn);
                else
                    for (int a = 0; a < 3; a++) q.v[a] -= 1.05f * vn * nrm[a];
            }
        }
        bound(q);
        float gx, gz;
        q.p[1] = std::min(HMAX - .02f, std::max(q.p[1], ground.at(q.p[0], q.p[2], gx, gz)));
    }

    float restDensity = 8;

    // The swell: a steep-fronted oblique ridge, tallest left of centre.
    void seed(float height, float speed, float shear) {
        const float s = dx * .5f;
        // crest release: z base, x focus, obliqueness and x spread
        const float origin = clampf(env("ORIGIN", 4.9f), 3, 8.8f), center = clampf(env("CENTER", -1.5f), -6, 6);
        const float skew = clampf(env("SKEW", .25f), -.65f, .65f), width = clampf(env("WIDTH", 3.6f), 2, 8);
        const float roll = clampf(env("ROLL", 0), 0, 1);  // extra shoreward speed under the surface
        uint32_t rng = 0x9e3779b9u;
        auto rnd = [&]() {
            rng = rng * 1664525u + 1013904223u;
            return (rng >> 8) / 16777216.f - .5f;
        };
        for (float z = ZMIN + .5f * s; z < ZMAX; z += s)
            for (float x = XMIN + .5f * s; x < XMAX; x += s) {
                const float side = std::exp(-std::pow((x - center) / width, 2.f));
                const float amp = height * mix(.38f, 1.f, side);
                const float d = z - (origin - skew * x);
                const float eta = amp * std::exp(-std::pow(d / (d > 0 ? .8f : 1.45f), 2.f));
                for (float h = HMIN + .5f * s; h < eta; h += s) {
                    Particle q{};
                    q.p[0] = x + .4f * s * rnd();
                    q.p[1] = h + .4f * s * rnd();
                    q.p[2] = z + .4f * s * rnd();
                    float gx, gz;
                    const float g = ground.at(q.p[0], q.p[2], gx, gz);
                    if (q.p[1] < g + .03f) continue;
                    const float m = std::exp(-std::pow(d / 1.8f, 2.f)) * std::sqrt(amp / std::max(height, .1f));
                    const float up = clampf((h - g) / std::max(.2f, eta - g), 0, 1);
                    const float lift = std::pow(up, 2 * std::max(.1f, shear));
                    q.v[2] = speed * m * (3.0f + 5.6f * lift) + roll * 2.7f * m * (1 - lift);
                    q.v[0] = speed * m * (1.0f + 1.0f * up);
                    q.v[1] = speed * m * 3.0f * lift * smooth(-1.2f, .4f, d);
                    P.push_back(q);
                }
            }
    }
};

uint8_t byte(float v) { return (uint8_t)std::lround(clampf(v, 0, 1) * 255); }

}  // namespace

int main(int argc, char** argv) {
    if (argc != 2) {
        std::fprintf(stderr, "usage: basin FILE.bin\n");
        return 2;
    }
    const float dx = clampf(env("DX", .32f), .16f, .8f);
    const float height = clampf(env("HEIGHT", 2.65f), 0, 5), speed = clampf(env("SPEED", 1), 0, 2.5f);
    const float shear = clampf(env("SHEAR", 1), .1f, 6);
    const uint32_t fps = (uint32_t)clampf(env("FPS", 20), 1, 120);
    const uint32_t frames = (uint32_t)std::lround(clampf(env("SECONDS", 4.8f), 0, 30) * fps) + 1;
    rocksOn = env("ROCKS", 1) != 0;
    ledge = clampf(env("LEDGE", 0), 0, 1);

    ground.build();
    Sim sim;
    sim.init(dx);
    sim.seed(height, speed, shear);
    const uint32_t count = (uint32_t)sim.P.size();

    FILE* f = std::fopen(argv[1], "wb");
    if (!f) {
        std::perror(argv[1]);
        return 1;
    }
    const uint32_t head[4] = {0x33415657u, count, frames, fps};
    std::fwrite(head, 4, 4, f);
    std::fprintf(stderr, "basin: %u particles, %u frames at %u fps, dx %.2f, rocks %d\n",
                 count, frames, fps, dx, (int)rocksOn);

    // one quiet pass of the grid so the first frame already knows its surface
    for (int c = 0; c < sim.N; c++) sim.air[c] = sim.solid[c] ? 1.f : 0.f;
    for (const Particle& q : sim.P) {
        const Sim::Stencil s = sim.stencil(q.p, .5f, .5f, .5f);
        for (int c = 0; c < 8; c++) sim.air[s.c[c]] = std::min(1.f, sim.air[s.c[c]] + s.w[c] / sim.restDensity);
    }

    std::vector<uint8_t> out((size_t)count * 8);
    for (uint32_t frame = 0; frame < frames; frame++) {
        if (frame) {
            float left = 1.f / fps;
            while (left > 1e-6f) {
                float vmax = 1;
                for (const Particle& q : sim.P)
                    vmax = std::max(vmax, std::sqrt(q.v[0] * q.v[0] + q.v[1] * q.v[1] + q.v[2] * q.v[2]));
                const float limit = std::min(1.f / 60, .9f * dx / vmax);
                const float dt = left / std::ceil(left / limit);
                sim.step(dt, sim.restDensity);
                left -= dt;
            }
        }
        float vmax = 0, top = -9, lead = -9;
        uint32_t foamy = 0, high = 0, onRocks = 0;
        for (uint32_t i = 0; i < count; i++) {
            const Particle& q = sim.P[i];
            const int16_t pos[3] = {(int16_t)std::lround(q.p[0] * 1000), (int16_t)std::lround(q.p[2] * 1000),
                                    (int16_t)std::lround(q.p[1] * 1000)};
            std::memcpy(&out[(size_t)i * 8], pos, 6);
            out[(size_t)i * 8 + 6] = byte(sim.exposure(q));
            out[(size_t)i * 8 + 7] = byte(q.foam);
            vmax = std::max(vmax, std::sqrt(q.v[0] * q.v[0] + q.v[1] * q.v[1] + q.v[2] * q.v[2]));
            top = std::max(top, q.p[1]);
            lead = std::max(lead, q.p[2]);
            foamy += q.foam > .35f;
            high += q.p[1] > 1;
            onRocks += q.p[1] > .25f && q.p[2] > 12;
        }
        if (std::fwrite(out.data(), 1, out.size(), f) != out.size()) {
            std::perror("write");
            std::fclose(f);
            return 1;
        }
        if (frame % 4 == 0 || frame + 1 == frames)
            std::fprintf(stderr, "t %4.2f  vmax %5.2f  top %5.2f  lead z %5.2f  foam %5.1f%%  above1m %6u  shoreUp %6u\n",
                         (float)frame / fps, vmax, top, lead, 100.f * foamy / std::max(1u, count), high, onRocks);
    }
    if (std::fclose(f)) {
        std::perror("close");
        return 1;
    }
    return 0;
}
