/* The host loses its Direct3D 11 device in the middle of a guest's work
 * (track M25): Windows 11 on Arm froze whole when a GPU submission was
 * refused, because the thread reading a frame back waited for it forever
 * with the executor's lock held (2026-12-28).
 *
 * Without a guest, through the executor (libd3dpt_exec) and DXVK's d3d11:
 *   1. a context clears a render target and reads it back: the control;
 *   2. DXVK_LOSE_DEVICE=1 (DXVK patch 23) refuses the next submission, a
 *      clear with its readback: the batch has to return (an alarm ends a
 *      hung run);
 *   3. the lost device's context gets D3DDDIERR_DEVICEREMOVED for a query;
 *   4. a new context clears and reads back on the device that replaced it,
 *      and the old one is destroyed.
 *
 * Build and run: scripts/test.sh d3d11-lost (D3DPT_EXEC_LIB, DXVK beside
 * D3DPT_DXVK_LIB). Exit 0 pass, 1 fail, 77 no Direct3D 11 on this host.
 */
#include <dlfcn.h>
#include <signal.h>
#include <unistd.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include "../d3dpt/d3dpt_enc.h"
#include "../d3dpt/exec/d3dpt_exec.h"

enum { DIM = 64, PITCH = DIM * 4, BYTES = PITCH * DIM, VRAM = 0x100000 };
enum { RTV = 1, QUERY = 2 };
static d3dpt_exec_t *X;
static uint32_t (*p_submit)(d3dpt_exec_t *, void *, uint32_t);
static uint8_t *vram;
static int failures, losses;

static void cb_log(void *, const char *m)
{
    if (strstr(m, "Direct3D 11 device was lost")) losses++;
    printf("exec: %s\n", m);
}
static void cb_active(void *, int) {}
static void cb_dirty(void *, uint32_t, uint32_t) {}
static void doorbell(d3dpt_enc *e) { p_submit(X, e->shm, D3DPT_SHM_SIZE); }
static void hung(int)
{
    static const char m[] = "FAIL: the batch never returned: something waits for the lost device\n";
    (void)!write(1, m, sizeof m - 1);
    _exit(1);
}
#define CHECK(cond, ...) do { if (!(cond)) failures++; printf("%s: ", (cond) ? "ok" : "FAIL"); printf(__VA_ARGS__); printf("\n"); } while (0)

/* one D11 record's tokens */
struct Toks {
    std::vector<uint8_t> b;
    void tok(uint16_t op, const void *body, uint32_t n, const void *more = nullptr, uint32_t m = 0)
    {
        d3dpt_d11_tok t;
        memset(&t, 0, sizeof t);
        t.op = op;
        t.size = (uint32_t)sizeof t + n + m;
        b.insert(b.end(), (uint8_t *)&t, (uint8_t *)(&t + 1));
        b.insert(b.end(), (const uint8_t *)body, (const uint8_t *)body + n);
        if (m) b.insert(b.end(), (const uint8_t *)more, (const uint8_t *)more + m);
    }
    void ref(uint16_t op, uint32_t a, uint32_t c) { d3dpt_d11_ref r = { a, c }; tok(op, &r, sizeof r); }
    void clear(float r, float g, float bl)
    {
        struct { uint32_t id; float c[4]; } v = { RTV, { r, g, bl, 1 } };
        tok(D3DPT_D11_CLEAR_RTV, &v, sizeof v);
    }
};
/* run it as its own batch; the return slot's HRESULT */
static uint32_t run(d3dpt_enc *e, uint32_t ctx, const Toks &t)
{
    uint32_t off = d3dpt_enc_ret(e, 64);
    d3dpt_d11 *d = (d3dpt_d11 *)d3dpt_enc_cmd(e, D3DPT_OP_D11, sizeof *d, (uint32_t)t.b.size());
    d->ctx = ctx; d->ret_off = off; d->bytes = (uint32_t)t.b.size(); d->flags = 0;
    memcpy(d + 1, t.b.data(), t.b.size());
    d3dpt_enc_result(e, off)->hr = 0;
    alarm(20);
    d3dpt_enc_flush(e);
    alarm(0);
    CHECK(e->last_status == D3DPT_ERR_OK, "context %u's batch is taken (status %u)", ctx, e->last_status);
    return d3dpt_enc_result(e, off)->hr;
}
/* a context's render target, its allocation at `offset`, and an event query */
static void setup(d3dpt_enc *e, uint32_t ctx, uint32_t res, uint32_t offset)
{
    d3dpt_vram_surface *s = (d3dpt_vram_surface *)d3dpt_enc_cmd(e, D3DPT_OP_VRAM_SURFACE, sizeof *s, 0);
    memset(s, 0, sizeof *s);
    s->handle = res; s->offset = offset; s->width = s->pitch = BYTES; s->height = 1; s->caps = D3DPT_VS_D3D11;
    d3dpt_d11_res r;
    memset(&r, 0, sizeof r);
    r.res = res; r.dim = 3 /* TEXTURE2D */; r.format = 87 /* B8G8R8A8_UNORM */; r.bind = 0x20 /* RENDER_TARGET */;
    r.width = r.height = DIM; r.depth = r.mips = r.array = r.samples = 1; r.nsub = 1;
    d3dpt_d11_sub sub = { 0, PITCH, BYTES };
    d3dpt_d11_view v;
    memset(&v, 0, sizeof v);
    v.id = RTV; v.res = res; v.format = 87; v.dim = 4 /* RTV TEXTURE2D */;
    d3dpt_d11_query q = { QUERY, 0 /* EVENT */, 0 };
    uint32_t id = QUERY;
    Toks t;
    t.tok(D3DPT_D11_RES_CREATE, &r, sizeof r, &sub, sizeof sub);
    t.tok(D3DPT_D11_RTV_CREATE, &v, sizeof v);
    t.tok(D3DPT_D11_QUERY_CREATE, &q, sizeof q);
    t.tok(D3DPT_D11_QUERY_END, &id, sizeof id);
    run(e, ctx, t);
}
static bool filled(uint32_t offset, uint32_t want)
{
    for (uint32_t i = 0; i < DIM * DIM; i++) {
        uint32_t c;
        memcpy(&c, vram + offset + i * 4, 4);
        if (c != want) { printf("pixel %u is %08x, not %08x\n", i, c, want); return false; }
    }
    return true;
}

int main()
{
    setvbuf(stdout, nullptr, _IOLBF, 0);
    const char *lib = getenv("D3DPT_EXEC_LIB");
    void *h = dlopen(lib ? lib : "build/d3dpt/libd3dpt_exec.so", RTLD_NOW);
    if (!h) { printf("FAIL: %s\n", dlerror()); return 1; }
#define SYM(n) auto n = (decltype(&d3dpt_exec_##n))dlsym(h, "d3dpt_exec_" #n)
    SYM(version); SYM(create); SYM(attach); SYM(destroy); SYM(set_vram); SYM(features);
    p_submit = (decltype(p_submit))dlsym(h, "d3dpt_exec_submit");
    if (!version || version() != D3DPT_PROTO_VERSION) { printf("FAIL: protocol mismatch\n"); return 1; }
    d3dpt_exec_ops ops = { nullptr, cb_log, cb_active, cb_dirty };
    X = create(&ops);
    if (!X || !(features(X) & D3DPT_EXEC_FEAT_D3D11)) { printf("no Direct3D 11 on this host\n"); return 77; }
    signal(SIGALRM, hung);
    attach(X, 1);
    uint8_t *shm = (uint8_t *)calloc(1, D3DPT_SHM_SIZE);
    vram = (uint8_t *)calloc(1, VRAM);
    set_vram(X, vram, VRAM);
    d3dpt_enc e;
    d3dpt_enc_init(&e, shm, doorbell);

    setup(&e, 1, 10, 0);
    { Toks t; t.clear(1, 0, 0); t.ref(D3DPT_D11_RES_READBACK, 10, 0); run(&e, 1, t); }
    CHECK(filled(0, 0xffff0000u), "the first device draws and reads back");

    setenv("DXVK_LOSE_DEVICE", "1", 1);
    { Toks t; t.clear(0, 1, 0); t.ref(D3DPT_D11_RES_READBACK, 10, 0); run(&e, 1, t); }
    printf("ok: the batch the device was lost in returned\n");
    unsetenv("DXVK_LOSE_DEVICE");

    uint32_t hr;
    { Toks t; t.ref(D3DPT_D11_QUERY_GET, QUERY, 4); hr = run(&e, 1, t); }
    CHECK(losses == 1, "the executor saw the loss (%d)", losses);
    CHECK(hr == 0x88760870u, "the lost device's context is told so (0x%08x)", hr);

    setup(&e, 2, 11, 0x10000);
    { Toks t; t.clear(0, 0, 1); t.ref(D3DPT_D11_RES_READBACK, 11, 0); run(&e, 2, t); }
    CHECK(filled(0x10000, 0xff0000ffu), "a new context draws and reads back on the new device");
    d3dpt_handle *g = (d3dpt_handle *)d3dpt_enc_cmd(&e, D3DPT_OP_CTX_DESTROY, sizeof *g, 0);
    memset(g, 0, sizeof *g);
    g->handle = 1;
    d3dpt_enc_flush(&e);
    CHECK(e.last_status == D3DPT_ERR_OK && losses == 1, "the old context is destroyed, and nothing else was lost");
    alarm(20);
    attach(X, 0);
    destroy(X);
    printf(failures ? "FAIL: %d checks\n" : "PASS\n", failures);
    return failures != 0;
}
