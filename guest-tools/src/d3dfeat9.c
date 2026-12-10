/*
 * d3dfeat9: the Direct3D 9 feature test of the paravirtual device (doc 14
 * P3). Where D3DGAME9 is the fixed-function reference scene golden on the
 * rig, this one exercises what games of the era do beyond it, with no
 * D3DX: hand-assembled vs_1_1 / ps_1_1 bytecode, a vertex declaration,
 * shader constants (float, int, bool), a cube texture sampled by the
 * pixel shader, state blocks (recorded and D3DSBT_ALL), an occlusion
 * query, a DEFAULT-pool offscreen surface with ColorFill + StretchRect
 * into a render-target texture, UpdateSurface from system memory into a
 * DEFAULT texture, a clip plane, DrawIndexedPrimitiveUP, scissor.
 *
 * Row E (bottom middle) is one small quad per case the guest DLL once got
 * wrong: UpdateTexture into a DEFAULT texture, a
 * DrawIndexedPrimitiveUP whose vertices start at MinVertexIndex, a vertex
 * buffer Lock(offset, 0) and two nested Locks. Around it: a Clear of more
 * than 64 rects (the strip at the top), a state block recorded and never
 * applied (native leaves the device alone while recording, so nothing may
 * turn wireframe), a lock of the DEFAULT offscreen surface (the square in
 * quad C) and a GetRenderTargetData from a 64-bit render target, the last
 * three read back in the "getters 2" line.
 *
 * Row F (above row E) is shader model 3's vertex texture fetch: a vs_3_0
 * grid lifted and coloured by an R32F heightmap it point-samples through
 * D3DVERTEXTEXTURESAMPLER0, with a ps_3_0. "getters 4" says whether the
 * device let it be drawn.
 *
 * Row G (the left edge) is a depth texture as a shadow map: a D24X8
 * D3DUSAGE_DEPTHSTENCIL texture filled as the depth buffer of a pass of its
 * own each frame, then sampled by a ps_2_0 that compares it against t0.z.
 * "getters 5" says whether the device let it be drawn.
 *
 * Deterministic: -frames N -dump N file.bmp like D3DGAME9. The same source
 * builds natively over DXVK (tools/d3dfeat9-native.cpp); the guest frame
 * through the device must be byte-identical to the native frame, and the
 * log lines (query result, HRESULTs) must match.
 *
 * Build (guest): i686-w64-mingw32-gcc -O2 -o d3dfeat9.exe d3dfeat9.c -ld3d9 -lgdi32 -luser32
 */
#define COBJMACROS
#include <windows.h>
#include <d3d9.h>
#include <stdio.h>
#include <string.h>
#include <math.h>
#include "d3dgame.h"

#define LOG_NAME "D3DFEAT9.LOG"

static const char *hr_str(HRESULT hr) { static char b[32]; sprintf(b, "0x%08lx", (unsigned long)hr); return b; }
#define CHK(call) do { HRESULT hr_ = (call); if (FAILED(hr_)) { game_log("d3dfeat9: %s failed %s", #call, hr_str(hr_)); return 0; } } while (0)

/* --- hand-assembled shaders (SM1.1 token stream, see d3dpt docs) --- */
static const DWORD vs_code[] = {
    0xFFFE0101,                                  /* vs_1_1 */
    0x0000001F, 0x80000000, 0x900F0000,          /* dcl_position v0 */
    0x0000001F, 0x80000003, 0x900F0001,          /* dcl_normal   v1 */
    0x0000001F, 0x8000000A, 0x900F0002,          /* dcl_color    v2 */
    0x0000001F, 0x80000005, 0x900F0003,          /* dcl_texcoord v3 */
    0x00000014, 0xC00F0000, 0x90E40000, 0xA0E40000, /* m4x4 oPos, v0, c0 (D3DSIO_M4x4 = 20) */
    0x00000001, 0xD00F0000, 0x90E40002,          /* mov oD0, v2 */
    0x00000001, 0xE00F0000, 0x90E40003,          /* mov oT0, v3 */
    0x00000001, 0xE00F0001, 0x90E40001,          /* mov oT1, v1 */
    0x0000FFFF
};
static const DWORD ps_tex_code[] = {
    0xFFFF0101,                                  /* ps_1_1 */
    0x00000042, 0xB00F0000,                      /* tex t0 */
    0x00000005, 0x800F0000, 0xB0E40000, 0x90E40000, /* mul r0, t0, v0 */
    0x00000005, 0x800F0000, 0x80E40000, 0xA0E40000, /* mul r0, r0, c0 */
    0x0000FFFF
};
static const DWORD ps_cube_code[] = {
    0xFFFF0101,                                  /* ps_1_1 */
    0x00000042, 0xB00F0001,                      /* tex t1 (cube, 3 coords from oT1) */
    0x00000001, 0x800F0000, 0xB0E40001,          /* mov r0, t1 */
    0x0000FFFF
};

/* row F: vertex texture fetch (SM3). The vertex shader point-samples an
 * R32F heightmap through D3DVERTEXTEXTURESAMPLER0 at each vertex's texel
 * centre, lifts the vertex by it and colours it with it; vs_3_0 must pair
 * with ps_3_0, which passes the colour through */
static const DWORD vs3_vtf_code[] = {
    0xFFFE0300,                                  /* vs_3_0 */
    0x0200001F, 0x80000000, 0x900F0000,          /* dcl_position v0 */
    0x0200001F, 0x80000005, 0x900F0001,          /* dcl_texcoord v1 */
    0x0200001F, 0x80000000, 0xE00F0000,          /* dcl_position o0 */
    0x0200001F, 0x8000000A, 0xE00F0001,          /* dcl_color o1 */
    0x0200001F, 0x90000000, 0xA00F0800,          /* dcl_2d s0 */
    0x05000051, 0xA00F0008, 0x3E800000, 0x00000000, 0x00000000, 0x3F800000, /* def c8, 0.25, 0, 0, 1 */
    0x05000051, 0xA00F0009, 0x3F800000, 0x3F800000, 0x00000000, 0x00000000, /* def c9, 1, 1, 0, 0 */
    0x05000051, 0xA00F000A, 0x3F4CCCCD, 0x3F19999A, 0xBF000000, 0x00000000, /* def c10, 0.8, 0.6, -0.5, 0 */
    0x05000051, 0xA00F000B, 0x3E4CCCCD, 0x3E99999A, 0x3F333333, 0x3F800000, /* def c11, 0.2, 0.3, 0.7, 1 */
    0x03000005, 0x800F0001, 0x90E40001, 0xA0E40009, /* mul r1, v1, c9 (uv, lod 0) */
    0x0300005F, 0x800F0000, 0x80E40001, 0xA0E40800, /* texldl r0, r1, s0 */
    0x02000001, 0x800F0002, 0x90E40000,          /* mov r2, v0 */
    0x04000004, 0x80020002, 0x80000000, 0xA0000008, 0x90550000, /* mad r2.y, r0.x, c8.x, v0.y */
    0x03000014, 0xE00F0000, 0x80E40002, 0xA0E40000, /* m4x4 o0, r2, c0 */
    /* one constant register an instruction, vs_3_0 too: Microsoft's
     * runtime refuses mad o1, r0.x, c10, c11 (DXVK takes it) */
    0x02000001, 0x800F0003, 0xA0E4000B,          /* mov r3, c11 */
    0x04000004, 0xE00F0001, 0x80000000, 0xA0E4000A, 0x80E40003, /* mad o1, r0.x, c10, r3 */
    0x0000FFFF
};
static const DWORD ps3_color_code[] = {
    0xFFFF0300,                                  /* ps_3_0 */
    0x0200001F, 0x8000000A, 0x900F0000,          /* dcl_color v0 */
    0x02000001, 0x800F0800, 0x90E40000,          /* mov oC0, v0 */
    0x0000FFFF
};
#define VTF_W 16
#define VTF_H 4
struct vtx_vtf { float x, y, z, u, v; };
static const D3DVERTEXELEMENT9 vtf_elems[] = {
    { 0, 0,  D3DDECLTYPE_FLOAT3, D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_POSITION, 0 },
    { 0, 12, D3DDECLTYPE_FLOAT2, D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_TEXCOORD, 0 },
    D3DDECL_END()
};

/* row G: a depth texture (D24X8 with D3DUSAGE_DEPTHSTENCIL), drawn into as
 * the depth buffer of a pass of its own, then sampled as a shadow map: the
 * texel compared against t0.z, 1 where the reference is not deeper, the
 * hardware shadow test of the era's NVIDIA drivers */
static const DWORD ps2_shadow_code[] = {
    0xFFFF0200,                                  /* ps_2_0 */
    0x05000051, 0xA00F0000, 0x3F800000, 0x3F400000, 0x3E800000, 0x3F800000, /* def c0, 1, 0.75, 0.25, 1 */
    0x0200001F, 0x80000000, 0xB00F0000,          /* dcl t0 */
    0x0200001F, 0x90000000, 0xA00F0800,          /* dcl_2d s0 */
    0x03000042, 0x800F0000, 0xB0E40000, 0xA0E40800, /* texld r0, t0, s0 */
    0x03000005, 0x800F0000, 0x80E40000, 0xA0E40000, /* mul r0, r0, c0 */
    0x02000001, 0x800F0800, 0x80E40000,          /* mov oC0, r0 */
    0x0000FFFF
};
#define SHADOW_N 64
struct vtx_rhw_c { float x, y, z, rhw; DWORD color; };
struct vtx_rhw_t4 { float x, y, z, rhw, u, v, r, q; };
#define FVF_RHW_T4 (D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE4(0))

struct vtx_decl { float x, y, z, nx, ny, nz; DWORD color; float u, v; };
static const D3DVERTEXELEMENT9 decl_elems[] = {
    { 0, 0,  D3DDECLTYPE_FLOAT3,   D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_POSITION, 0 },
    { 0, 12, D3DDECLTYPE_FLOAT3,   D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_NORMAL,   0 },
    { 0, 24, D3DDECLTYPE_D3DCOLOR, D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_COLOR,    0 },
    { 0, 28, D3DDECLTYPE_FLOAT2,   D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_TEXCOORD, 0 },
    D3DDECL_END()
};

struct gfx {
    IDirect3D9 *d3d;
    IDirect3DDevice9 *dev;
    D3DPRESENT_PARAMETERS pp;
    IDirect3DVertexDeclaration9 *decl;
    IDirect3DVertexBuffer9 *vb;
    IDirect3DIndexBuffer9 *ib;
    IDirect3DTexture9 *checker, *rtt, *def_tex;
    IDirect3DCubeTexture9 *cube;
    IDirect3DSurface9 *offscreen, *sysmem;
    IDirect3DVertexShader9 *vs;
    IDirect3DPixelShader9 *ps_tex, *ps_cube;
    IDirect3DStateBlock9 *sb_quad_a, *sb_all, *sb_wire;
    IDirect3DQuery9 *occ;
    /* row E and the "getters 2" line */
    IDirect3DVertexBuffer9 *vb2;
    IDirect3DTexture9 *upd_src, *upd_dst;
    HRESULT off_hr, rt16_hr;
    DWORD off_px, fill_after_rec;
    int stage2_after_rec;
    BYTE rt16[8];
    /* row F and the "getters 4" line */
    IDirect3DTexture9 *vtf_tex;
    IDirect3DVertexDeclaration9 *vtf_decl;
    IDirect3DVertexShader9 *vs3;
    IDirect3DPixelShader9 *ps3;
    HRESULT vtf_hr;
    const char *vtf_step;   /* the last call make_vtf made, the one vtf_hr is from */
    struct vtx_vtf vtf_v[VTF_W * VTF_H];
    WORD vtf_i[(VTF_W - 1) * (VTF_H - 1) * 6];
    /* row G and the "getters 5" line */
    IDirect3DTexture9 *shadow_tex;
    IDirect3DSurface9 *shadow_ds, *shadow_rt, *main_rt, *main_ds;
    IDirect3DPixelShader9 *ps_shadow;
    HRESULT shadow_hr;
    const char *shadow_step;
    /* the loader thread */
    HANDLE loader;
    volatile LONG loader_stop;
    LONG loader_failed, loader_rounds;
    LONG present_failed;    /* the main thread's side: a batch the loader's records corrupted fails the Present that sends it */
};
static struct game G;
static struct gfx X;

/* a 0.4 x 0.8 quad of row E centred on cx, as a triangle fan */
static void quad_at(struct vtx_pct *q, float cx, DWORD color)
{
    int i;
    for (i = 0; i < 4; i++) {
        q[i].x = cx + (i == 1 || i == 2 ? 0.2f : -0.2f); q[i].y = -1.8f + (i >= 2 ? 0.4f : -0.4f); q[i].z = 0.0f;
        q[i].color = color; q[i].u = (i == 1 || i == 2) ? 1.0f : 0.0f; q[i].v = i >= 2 ? 0.0f : 1.0f;
    }
}

/* The loader thread: resources made, filled and dropped on a second thread
 * while the first one draws, as a game streaming its level does, on a device
 * created D3DCREATE_MULTITHREADED. Nothing it makes is drawn, so the frame
 * stays the oracle's; a call that failed is counted ("getters 3").
 *
 * Paced to two rounds a frame. DXVK frees a released resource only once the
 * frames that could have used it are done, so a loader that never waits
 * outruns the frees whenever the main thread stops presenting (the
 * occlusion-query wait at the dump frame is up to five seconds of that).
 * Natively on an M1 an unpaced run reached a 17.8 GB footprint in five
 * seconds and swapped the machine to a standstill. Two a frame still races
 * the lock on every frame. */
static DWORD WINAPI loader_main(LPVOID unused)
{
    (void)unused;
    while (!X.loader_stop) {
        while (!X.loader_stop && (unsigned long)X.loader_rounds >= 2ul * (*(volatile unsigned *)&G.frame + 1))
            Sleep(1);
        if (X.loader_stop) break;
        IDirect3DTexture9 *t = NULL;
        IDirect3DVertexBuffer9 *b = NULL;
        D3DLOCKED_RECT lr;
        void *p;
        if (FAILED(IDirect3DDevice9_CreateTexture(X.dev, 16, 16, 1, 0, D3DFMT_X8R8G8B8, D3DPOOL_MANAGED, &t, NULL))
            || FAILED(IDirect3DTexture9_LockRect(t, 0, &lr, NULL, 0))) X.loader_failed++;
        else { memset(lr.pBits, 0x5a, 16 * lr.Pitch); if (FAILED(IDirect3DTexture9_UnlockRect(t, 0))) X.loader_failed++; }
        if (t) IDirect3DTexture9_Release(t);
        if (FAILED(IDirect3DDevice9_CreateVertexBuffer(X.dev, 1024, 0, 0, D3DPOOL_MANAGED, &b, NULL))
            || FAILED(IDirect3DVertexBuffer9_Lock(b, 0, 0, &p, 0))) X.loader_failed++;
        else { memset(p, 0xa5, 1024); if (FAILED(IDirect3DVertexBuffer9_Unlock(b))) X.loader_failed++; }
        if (b) IDirect3DVertexBuffer9_Release(b);
        X.loader_rounds++;
    }
    return 0;
}

static int make_resources(void)
{
    D3DLOCKED_RECT lr;
    int level, w, i;
    void *p;
    struct vtx_decl *v;
    WORD *idx;
    IDirect3DSurface9 *rts;
    RECT half;
    static const DWORD face_colors[6] = { 0xffff4040, 0xff40ff40, 0xff4040ff, 0xffffff40, 0xffff40ff, 0xff40ffff };

    CHK(IDirect3DDevice9_CreateVertexDeclaration(X.dev, decl_elems, &X.decl));
    /* two quads in one VB: A (shader + checker) at x<0, B (cube) at x>0 */
    CHK(IDirect3DDevice9_CreateVertexBuffer(X.dev, 8 * sizeof(struct vtx_decl), D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, &X.vb, NULL));
    CHK(IDirect3DVertexBuffer9_Lock(X.vb, 0, 0, &p, 0));
    v = (struct vtx_decl *)p;
    for (i = 0; i < 8; i++) {
        int q = i / 4, c = i % 4;
        float cx = q ? 1.3f : -1.3f;
        v[i].x = cx + (c == 1 || c == 2 ? 1.0f : -1.0f);
        v[i].y = 0.9f + (c >= 2 ? 1.0f : -1.0f);
        v[i].z = 0.0f;
        v[i].nx = (c == 1 || c == 2 ? 1.0f : -1.0f); v[i].ny = (c >= 2 ? 1.0f : -1.0f); v[i].nz = 1.0f;
        v[i].color = c == 0 ? 0xffffffff : c == 1 ? 0xffff8080 : c == 2 ? 0xff80ff80 : 0xff8080ff;
        v[i].u = (c == 1 || c == 2) ? 1.0f : 0.0f; v[i].v = c >= 2 ? 0.0f : 1.0f;
    }
    CHK(IDirect3DVertexBuffer9_Unlock(X.vb));
    CHK(IDirect3DDevice9_CreateIndexBuffer(X.dev, 12 * sizeof(WORD), D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, &X.ib, NULL));
    CHK(IDirect3DIndexBuffer9_Lock(X.ib, 0, 0, &p, 0));
    idx = (WORD *)p;
    for (i = 0; i < 2; i++) { idx[i * 6 + 0] = i * 4; idx[i * 6 + 1] = i * 4 + 2; idx[i * 6 + 2] = i * 4 + 1; idx[i * 6 + 3] = i * 4; idx[i * 6 + 4] = i * 4 + 3; idx[i * 6 + 5] = i * 4 + 2; }
    CHK(IDirect3DIndexBuffer9_Unlock(X.ib));

    CHK(IDirect3DDevice9_CreateTexture(X.dev, 64, 64, 0, 0, D3DFMT_X8R8G8B8, D3DPOOL_MANAGED, &X.checker, NULL));
    for (level = 0, w = 64; w >= 1; level++, w >>= 1) {
        if (FAILED(IDirect3DTexture9_LockRect(X.checker, level, &lr, NULL, 0))) break;
        tex_checker_8888(lr.pBits, lr.Pitch, w, w, level);
        IDirect3DTexture9_UnlockRect(X.checker, level);
    }
    /* cube: six flat colours with a diagonal gradient, 2 mip levels */
    CHK(IDirect3DDevice9_CreateCubeTexture(X.dev, 32, 2, 0, D3DFMT_X8R8G8B8, D3DPOOL_MANAGED, &X.cube, NULL));
    for (i = 0; i < 6; i++) for (level = 0, w = 32; level < 2; level++, w >>= 1) {
        int x, y;
        CHK(IDirect3DCubeTexture9_LockRect(X.cube, (D3DCUBEMAP_FACES)i, level, &lr, NULL, 0));
        for (y = 0; y < w; y++) for (x = 0; x < w; x++) {
            DWORD c = face_colors[i], k = (DWORD)((x + y) * 255 / (2 * w - 2));
            ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] = 0xff000000 | (((c >> 16 & 255) * k / 255) << 16) | (((c >> 8 & 255) * k / 255) << 8) | ((c & 255) * k / 255);
        }
        IDirect3DCubeTexture9_UnlockRect(X.cube, (D3DCUBEMAP_FACES)i, level);
    }
    /* offscreen DEFAULT surface: ColorFill two halves, StretchRect into a render-target texture */
    CHK(IDirect3DDevice9_CreateOffscreenPlainSurface(X.dev, 64, 64, D3DFMT_X8R8G8B8, D3DPOOL_DEFAULT, &X.offscreen, NULL));
    CHK(IDirect3DDevice9_ColorFill(X.dev, X.offscreen, NULL, 0xff204080));
    half.left = 0; half.top = 32; half.right = 64; half.bottom = 64;
    CHK(IDirect3DDevice9_ColorFill(X.dev, X.offscreen, &half, 0xffe0a020));
    {   /* a DEFAULT offscreen plain surface locks: read the fill back, write a square the StretchRect carries */
        RECT lk = { 8, 8, 24, 24 };
        int x, y;
        X.off_hr = IDirect3DSurface9_LockRect(X.offscreen, &lr, &lk, 0);
        if (SUCCEEDED(X.off_hr)) {
            X.off_px = *(DWORD *)lr.pBits & 0xffffff;
            for (y = 0; y < 16; y++) for (x = 0; x < 16; x++)
                ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] = ((x ^ y) & 4) ? 0xff40c040 : 0xffc04040;
            IDirect3DSurface9_UnlockRect(X.offscreen);
        }
    }
    CHK(IDirect3DDevice9_CreateTexture(X.dev, 64, 64, 1, D3DUSAGE_RENDERTARGET, D3DFMT_X8R8G8B8, D3DPOOL_DEFAULT, &X.rtt, NULL));
    CHK(IDirect3DTexture9_GetSurfaceLevel(X.rtt, 0, &rts));
    CHK(IDirect3DDevice9_StretchRect(X.dev, X.offscreen, NULL, rts, NULL, D3DTEXF_NONE));
    IDirect3DSurface9_Release(rts);
    /* system-memory surface with a pattern, UpdateSurface'd into a DEFAULT texture */
    CHK(IDirect3DDevice9_CreateOffscreenPlainSurface(X.dev, 32, 32, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM, &X.sysmem, NULL));
    CHK(IDirect3DSurface9_LockRect(X.sysmem, &lr, NULL, 0));
    {
        int x, y;
        for (y = 0; y < 32; y++) for (x = 0; x < 32; x++)
            ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] = ((x / 4 + y / 4) & 1) ? 0xffffffff : 0xff800000 | (DWORD)(x * 8) << 8 | (DWORD)(y * 8);
    }
    CHK(IDirect3DSurface9_UnlockRect(X.sysmem));
    /* a render-target texture: Microsoft's runtime refuses ColorFill on a
     * DEFAULT texture without D3DUSAGE_RENDERTARGET (Wine's visual.c
     * colorfill_test); DXVK lets it through */
    CHK(IDirect3DDevice9_CreateTexture(X.dev, 64, 64, 1, D3DUSAGE_RENDERTARGET, D3DFMT_X8R8G8B8, D3DPOOL_DEFAULT,
                                       &X.def_tex, NULL));
    CHK(IDirect3DTexture9_GetSurfaceLevel(X.def_tex, 0, &rts));
    CHK(IDirect3DDevice9_ColorFill(X.dev, rts, NULL, 0xff303030));
    {
        POINT pt = { 16, 16 };
        CHK(IDirect3DDevice9_UpdateSurface(X.dev, X.sysmem, NULL, rts, &pt));
    }
    IDirect3DSurface9_Release(rts);

    /* E1: UpdateTexture from a SYSTEMMEM texture into a DEFAULT one */
    CHK(IDirect3DDevice9_CreateTexture(X.dev, 32, 32, 1, 0, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM, &X.upd_src, NULL));
    CHK(IDirect3DTexture9_LockRect(X.upd_src, 0, &lr, NULL, 0));
    {
        int x, y;
        for (y = 0; y < 32; y++) for (x = 0; x < 32; x++)
            ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] = ((x + y) & 8) ? 0xff2060e0 : 0xfff0f0f0;
    }
    CHK(IDirect3DTexture9_UnlockRect(X.upd_src, 0));
    CHK(IDirect3DDevice9_CreateTexture(X.dev, 32, 32, 1, 0, D3DFMT_X8R8G8B8, D3DPOOL_DEFAULT, &X.upd_dst, NULL));
    CHK(IDirect3DDevice9_UpdateTexture(X.dev, (IDirect3DBaseTexture9 *)X.upd_src, (IDirect3DBaseTexture9 *)X.upd_dst));
    /* E3: Lock(offset, 0) runs from offset to the end, and the pointer is at offset.
     * E4: two Locks held at once, each range written, then both unlocked */
    CHK(IDirect3DDevice9_CreateVertexBuffer(X.dev, 12 * sizeof(struct vtx_pct), 0, D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_TEX1, D3DPOOL_MANAGED, &X.vb2, NULL));
    CHK(IDirect3DVertexBuffer9_Lock(X.vb2, 4 * sizeof(struct vtx_pct), 0, &p, 0));
    quad_at((struct vtx_pct *)p, 0.0f, 0xffff8000);
    CHK(IDirect3DVertexBuffer9_Unlock(X.vb2));
    {
        void *p2;
        CHK(IDirect3DVertexBuffer9_Lock(X.vb2, 0, 4 * sizeof(struct vtx_pct), &p, 0));
        CHK(IDirect3DVertexBuffer9_Lock(X.vb2, 8 * sizeof(struct vtx_pct), 4 * sizeof(struct vtx_pct), &p2, 0));
        quad_at((struct vtx_pct *)p, 0.5f, 0xff00c0ff);
        quad_at((struct vtx_pct *)p2, 1.0f, 0xffc000ff);
        CHK(IDirect3DVertexBuffer9_Unlock(X.vb2));
        CHK(IDirect3DVertexBuffer9_Unlock(X.vb2));
    }
    {   /* GetRenderTargetData from a 64-bit render target; its last pixel is what a short copy loses */
        IDirect3DSurface9 *rt16 = NULL, *sys16 = NULL, *bb = NULL;
        X.rt16_hr = IDirect3DDevice9_CreateRenderTarget(X.dev, 4, 4, D3DFMT_A16B16G16R16F, D3DMULTISAMPLE_NONE, 0, FALSE, &rt16, NULL);
        if (SUCCEEDED(X.rt16_hr)) X.rt16_hr = IDirect3DDevice9_CreateOffscreenPlainSurface(X.dev, 4, 4, D3DFMT_A16B16G16R16F, D3DPOOL_SYSTEMMEM, &sys16, NULL);
        if (SUCCEEDED(X.rt16_hr)) X.rt16_hr = IDirect3DDevice9_GetRenderTarget(X.dev, 0, &bb);
        if (SUCCEEDED(X.rt16_hr)) {
            IDirect3DDevice9_SetRenderTarget(X.dev, 0, rt16);
            IDirect3DDevice9_Clear(X.dev, 0, NULL, D3DCLEAR_TARGET, 0xff804020, 1.0f, 0);
            X.rt16_hr = IDirect3DDevice9_GetRenderTargetData(X.dev, rt16, sys16);
            IDirect3DDevice9_SetRenderTarget(X.dev, 0, bb);
        }
        if (SUCCEEDED(X.rt16_hr) && SUCCEEDED(X.rt16_hr = IDirect3DSurface9_LockRect(sys16, &lr, NULL, D3DLOCK_READONLY))) {
            memcpy(X.rt16, (char *)lr.pBits + 3 * lr.Pitch + 3 * 8, 8);
            IDirect3DSurface9_UnlockRect(sys16);
        }
        if (bb) IDirect3DSurface9_Release(bb);
        if (sys16) IDirect3DSurface9_Release(sys16);
        if (rt16) IDirect3DSurface9_Release(rt16);
    }

    CHK(IDirect3DDevice9_CreateVertexShader(X.dev, vs_code, &X.vs));
    CHK(IDirect3DDevice9_CreatePixelShader(X.dev, ps_tex_code, &X.ps_tex));
    CHK(IDirect3DDevice9_CreatePixelShader(X.dev, ps_cube_code, &X.ps_cube));
    CHK(IDirect3DDevice9_CreateQuery(X.dev, D3DQUERYTYPE_OCCLUSION, &X.occ));
    return 1;
}

/* Row F's resources, when the device has vs 3.0 and vertex textures in
 * R32F; otherwise the row is left out and "getters 4" says why. Every
 * coordinate is a sum of powers of two, so the guest's x87 build and the
 * native SSE one make the same floats */
static void make_vtf(const D3DCAPS9 *caps)
{
    D3DLOCKED_RECT lr;
    int i, j;
    WORD *ix = X.vtf_i;
    X.vtf_step = "vs 3.0";
    if (caps->VertexShaderVersion < D3DVS_VERSION(3, 0)) { X.vtf_hr = D3DERR_NOTAVAILABLE; return; }
    X.vtf_step = "CheckDeviceFormat";
    X.vtf_hr = IDirect3D9_CheckDeviceFormat(X.d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, X.pp.BackBufferFormat,
                                            D3DUSAGE_QUERY_VERTEXTEXTURE, D3DRTYPE_TEXTURE, D3DFMT_R32F);
    if (FAILED(X.vtf_hr)) return;
    X.vtf_step = "the heightmap";
    if (FAILED(X.vtf_hr = IDirect3DDevice9_CreateTexture(X.dev, VTF_W, VTF_H, 1, 0, D3DFMT_R32F, D3DPOOL_MANAGED, &X.vtf_tex, NULL))
        || FAILED(X.vtf_hr = IDirect3DTexture9_LockRect(X.vtf_tex, 0, &lr, NULL, 0))) return;
    /* a triangle wave from 0 to 1 in eighths */
    for (j = 0; j < VTF_H; j++) for (i = 0; i < VTF_W; i++)
        ((float *)((char *)lr.pBits + j * lr.Pitch))[i] = (float)abs((i * 2 + j * 3) % 16 - 8) / 8.0f;
    IDirect3DTexture9_UnlockRect(X.vtf_tex, 0);
    for (j = 0; j < VTF_H; j++) for (i = 0; i < VTF_W; i++) {
        struct vtx_vtf *v = &X.vtf_v[j * VTF_W + i];
        v->x = (i - 7.5f) * 0.125f; v->y = -1.125f + j * 0.1875f; v->z = 0.0f;
        v->u = (i + 0.5f) / VTF_W; v->v = (j + 0.5f) / VTF_H;
    }
    for (j = 0; j < VTF_H - 1; j++) for (i = 0; i < VTF_W - 1; i++) {
        WORD a = (WORD)(j * VTF_W + i);
        *ix++ = a; *ix++ = a + VTF_W; *ix++ = a + 1;
        *ix++ = a + 1; *ix++ = a + VTF_W; *ix++ = a + VTF_W + 1;
    }
    X.vtf_step = "CreateVertexDeclaration";
    if (FAILED(X.vtf_hr = IDirect3DDevice9_CreateVertexDeclaration(X.dev, vtf_elems, &X.vtf_decl))) return;
    X.vtf_step = "CreatePixelShader";
    if (FAILED(X.vtf_hr = IDirect3DDevice9_CreatePixelShader(X.dev, ps3_color_code, &X.ps3))) return;
    X.vtf_step = "CreateVertexShader";
    X.vtf_hr = IDirect3DDevice9_CreateVertexShader(X.dev, vs3_vtf_code, &X.vs3);
}

/* Row G's resources, when the runtime lets D24X8 be a depth-stencil
 * texture; otherwise the row is left out and "getters 5" says why. The
 * pass that fills it needs a colour target of its size beside it */
static void make_shadow(void)
{
    X.shadow_step = "CheckDeviceFormat";
    X.shadow_hr = IDirect3D9_CheckDeviceFormat(X.d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, X.pp.BackBufferFormat,
                                               D3DUSAGE_DEPTHSTENCIL, D3DRTYPE_TEXTURE, D3DFMT_D24X8);
    if (FAILED(X.shadow_hr)) return;
    X.shadow_step = "the depth texture";
    if (FAILED(X.shadow_hr = IDirect3DDevice9_CreateTexture(X.dev, SHADOW_N, SHADOW_N, 1, D3DUSAGE_DEPTHSTENCIL, D3DFMT_D24X8,
                                                            D3DPOOL_DEFAULT, &X.shadow_tex, NULL))
        || FAILED(X.shadow_hr = IDirect3DTexture9_GetSurfaceLevel(X.shadow_tex, 0, &X.shadow_ds))) return;
    X.shadow_step = "the colour target";
    if (FAILED(X.shadow_hr = IDirect3DDevice9_CreateRenderTarget(X.dev, SHADOW_N, SHADOW_N, D3DFMT_X8R8G8B8, D3DMULTISAMPLE_NONE,
                                                                 0, FALSE, &X.shadow_rt, NULL))
        || FAILED(X.shadow_hr = IDirect3DDevice9_GetRenderTarget(X.dev, 0, &X.main_rt))
        || FAILED(X.shadow_hr = IDirect3DDevice9_GetDepthStencilSurface(X.dev, &X.main_ds))) return;
    X.shadow_step = "CreatePixelShader";
    X.shadow_hr = IDirect3DDevice9_CreatePixelShader(X.dev, ps2_shadow_code, &X.ps_shadow);
}

/* Row G's first pass, every frame: the depth texture cleared to 1, then a
 * square over its middle half whose depth runs from 0.25 at its left edge
 * to 0.75 at its right */
static void shadow_pass(void)
{
    struct vtx_rhw_c s[4];
    int i;
    for (i = 0; i < 4; i++) {
        s[i].x = i == 1 || i == 2 ? 47.5f : 15.5f; s[i].y = i >= 2 ? 47.5f : 15.5f;
        s[i].z = i == 1 || i == 2 ? 0.75f : 0.25f; s[i].rhw = 1.0f; s[i].color = 0xffffffff;
    }
    IDirect3DDevice9_SetRenderTarget(X.dev, 0, X.shadow_rt);
    IDirect3DDevice9_SetDepthStencilSurface(X.dev, X.shadow_ds);
    IDirect3DDevice9_Clear(X.dev, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff000000, 1.0f, 0);
    IDirect3DDevice9_BeginScene(X.dev);
    IDirect3DDevice9_SetVertexShader(X.dev, NULL);
    IDirect3DDevice9_SetPixelShader(X.dev, NULL);
    IDirect3DDevice9_SetTexture(X.dev, 0, NULL);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_ZENABLE, D3DZB_TRUE);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_ZWRITEENABLE, TRUE);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
    IDirect3DDevice9_SetFVF(X.dev, D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
    IDirect3DDevice9_DrawPrimitiveUP(X.dev, D3DPT_TRIANGLEFAN, 2, s, sizeof(s[0]));
    IDirect3DDevice9_EndScene(X.dev);
    IDirect3DDevice9_SetRenderTarget(X.dev, 0, X.main_rt);
    IDirect3DDevice9_SetDepthStencilSurface(X.dev, X.main_ds);
}

/* Row G's second pass, in the frame's scene: a 64x64 square at the left
 * edge (quad A's orbit reaches x 138) samples the depth texture texel for
 * pixel, point filtered, its reference depth running from 0 at the top to
 * 1 at the bottom, so the shadowed part of the middle square is a triangle */
static void shadow_draw(void)
{
    struct vtx_rhw_t4 q[4];
    int i;
    for (i = 0; i < 4; i++) {
        int r = i == 1 || i == 2, b = i >= 2;
        q[i].x = r ? 71.5f : 7.5f; q[i].y = b ? 175.5f : 111.5f; q[i].z = 0.5f; q[i].rhw = 1.0f;
        q[i].u = (float)r; q[i].v = (float)b; q[i].r = (float)b; q[i].q = 1.0f;
    }
    IDirect3DDevice9_SetVertexShader(X.dev, NULL);
    IDirect3DDevice9_SetPixelShader(X.dev, X.ps_shadow);
    IDirect3DDevice9_SetFVF(X.dev, FVF_RHW_T4);
    IDirect3DDevice9_SetTexture(X.dev, 0, (IDirect3DBaseTexture9 *)X.shadow_tex);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MINFILTER, D3DTEXF_POINT);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MAGFILTER, D3DTEXF_POINT);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MIPFILTER, D3DTEXF_NONE);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP);
    IDirect3DDevice9_DrawPrimitiveUP(X.dev, D3DPT_TRIANGLEFAN, 2, q, sizeof(q[0]));
    IDirect3DDevice9_SetTexture(X.dev, 0, NULL);
    IDirect3DDevice9_SetPixelShader(X.dev, NULL);
}

static int set_states(void)
{
    static const float tint[4] = { 1.0f, 0.9f, 0.8f, 1.0f };
    static const int ic[4] = { 3, 0, 0, 0 };
    static const BOOL bc[1] = { TRUE };
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_LIGHTING, FALSE);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_ZENABLE, D3DZB_TRUE);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MINFILTER, D3DTEXF_LINEAR);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MAGFILTER, D3DTEXF_LINEAR);
    IDirect3DDevice9_SetSamplerState(X.dev, 0, D3DSAMP_MIPFILTER, D3DTEXF_POINT);
    IDirect3DDevice9_SetSamplerState(X.dev, 1, D3DSAMP_MINFILTER, D3DTEXF_LINEAR);
    IDirect3DDevice9_SetSamplerState(X.dev, 1, D3DSAMP_MAGFILTER, D3DTEXF_LINEAR);
    IDirect3DDevice9_SetTextureStageState(X.dev, 0, D3DTSS_COLOROP, D3DTOP_MODULATE);
    IDirect3DDevice9_SetTextureStageState(X.dev, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
    IDirect3DDevice9_SetTextureStageState(X.dev, 0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
    IDirect3DDevice9_SetVertexShaderConstantI(X.dev, 0, ic, 1);
    IDirect3DDevice9_SetVertexShaderConstantB(X.dev, 0, bc, 1);
    /* the recorded block: everything quad A needs except the per-frame matrix */
    CHK(IDirect3DDevice9_BeginStateBlock(X.dev));
    IDirect3DDevice9_SetVertexDeclaration(X.dev, X.decl);
    IDirect3DDevice9_SetStreamSource(X.dev, 0, X.vb, 0, sizeof(struct vtx_decl));
    IDirect3DDevice9_SetIndices(X.dev, X.ib);
    IDirect3DDevice9_SetVertexShader(X.dev, X.vs);
    IDirect3DDevice9_SetPixelShader(X.dev, X.ps_tex);
    IDirect3DDevice9_SetTexture(X.dev, 0, (IDirect3DBaseTexture9 *)X.checker);
    IDirect3DDevice9_SetPixelShaderConstantF(X.dev, 0, tint, 1);
    CHK(IDirect3DDevice9_EndStateBlock(X.dev, &X.sb_quad_a));
    /* a block recorded and never applied: recording changes nothing on the
     * device, so the frame's baseline below must not come out wireframe */
    {
        IDirect3DBaseTexture9 *t = NULL;
        CHK(IDirect3DDevice9_BeginStateBlock(X.dev));
        IDirect3DDevice9_SetRenderState(X.dev, D3DRS_FILLMODE, D3DFILL_WIREFRAME);
        IDirect3DDevice9_SetTexture(X.dev, 2, (IDirect3DBaseTexture9 *)X.checker);
        CHK(IDirect3DDevice9_EndStateBlock(X.dev, &X.sb_wire));
        IDirect3DDevice9_GetRenderState(X.dev, D3DRS_FILLMODE, &X.fill_after_rec);
        IDirect3DDevice9_GetTexture(X.dev, 2, &t);
        X.stage2_after_rec = t != NULL;
        if (t) IDirect3DBaseTexture9_Release(t);
    }
    /* undo what the recording applied (nothing, natively: kept as it was written), then capture "everything" as the frame's baseline */
    IDirect3DDevice9_SetVertexShader(X.dev, NULL);
    IDirect3DDevice9_SetPixelShader(X.dev, NULL);
    IDirect3DDevice9_SetTexture(X.dev, 0, NULL);
    IDirect3DDevice9_SetVertexDeclaration(X.dev, NULL);
    IDirect3DDevice9_SetStreamSource(X.dev, 0, NULL, 0, 0);
    IDirect3DDevice9_SetIndices(X.dev, NULL);
    CHK(IDirect3DDevice9_CreateStateBlock(X.dev, D3DSBT_ALL, &X.sb_all));
    return 1;
}

static void set_matrix(const struct mat4 *world, const struct mat4 *view, const struct mat4 *proj)
{
    struct mat4 wv, wvp;
    float t[16];
    int i, j;
    m_mul(&wv, world, view);
    m_mul(&wvp, &wv, proj);
    for (i = 0; i < 4; i++) for (j = 0; j < 4; j++) t[i * 4 + j] = wvp.m[j][i];   /* column-major for m4x4 */
    IDirect3DDevice9_SetVertexShaderConstantF(X.dev, 0, t, 4);
    IDirect3DDevice9_SetTransform(X.dev, D3DTS_WORLD, (const D3DMATRIX *)world);
    IDirect3DDevice9_SetTransform(X.dev, D3DTS_VIEW, (const D3DMATRIX *)view);
    IDirect3DDevice9_SetTransform(X.dev, D3DTS_PROJECTION, (const D3DMATRIX *)proj);
}

static int render(void)
{
    struct mat4 world, view, proj, rot;
    float eye[3] = { 0.0f, 0.4f, -6.0f }, at[3] = { 0.0f, 0.4f, 0.0f };
    float plane[4] = { -1.0f, 0.0f, 0.0f, 2.8f };   /* keeps x <= 2.8: cuts the right quarter of quad D */
    struct vtx_pct q[4];
    WORD qi[6] = { 0, 2, 1, 0, 3, 2 };
    RECT sc = { 0, 0, G.o.w, G.o.h };
    DWORD pixels = 0;
    int i;

    m_perspective(&proj, 1.0f, (float)G.o.w / (float)G.o.h, 0.5f, 50.0f);
    m_lookat(&view, eye, at);
    m_rot_y(&rot, (float)G.frame * 0.01f);
    m_identity(&world);
    m_mul(&world, &rot, &world);

    if (X.ps_shadow) shadow_pass();
    IDirect3DDevice9_Clear(X.dev, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff101828, 1.0f, 0);
    {   /* 80 rects in one Clear: more than one record carries (64) */
        D3DRECT r[80];
        for (i = 0; i < 80; i++) { r[i].x1 = 40 + (i % 20) * 28; r[i].y1 = 12 + (i / 20) * 14; r[i].x2 = r[i].x1 + 20; r[i].y2 = r[i].y1 + 8; }
        IDirect3DDevice9_Clear(X.dev, 80, r, D3DCLEAR_TARGET, 0xff607080, 1.0f, 0);
    }
    IDirect3DDevice9_BeginScene(X.dev);
    IDirect3DStateBlock9_Apply(X.sb_all);
    IDirect3DDevice9_SetScissorRect(X.dev, &sc);
    set_matrix(&world, &view, &proj);

    /* quad A: recorded block + shaders */
    IDirect3DStateBlock9_Apply(X.sb_quad_a);
    IDirect3DDevice9_DrawIndexedPrimitive(X.dev, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2);
    /* quad B: cube map through ps_1_1 */
    IDirect3DDevice9_SetPixelShader(X.dev, X.ps_cube);
    IDirect3DDevice9_SetTexture(X.dev, 1, (IDirect3DBaseTexture9 *)X.cube);
    IDirect3DDevice9_DrawIndexedPrimitive(X.dev, D3DPT_TRIANGLELIST, 0, 4, 4, 6, 2);
    IDirect3DDevice9_SetTexture(X.dev, 1, NULL);

    /* fixed function from here */
    IDirect3DDevice9_SetVertexShader(X.dev, NULL);
    IDirect3DDevice9_SetPixelShader(X.dev, NULL);
    IDirect3DDevice9_SetFVF(X.dev, D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_TEX1);
    m_identity(&world);
    set_matrix(&world, &view, &proj);
    /* quad C (bottom left): the render-target texture filled through StretchRect, inside an occlusion query */
    for (i = 0; i < 4; i++) {
        q[i].x = -2.3f + (i == 1 || i == 2 ? 1.0f : -1.0f); q[i].y = -1.3f + (i >= 2 ? 1.0f : -1.0f); q[i].z = 0.0f;
        q[i].color = 0xffffffff; q[i].u = (i == 1 || i == 2) ? 1.0f : 0.0f; q[i].v = i >= 2 ? 0.0f : 1.0f;
    }
    IDirect3DDevice9_SetTexture(X.dev, 0, (IDirect3DBaseTexture9 *)X.rtt);
    IDirect3DQuery9_Issue(X.occ, D3DISSUE_BEGIN);
    IDirect3DDevice9_DrawPrimitiveUP(X.dev, D3DPT_TRIANGLEFAN, 2, q, sizeof(q[0]));
    IDirect3DQuery9_Issue(X.occ, D3DISSUE_END);
    /* quad D (bottom right): the DEFAULT texture patched by UpdateSurface, clipped by a plane, indexed UP */
    for (i = 0; i < 4; i++) { q[i].x += 4.6f; q[i].color = 0xffc0e0ff; }
    IDirect3DDevice9_SetTexture(X.dev, 0, (IDirect3DBaseTexture9 *)X.def_tex);
    IDirect3DDevice9_SetClipPlane(X.dev, 0, plane);
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_CLIPPLANEENABLE, 1);
    IDirect3DDevice9_DrawIndexedPrimitiveUP(X.dev, D3DPT_TRIANGLELIST, 0, 4, 2, qi, D3DFMT_INDEX16, q, sizeof(q[0]));
    IDirect3DDevice9_SetRenderState(X.dev, D3DRS_CLIPPLANEENABLE, 0);
    /* row E: E1 the texture UpdateTexture filled */
    IDirect3DDevice9_SetTexture(X.dev, 0, (IDirect3DBaseTexture9 *)X.upd_dst);
    quad_at(q, -1.0f, 0xffffffff);
    IDirect3DDevice9_DrawPrimitiveUP(X.dev, D3DPT_TRIANGLEFAN, 2, q, sizeof(q[0]));
    IDirect3DDevice9_SetTexture(X.dev, 0, NULL);
    {   /* E2: DrawIndexedPrimitiveUP at MinVertexIndex 4; vertices 0..3 are never named */
        struct vtx_pct e2[8];
        WORD ei[6] = { 4, 6, 5, 4, 7, 6 };
        quad_at(e2, 3.0f, 0xff0000ff);
        quad_at(e2 + 4, -0.5f, 0xffffff00);
        IDirect3DDevice9_DrawIndexedPrimitiveUP(X.dev, D3DPT_TRIANGLELIST, 4, 4, 2, ei, D3DFMT_INDEX16, e2, sizeof(e2[0]));
    }
    /* E3 at vertex 4, E4 at 0 and 8 of the buffer the locks filled */
    IDirect3DDevice9_SetStreamSource(X.dev, 0, X.vb2, 0, sizeof(struct vtx_pct));
    IDirect3DDevice9_DrawPrimitive(X.dev, D3DPT_TRIANGLEFAN, 4, 2);
    IDirect3DDevice9_DrawPrimitive(X.dev, D3DPT_TRIANGLEFAN, 0, 2);
    IDirect3DDevice9_DrawPrimitive(X.dev, D3DPT_TRIANGLEFAN, 8, 2);
    IDirect3DDevice9_SetStreamSource(X.dev, 0, NULL, 0, 0);
    /* row F: the heightmap strip between rows C-D and E, through the vertex
     * sampler (point, as the caps claim; sb_all resets its states each frame) */
    if (X.vs3) {
        IDirect3DDevice9_SetVertexDeclaration(X.dev, X.vtf_decl);
        IDirect3DDevice9_SetVertexShader(X.dev, X.vs3);
        IDirect3DDevice9_SetPixelShader(X.dev, X.ps3);
        IDirect3DDevice9_SetTexture(X.dev, D3DVERTEXTEXTURESAMPLER0, (IDirect3DBaseTexture9 *)X.vtf_tex);
        IDirect3DDevice9_SetSamplerState(X.dev, D3DVERTEXTEXTURESAMPLER0, D3DSAMP_MINFILTER, D3DTEXF_POINT);
        IDirect3DDevice9_SetSamplerState(X.dev, D3DVERTEXTEXTURESAMPLER0, D3DSAMP_MAGFILTER, D3DTEXF_POINT);
        IDirect3DDevice9_SetSamplerState(X.dev, D3DVERTEXTEXTURESAMPLER0, D3DSAMP_MIPFILTER, D3DTEXF_NONE);
        IDirect3DDevice9_SetSamplerState(X.dev, D3DVERTEXTEXTURESAMPLER0, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP);
        IDirect3DDevice9_SetSamplerState(X.dev, D3DVERTEXTEXTURESAMPLER0, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP);
        IDirect3DDevice9_DrawIndexedPrimitiveUP(X.dev, D3DPT_TRIANGLELIST, 0, VTF_W * VTF_H, (VTF_W - 1) * (VTF_H - 1) * 2,
                                                X.vtf_i, D3DFMT_INDEX16, X.vtf_v, sizeof(X.vtf_v[0]));
        IDirect3DDevice9_SetTexture(X.dev, D3DVERTEXTEXTURESAMPLER0, NULL);
        IDirect3DDevice9_SetVertexShader(X.dev, NULL);
        IDirect3DDevice9_SetPixelShader(X.dev, NULL);
    }
    /* row G: the depth texture the first pass filled, as a shadow map */
    if (X.ps_shadow) shadow_draw();
    IDirect3DDevice9_EndScene(X.dev);

    if (G.o.dump_frame >= 0 && (int)G.frame == G.o.dump_frame) {
        HRESULT hr;
        DWORD t0 = GetTickCount();
        /* Poll, but yield between polls. The query's End is executed by a
         * thread of the runtime, and a tight spin can starve it on a busy
         * machine: on a cold DXVK pipeline cache (16 compiler threads) the
         * native run spun 100000 times in 48 ms without the End ever being
         * reached, and reported the frame as 0 pixels. A deadline, not a
         * count of polls: 500 one-millisecond polls ran out on a loaded
         * Mac (2026-10-09), and a resolved query returns at once anyway. */
        while ((hr = IDirect3DQuery9_GetData(X.occ, &pixels, sizeof(pixels), D3DGETDATA_FLUSH)) == S_FALSE
               && GetTickCount() - t0 < 5000)
            Sleep(1);
        game_log("d3dfeat9: occlusion query at frame %u: %s, %lu pixels (quad C is 2 triangles at 640x480: expect ~13000)", G.frame, hr_str(hr), (unsigned long)pixels);
    }
    return 1;
}

static void dump_frame(void)
{
    IDirect3DSurface9 *bb = NULL, *sys = NULL;
    D3DSURFACE_DESC d;
    D3DLOCKED_RECT lr;
    if (FAILED(IDirect3DDevice9_GetBackBuffer(X.dev, 0, 0, D3DBACKBUFFER_TYPE_MONO, &bb))) return;
    IDirect3DSurface9_GetDesc(bb, &d);
    if (SUCCEEDED(IDirect3DDevice9_CreateOffscreenPlainSurface(X.dev, d.Width, d.Height, d.Format, D3DPOOL_SYSTEMMEM, &sys, NULL))
        && SUCCEEDED(IDirect3DDevice9_GetRenderTargetData(X.dev, bb, sys))
        && SUCCEEDED(IDirect3DSurface9_LockRect(sys, &lr, NULL, D3DLOCK_READONLY))) {
        int ok = bmp_write(G.o.dump_file, lr.pBits, lr.Pitch, d.Width, d.Height, d.Format == D3DFMT_R5G6B5);
        IDirect3DSurface9_UnlockRect(sys);
        game_log("d3dfeat9: frame %u -> %s (%s)", G.frame, G.o.dump_file, ok ? "written" : "write failed");
    } else {
        game_log("d3dfeat9: dump failed");
    }
    if (sys) IDirect3DSurface9_Release(sys);
    if (bb) IDirect3DSurface9_Release(bb);
}

int main(int argc, char **argv)
{
    HWND hwnd;
    HRESULT hr;
    D3DCAPS9 caps;
    D3DDISPLAYMODE mode;
    D3DADAPTER_IDENTIFIER9 id;
    float readback[4];
    int ic[4];
    BOOL bc[1];

    game_init(&G, argc, argv);
    game_log_open(LOG_NAME, argc, argv);
    hwnd = game_window(&G, "d3dfeat9");
    X.d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!X.d3d) { game_log("d3dfeat9: Direct3DCreate9 failed"); return 1; }
    IDirect3D9_GetAdapterIdentifier(X.d3d, D3DADAPTER_DEFAULT, 0, &id);
    IDirect3D9_GetDeviceCaps(X.d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, &caps);
    IDirect3D9_GetAdapterDisplayMode(X.d3d, D3DADAPTER_DEFAULT, &mode);
    game_log("d3dfeat9: adapter \"%s\" vs %lu.%lu ps %lu.%lu", id.Description,
             (unsigned long)D3DSHADER_VERSION_MAJOR(caps.VertexShaderVersion), (unsigned long)D3DSHADER_VERSION_MINOR(caps.VertexShaderVersion),
             (unsigned long)D3DSHADER_VERSION_MAJOR(caps.PixelShaderVersion), (unsigned long)D3DSHADER_VERSION_MINOR(caps.PixelShaderVersion));
    memset(&X.pp, 0, sizeof(X.pp));
    X.pp.BackBufferWidth = G.o.w; X.pp.BackBufferHeight = G.o.h;
    X.pp.BackBufferFormat = G.o.fullscreen ? D3DFMT_X8R8G8B8 : mode.Format;
    X.pp.BackBufferCount = 1; X.pp.SwapEffect = D3DSWAPEFFECT_DISCARD; X.pp.hDeviceWindow = hwnd; X.pp.Windowed = !G.o.fullscreen;
    X.pp.EnableAutoDepthStencil = TRUE; X.pp.AutoDepthStencilFormat = D3DFMT_D16;
    X.pp.PresentationInterval = G.o.novsync ? D3DPRESENT_INTERVAL_IMMEDIATE : D3DPRESENT_INTERVAL_ONE;
    hr = IDirect3D9_CreateDevice(X.d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, hwnd, D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_MULTITHREADED, &X.pp, &X.dev);
    if (FAILED(hr)) { game_log("d3dfeat9: CreateDevice failed %s", hr_str(hr)); return 1; }
    game_log("d3dfeat9: device %dx%d %s", G.o.w, G.o.h, G.o.fullscreen ? "fullscreen" : "windowed");
    if (!make_resources() || !set_states()) return 1;
    make_vtf(&caps);
    make_shadow();
    /* shadowed getters must return what was set */
    IDirect3DDevice9_GetVertexShaderConstantI(X.dev, 0, ic, 1);
    IDirect3DDevice9_GetVertexShaderConstantB(X.dev, 0, bc, 1);
    IDirect3DStateBlock9_Apply(X.sb_quad_a);
    IDirect3DDevice9_GetPixelShaderConstantF(X.dev, 0, readback, 1);
    game_log("d3dfeat9: getters: vs int c0 = %d, vs bool b0 = %d, ps float c0 = %.2f %.2f %.2f %.2f", ic[0], bc[0], readback[0], readback[1], readback[2], readback[3]);
    game_log("d3dfeat9: getters 2: after a recording fill mode %lu stage 2 %s; offscreen lock 0x%08lx reads %06lx; "
             "A16B16G16R16F readback 0x%08lx %02x%02x%02x%02x%02x%02x%02x%02x",
             (unsigned long)X.fill_after_rec, X.stage2_after_rec ? "bound" : "empty", (unsigned long)X.off_hr, (unsigned long)X.off_px,
             (unsigned long)X.rt16_hr, X.rt16[0], X.rt16[1], X.rt16[2], X.rt16[3], X.rt16[4], X.rt16[5], X.rt16[6], X.rt16[7]);
    game_log("d3dfeat9: getters 4: vs_3_0 vertex texture fetch from R32F: %s 0x%08lx, row F %s",
             X.vtf_step, (unsigned long)X.vtf_hr, X.vs3 ? "drawn" : "left out");
    game_log("d3dfeat9: getters 5: D24X8 depth texture as a shadow map: %s 0x%08lx, row G %s",
             X.shadow_step, (unsigned long)X.shadow_hr, X.ps_shadow ? "drawn" : "left out");
    /* Windows 9x fails a CreateThread with no thread id to fill in */
    DWORD loader_id;
    X.loader = CreateThread(NULL, 0, loader_main, NULL, 0, &loader_id);

    while (!G.quit && game_pump()) {
        float dt = game_step(&G);
        if (!render()) break;
        if (G.o.dump_frame >= 0 && (int)G.frame == G.o.dump_frame) dump_frame();
        if (FAILED(IDirect3DDevice9_Present(X.dev, NULL, NULL, NULL, NULL))) X.present_failed++;
        if (dt < 0) { game_log("d3dfeat9: %.1f fps, frame %u", G.fps, G.frame); }
        if (G.o.frames && (int)G.frame >= G.o.frames) break;
    }
    game_log("d3dfeat9: %u frames, %lu ms", G.frame, (unsigned long)(GetTickCount() - G.start_ms));
    X.loader_stop = 1;
    if (X.loader) { WaitForSingleObject(X.loader, INFINITE); CloseHandle(X.loader); }
    game_log("d3dfeat9: loader thread: %ld rounds beside the frames", (long)X.loader_rounds);
    game_log("d3dfeat9: getters 3: loader thread %s, %ld calls failed; %ld presents failed", X.loader ? "ran" : "did not start",
             (long)X.loader_failed, (long)X.present_failed);
    IDirect3DDevice9_Release(X.dev);
    IDirect3D9_Release(X.d3d);
    game_log("d3dfeat9: exit");
    return 0;
}
