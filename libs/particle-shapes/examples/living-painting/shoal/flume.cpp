// Numerical wave flume: 2-D FLIP/PIC solitary wave breaking on a reef.
// Build: clang++ -std=c++17 -O3 flume.cpp -o flume      Run: ./flume FILE.bin
// Env: DX HEIGHT SPEED RAMP SHELF SECONDS FPS STEEP SHEAR BACK OFFSET TROUGH
// Output (little-endian): u32 magic=12345, Nparticles, Nframes, FPS;
// f32 bottom[261] (x=0..26 step .1); then per frame per particle f32 x,y,vx,vy.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace {
const float G = 9.81f, LX = 26.f, Y0 = -3.f, Y1 = 5.f, DEPTH = 3.f;
float RAMP, SHELF, H;

float env(const char* n, float d) {
    const char* s = std::getenv(n);
    return s && *s ? (float)std::atof(s) : d;
}
float clampf(float v, float a, float b) { return v < a ? a : v > b ? b : v; }

// Flat offshore, steep reef face ending at x=13.5, then a beach reaching y=0 at x=21.
float bottom(float x) {
    const float lip = 13.5f, start = lip - RAMP;
    float y;
    if (x <= start) y = -DEPTH;
    else if (x < lip) {
        float s = (x - start) / RAMP;
        float e = 0.5f * s + 0.5f * s * s * (3 - 2 * s);  // mostly straight, slightly rounded
        y = -DEPTH + (DEPTH - SHELF) * e;
    } else y = -SHELF + SHELF * (x - lip) / (21.f - lip);
    // rocky roughness, confined to the reef
    float w = std::exp(-(x - 12.5f) * (x - 12.5f) / 6.f);
    return y + w * (0.035f * std::sin(7.3f * x) + 0.02f * std::sin(17.1f * x + 1.3f));
}

struct Particle { float x, y, u, v; };

struct Sim {
    int nx, ny, n;
    float dx, idx;
    std::vector<Particle> P;
    std::vector<float> u, v, u0, v0, wu, wv, dens;
    std::vector<uint8_t> solid, fluid, vu, vv;
    std::vector<double> p, r, z, s, q, diag, pre;
    std::vector<int> head, next;
    float rest = 4.f;

    int C(int i, int j) const { return i + nx * j; }
    int U(int i, int j) const { return i + (nx + 1) * j; }

    void init(float d) {
        dx = d; idx = 1 / d;
        nx = (int)std::ceil(LX / dx); ny = (int)std::ceil((Y1 - Y0) / dx); n = nx * ny;
        u.assign((nx + 1) * ny, 0); u0 = wu = u; vu.assign(u.size(), 0);
        v.assign(nx * (ny + 1), 0); v0 = wv = v; vv.assign(v.size(), 0);
        solid.assign(n, 0); fluid = solid; dens.assign(n, 0);
        p.assign(n, 0); r = z = s = q = diag = pre = p;
        head.assign(n, -1);
        for (int j = 0; j < ny; j++)
            for (int i = 0; i < nx; i++)
                solid[C(i, j)] = i == 0 || i == nx - 1 || j == 0 ||
                                 Y0 + (j + .5f) * dx < bottom((i + .5f) * dx);
    }

    // Bilinear sample of a staggered field with offset (ox,oy) in cells.
    float sample(const std::vector<float>& f, int w, int h, float x, float y, float ox, float oy) const {
        float gx = clampf(x * idx - ox, 0, w - 1.001f), gy = clampf((y - Y0) * idx - oy, 0, h - 1.001f);
        int i = (int)gx, j = (int)gy;
        float a = gx - i, b = gy - j;
        const float* c = &f[i + w * j];
        return (1 - b) * ((1 - a) * c[0] + a * c[1]) + b * ((1 - a) * c[w] + a * c[w + 1]);
    }

    void splat(std::vector<float>& f, std::vector<float>& wt, int w, int h, float x, float y,
               float ox, float oy, float val) {
        float gx = clampf(x * idx - ox, 0, w - 1.001f), gy = clampf((y - Y0) * idx - oy, 0, h - 1.001f);
        int i = (int)gx, j = (int)gy;
        float a = gx - i, b = gy - j;
        int k = i + w * j;
        float c[4] = {(1 - a) * (1 - b), a * (1 - b), (1 - a) * b, a * b};
        int o[4] = {k, k + 1, k + w, k + w + 1};
        for (int m = 0; m < 4; m++) { f[o[m]] += c[m] * val; wt[o[m]] += c[m]; }
    }

    int cellOf(const Particle& a) const {
        int i = std::min(nx - 1, std::max(0, (int)(a.x * idx)));
        int j = std::min(ny - 1, std::max(0, (int)((a.y - Y0) * idx)));
        return C(i, j);
    }

    void collide(Particle& a) const {
        float lo = 1.05f * dx, hi = (nx - 1) * dx - .05f * dx;
        if (a.x < lo) { a.x = lo; if (a.u < 0) a.u = 0; }
        if (a.x > hi) { a.x = hi; if (a.u > 0) a.u = 0; }
        if (a.y > Y1 - 2 * dx) { a.y = Y1 - 2 * dx; if (a.v > 0) a.v = 0; }
        float floor = std::max(bottom(a.x), Y0 + dx);
        float slope = (bottom(a.x + .05f) - bottom(a.x - .05f)) / .1f;
        float il = 1 / std::sqrt(1 + slope * slope), nxn = -slope * il, nyn = il;
        float dist = (a.y - floor) * nyn - .15f * dx;
        if (dist < 0) {
            a.x -= dist * nxn; a.y -= dist * nyn;
            a.y = std::max(a.y, bottom(a.x) + .1f * dx);
            float vn = a.u * nxn + a.v * nyn;
            if (vn < 0) { a.u -= vn * nxn; a.v -= vn * nyn; }
        }
    }

    // One Jacobi-like separation pass: keeps particles from clumping.
    void separate() {
        std::fill(head.begin(), head.end(), -1);
        next.resize(P.size());
        for (int k = (int)P.size() - 1; k >= 0; k--) {
            int c = cellOf(P[k]); next[k] = head[c]; head[c] = k;
        }
        const float rad = .46f * dx, r2 = rad * rad;
        for (int k = 0; k < (int)P.size(); k++) {
            Particle& a = P[k];
            int ci = (int)(a.x * idx), cj = (int)((a.y - Y0) * idx);
            for (int j = std::max(0, cj - 1); j <= std::min(ny - 1, cj + 1); j++)
                for (int i = std::max(0, ci - 1); i <= std::min(nx - 1, ci + 1); i++)
                    for (int m = head[C(i, j)]; m >= 0; m = next[m]) {
                        if (m <= k) continue;
                        float ex = P[m].x - a.x, ey = P[m].y - a.y, d2 = ex * ex + ey * ey;
                        if (d2 >= r2 || d2 < 1e-12f) continue;
                        float d = std::sqrt(d2), f = .25f * (rad - d) / d;
                        a.x -= f * ex; a.y -= f * ey;
                        P[m].x += f * ex; P[m].y += f * ey;
                    }
        }
        for (auto& a : P) collide(a);
    }

    void p2g() {
        std::fill(u.begin(), u.end(), 0); std::fill(v.begin(), v.end(), 0);
        std::fill(wu.begin(), wu.end(), 0); std::fill(wv.begin(), wv.end(), 0);
        std::fill(dens.begin(), dens.end(), 0); std::fill(fluid.begin(), fluid.end(), 0);
        std::vector<float>& dw = dscratch; dw.assign(n, 0);
        for (const auto& a : P) {
            splat(u, wu, nx + 1, ny, a.x, a.y, 0, .5f, a.u);
            splat(v, wv, nx, ny + 1, a.x, a.y, .5f, 0, a.v);
            splat(dens, dw, nx, ny, a.x, a.y, .5f, .5f, 1.f);
            int c = cellOf(a);
            if (!solid[c]) fluid[c] = 1;
        }
        for (size_t k = 0; k < u.size(); k++) if (wu[k] > 0) u[k] /= wu[k];
        for (size_t k = 0; k < v.size(); k++) if (wv[k] > 0) v[k] /= wv[k];
    }
    std::vector<float> dscratch;

    void markValid() {
        std::fill(vu.begin(), vu.end(), 0); std::fill(vv.begin(), vv.end(), 0);
        for (int j = 1; j < ny - 1; j++)
            for (int i = 1; i < nx - 1; i++)
                if (fluid[C(i, j)]) {
                    vu[U(i, j)] = vu[U(i + 1, j)] = 1;
                    vv[C(i, j)] = vv[C(i, j + 1)] = 1;
                }
    }

    void boundary(std::vector<float>& a, std::vector<float>& b) const {
        for (int j = 0; j < ny; j++)
            for (int i = 0; i <= nx; i++)
                if (i == 0 || i == nx || solid[C(i - 1, j)] || solid[C(i, j)]) a[U(i, j)] = 0;
        for (int j = 0; j <= ny; j++)
            for (int i = 0; i < nx; i++)
                if (j == 0 || (j < ny && solid[C(i, j)]) || solid[C(i, j - 1)]) b[C(i, j)] = 0;
    }

    static void extrapolate(std::vector<float>& f, const std::vector<uint8_t>& valid, int w, int h) {
        std::vector<uint8_t> a = valid, b;
        for (int it = 0; it < 4; it++) {
            b = a;
            for (int j = 1; j < h - 1; j++)
                for (int i = 1; i < w - 1; i++) {
                    int k = i + w * j;
                    if (a[k]) continue;
                    float sum = 0; int c = 0;
                    for (int m : {k - 1, k + 1, k - w, k + w})
                        if (a[m]) { sum += f[m]; c++; }
                    if (c) { f[k] = sum / c; b[k] = 1; } else f[k] = 0;
                }
            a.swap(b);
        }
        for (size_t k = 0; k < f.size(); k++) if (!a[k]) f[k] = 0;
    }

    // MIC(0)-preconditioned CG. Unknown p is scaled so velocity -= grad(p) in grid units.
    void project(float dt) {
        const int off[4] = {-1, 1, -nx, nx};
        static const float compress = clampf(env("COMPRESS", .005f), 0, 1);
        for (int j = 1; j < ny - 1; j++)
            for (int i = 1; i < nx - 1; i++) {
                int k = C(i, j);
                p[k] = z[k] = s[k] = q[k] = r[k] = diag[k] = pre[k] = 0;
                if (!fluid[k]) continue;
                bool interior = true;
                for (int m = 0; m < 4; m++) {
                    int o = k + off[m];
                    if (!solid[o]) { diag[k] += 1; if (!fluid[o]) interior = false; }
                }
                double div = u[U(i + 1, j)] - u[U(i, j)] + v[C(i, j + 1)] - v[k];
                float err = dens[k] / rest - 1;
                // positive target divergence spreads crowded cells; pull together only in the bulk
                err = err > 0 ? std::min(err, .6f) : interior ? std::max(err, -.3f) * .3f : 0;
                div -= err * std::min(compress / dt, 25.f) * dx;
                r[k] = -div;
            }
        for (int k = nx; k < n - nx; k++) {
            if (!fluid[k] || diag[k] == 0) continue;
            double e = diag[k];
            if (fluid[k - 1]) { double a = pre[k - 1]; e -= a * a * (1 + .97 * (fluid[k - 1 + nx] ? 1 : 0)); }
            if (fluid[k - nx]) { double a = pre[k - nx]; e -= a * a * (1 + .97 * (fluid[k - nx + 1] ? 1 : 0)); }
            if (e < .25 * diag[k]) e = diag[k];
            pre[k] = 1 / std::sqrt(e);
        }
        std::vector<int> cells;
        for (int k = nx; k < n - nx; k++) if (fluid[k] && diag[k] > 0) cells.push_back(k);
        auto precond = [&]() {
            for (int k : cells) {
                double t = r[k];
                if (fluid[k - 1]) t += pre[k - 1] * q[k - 1];
                if (fluid[k - nx]) t += pre[k - nx] * q[k - nx];
                q[k] = t * pre[k];
            }
            for (int c = (int)cells.size() - 1; c >= 0; c--) {
                int k = cells[c];
                double t = q[k];
                if (fluid[k + 1]) t += pre[k] * z[k + 1];
                if (fluid[k + nx]) t += pre[k] * z[k + nx];
                z[k] = t * pre[k];
            }
        };
        precond();
        double sigma = 0, r0 = 0;
        for (int k : cells) { s[k] = z[k]; sigma += z[k] * r[k]; r0 = std::max(r0, std::fabs(r[k])); }
        std::vector<double> As(n, 0);
        for (int it = 0; it < 150 && r0 > 1e-9; it++) {
            double sAs = 0;
            for (int k : cells) {
                double t = diag[k] * s[k];
                for (int m = 0; m < 4; m++) if (fluid[k + off[m]]) t -= s[k + off[m]];
                As[k] = t; sAs += t * s[k];
            }
            if (sAs <= 0) break;
            double al = sigma / sAs, rm = 0;
            for (int k : cells) { p[k] += al * s[k]; r[k] -= al * As[k]; rm = std::max(rm, std::fabs(r[k])); }
            if (rm < 2e-3 * r0 || rm < 1e-6) break;
            precond();
            double sn = 0;
            for (int k : cells) sn += z[k] * r[k];
            double beta = sn / sigma;
            for (int k : cells) s[k] = z[k] + beta * s[k];
            sigma = sn;
        }
        for (int j = 1; j < ny - 1; j++)
            for (int i = 1; i < nx; i++) {
                int k = C(i, j);
                if (!solid[k] && !solid[k - 1] && (fluid[k] || fluid[k - 1]))
                    u[U(i, j)] -= (float)(p[k] - p[k - 1]);
            }
        for (int j = 2; j < ny - 1; j++)
            for (int i = 1; i < nx - 1; i++) {
                int k = C(i, j);
                if (!solid[k] && !solid[k - nx] && (fluid[k] || fluid[k - nx]))
                    v[k] -= (float)(p[k] - p[k - nx]);
            }
    }

    void step(float dt) {
        p2g();
        markValid();
        boundary(u, v);
        u0 = u; v0 = v;
        extrapolate(u0, vu, nx + 1, ny); extrapolate(v0, vv, nx, ny + 1);
        boundary(u0, v0);
        for (size_t k = 0; k < v.size(); k++) if (vv[k]) v[k] -= G * dt;
        boundary(u, v);
        project(dt);
        extrapolate(u, vu, nx + 1, ny); extrapolate(v, vv, nx, ny + 1);
        boundary(u, v);
        static const float flip = clampf(env("FLIP", .98f), 0, 1);
        for (auto& a : P) {
            float nu = sample(u, nx + 1, ny, a.x, a.y, 0, .5f), nv = sample(v, nx, ny + 1, a.x, a.y, .5f, 0);
            float ou = sample(u0, nx + 1, ny, a.x, a.y, 0, .5f), ov = sample(v0, nx, ny + 1, a.x, a.y, .5f, 0);
            a.u = flip * (a.u + nu - ou) + (1 - flip) * nu;
            a.v = flip * (a.v + nv - ov) + (1 - flip) * nv;
            float sp = std::sqrt(a.u * a.u + a.v * a.v);
            if (sp > 14) { a.u *= 14 / sp; a.v *= 14 / sp; }
            // RK2 through the divergence-free grid field
            float mx = a.x + .5f * dt * nu, my = a.y + .5f * dt * nv;
            a.x += dt * sample(u, nx + 1, ny, mx, my, 0, .5f);
            a.y += dt * sample(v, nx, ny + 1, mx, my, .5f, 0);
            collide(a);
        }
        separate();
    }

    void seed(float speed) {
        uint32_t rng = 1234567u;
        auto rnd = [&]() { rng = rng * 1664525u + 1013904223u; return (rng >> 8) / 16777216.f - .5f; };
        const float x0 = env("OFFSET", 6.2f);
        const float k = env("STEEP", 1.f) * std::sqrt(3 * H / (4 * DEPTH * DEPTH * DEPTH));
        const float c = std::sqrt(G * (DEPTH + H));
        const float shear = env("SHEAR", 0.f), back = env("BACK", 0.f), trough = env("TROUGH", 0.f);
        const float fore = env("FORE", 1.f), level = env("LEVEL", 0.f), drop = env("DROP", 0.f);
        auto wave = [&](float x) { float q = 1 / std::cosh((x > x0 ? k * fore : k) * (x - x0)); return H * q * q; };
        auto eta = [&](float x) {
            float d = (x - x0 - 3.f) / 1.35f;
            return wave(x) - trough * std::exp(-.5f * d * d);
        };
        auto U_ = [&](float x) {
            float e = wave(x);
            return c * e / (DEPTH + e);
        };
        auto smooth = [](float a, float b, float x) {
            float s = clampf((x - a) / (b - a), 0, 1);
            return s * s * (3 - 2 * s);
        };
        const float lift = env("LIFT", 1.f), jetWidth = env("JETWIDTH", 1.4f), jetDepth = env("JETDEPTH", 1.1f);
        // added horizontal flow (m/s): surface jet at the crest, opposing shoreward current
        auto extra = [&](float x, float y) {
            float d = (x - x0) / jetWidth;
            float jet = shear * std::exp(-.5f * d * d) * std::exp((y - ((1 - level) * eta(x) + level * H)) / jetDepth);
            return jet - back * smooth(7.f, 11.f, x) * (1 - smooth(15.f, 21.f, x));
        };
        float hd = .5f * dx;
        for (float y = Y0 + dx + .5f * hd; y < Y1 - 3 * dx; y += hd)
            for (float x = dx + .5f * hd; x < (nx - 1) * dx; x += hd) {
                float px = x + .3f * hd * rnd(), py = y + .3f * hd * rnd();
                float b = bottom(px);
                if (py < b + .15f * dx || py > eta(px)) continue;
                float dU = (U_(px + .05f) - U_(px - .05f)) / .1f;
                const float dd = (px - x0) / jetWidth;
                float v = lift * speed * -(py - b) * dU;
                v -= drop * std::exp((py - H) / jetDepth) * std::exp(-.5f * dd * dd);
                P.push_back({px, py, speed * U_(px) + extra(px, py), v});
            }
        // measure rest density from the seeded bulk
        p2g();
        double sum = 0; int cnt = 0;
        for (int j = 2; j < ny - 2; j++)
            for (int i = 2; i < nx - 2; i++) {
                int q = C(i, j);
                if (fluid[q] && fluid[q - 1] && fluid[q + 1] && fluid[q - nx] && fluid[q + nx] &&
                    !solid[q - 1] && !solid[q + 1] && !solid[q - nx]) { sum += dens[q]; cnt++; }
            }
        if (cnt) rest = (float)(sum / cnt);
    }

    float maxSpeed() const {
        float m = 0;
        for (const auto& a : P) m = std::max(m, a.u * a.u + a.v * a.v);
        return std::sqrt(m);
    }

    // Stderr summary. "barrel" = columns with water above an air gap of >= 3 cells.
    void report(float t) {
        std::fill(fluid.begin(), fluid.end(), 0);
        std::vector<int> count(n, 0);
        for (const auto& a : P) count[cellOf(a)]++;
        float cx = 0, cy = -10, front = 0;
        int cols = 0, gapMax = 0; float bx0 = 99, bx1 = 0;
        for (int i = 1; i < nx - 1; i++) {
            int top = -1, gap = 0, best = 0; bool water = false;
            for (int j = 1; j < ny - 1; j++) {
                if (solid[C(i, j)]) continue;
                if (count[C(i, j)] >= 2) {
                    if (water && gap >= 3) best = std::max(best, gap);
                    water = true; gap = 0; top = j;
                } else if (water) gap++;
            }
            if (top < 0) continue;
            float x = (i + .5f) * dx, y = Y0 + (top + 1) * dx;
            if (y > cy) { cy = y; cx = x; }
            front = x;
            if (best) { cols++; gapMax = std::max(gapMax, best); bx0 = std::min(bx0, x); bx1 = std::max(bx1, x); }
        }
        std::fprintf(stderr, "t=%.2f crest=(%.2f,%.2f) front=%.2f vmax=%.2f barrel_cols=%d gap=%.2fm x=[%.1f,%.1f]\n",
                     t, cx, cy, front, maxSpeed(), cols, gapMax * dx, cols ? bx0 : 0, bx1);
    }
};

void put32(FILE* f, uint32_t v) {
    unsigned char b[4] = {(unsigned char)v, (unsigned char)(v >> 8), (unsigned char)(v >> 16), (unsigned char)(v >> 24)};
    std::fwrite(b, 1, 4, f);
}
void putf(FILE* f, float v) { uint32_t u; std::memcpy(&u, &v, 4); put32(f, u); }
}  // namespace

int main(int argc, char** argv) {
    if (argc != 2) { std::fprintf(stderr, "usage: %s FILE.bin\n", argv[0]); return 2; }
    float dx = clampf(env("DX", .09f), .03f, .3f);
    H = clampf(env("HEIGHT", 2.f), .1f, 3.f);
    RAMP = clampf(env("RAMP", 4.f), .3f, 12.f);
    SHELF = clampf(env("SHELF", .65f), .15f, 2.5f);
    float speed = env("SPEED", 1.f);
    float seconds = clampf(env("SECONDS", 5.f), 0, 60);
    int fps = (int)clampf(env("FPS", 60.f), 1, 240);
    int frames = (int)std::lround(seconds * fps) + 1;

    Sim sim;
    sim.init(dx);
    sim.seed(speed);
    FILE* f = std::fopen(argv[1], "wb");
    if (!f) { std::perror(argv[1]); return 1; }
    put32(f, 12345); put32(f, (uint32_t)sim.P.size()); put32(f, frames); put32(f, fps);
    for (int i = 0; i <= 260; i++) putf(f, bottom(i * .1f));
    std::fprintf(stderr, "grid %dx%d dx=%.3f particles=%zu frames=%d H=%.2f ramp=%.2f shelf=%.2f\n",
                 sim.nx, sim.ny, dx, sim.P.size(), frames, H, RAMP, SHELF);

    int steps = 0, every = std::max(1, fps / 4);
    for (int fr = 0; fr < frames; fr++) {
        if (fr) {
            float left = 1.f / fps;
            while (left > 1e-7f) {
                float dt = std::min(.008f, .8f * dx / std::max(sim.maxSpeed(), 1.f));
                int m = std::max(1, (int)std::ceil(left / dt));
                dt = left / m;
                sim.step(dt);
                left -= dt; steps++;
            }
        }
        for (const auto& a : sim.P) { putf(f, a.x); putf(f, a.y); putf(f, a.u); putf(f, a.v); }
        if (fr % every == 0) sim.report((float)fr / fps);
    }
    bool ok = !std::ferror(f);
    ok = std::fclose(f) == 0 && ok;
    std::fprintf(stderr, "steps=%d %s\n", steps, ok ? "done" : "WRITE FAILED");
    return ok ? 0 : 1;
}
