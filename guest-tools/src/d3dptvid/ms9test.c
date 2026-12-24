/*
 * MS9TEST.EXE: multisampling through d3d9.dll on the driver's DX9 DDI
 * (doc 15 "Multisampling"), D3DMULTISAMPLE_NONMASKABLE's quality levels
 * above all: until PR #8 they made a surface with no multisampling, and
 * nothing noticed. MSAATEST is the DX8 one.
 *
 * It checks that D3DCAPS3 claims ALPHA_FULLSCREEN_FLIP_OR_DISCARD (without
 * it games choose COPY, which d3d9.dll refuses with multisampling), and that
 * NONMASKABLE has one level per sample count. Then, for no multisampling,
 * each sample count and each NONMASKABLE level: a full-screen device, a
 * slanted edge, the back buffer resolved (StretchRect) and read back. A
 * target of n samples gives a long edge n - 1 shades between black and
 * white, so the shades tell the count that was really made.
 *
 * XP's first multisampled device after a start reads back black (the
 * second is right; before PR #8 too, cause not known; Windows 98's is
 * right). So one is made first, logged and not judged.
 *
 * Log: C:\2KSBOX\MS9TEST.LOG, its last line "ms9test: n cases, m failed".
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windows.h>
#include <d3d9.h>
#include <stdio.h>
#include "../guestlog.h"

static FILE *lf;
#define LOG(...) do { printf(__VA_ARGS__); if (lf) { fprintf(lf, __VA_ARGS__); fflush(lf); } } while (0)
#define W 640
#define H 480

static int cases, failed;
static void verdict(const char *what, int ok) { cases++; if (!ok) failed++; LOG("%s: %s\n", ok ? "ok  " : "FAIL", what); }

/* shades between black and white along the edge; -1 with a reason logged */
static int run(IDirect3D9 *d3d, HWND w, int type, int quality)
{
    struct { float x, y, z, rhw; DWORD c; } v[3] = {
        { 20.0f, 20.0f, 0.5f, 1.0f, 0xffffffff }, { 600.0f, 20.0f, 0.5f, 1.0f, 0xffffffff }, { 20.0f, 460.0f, 0.5f, 1.0f, 0xffffffff } };
    D3DPRESENT_PARAMETERS pp;
    IDirect3DDevice9 *dev = NULL;
    IDirect3DSurface9 *bb = NULL, *rt = NULL, *sys = NULL;
    D3DLOCKED_RECT lr;
    unsigned char seen[256] = { 0 };
    int x, y, n = -1;
    HRESULT hr;

    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = W; pp.BackBufferHeight = H; pp.BackBufferFormat = D3DFMT_X8R8G8B8; pp.BackBufferCount = 1;
    pp.MultiSampleType = (D3DMULTISAMPLE_TYPE)type; pp.MultiSampleQuality = quality;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD; pp.hDeviceWindow = w;
    pp.EnableAutoDepthStencil = TRUE; pp.AutoDepthStencilFormat = D3DFMT_D24S8;
    hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, w, D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp, &dev);
    if (FAILED(hr)) { LOG("  type %d quality %d: CreateDevice 0x%08lx\n", type, quality, (unsigned long)hr); return -1; }
    IDirect3DDevice9_SetRenderState(dev, D3DRS_LIGHTING, FALSE);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff000000, 1.0f, 0);
    hr = IDirect3DDevice9_BeginScene(dev);
    if (FAILED(hr)) LOG("  BeginScene 0x%08lx\n", (unsigned long)hr);
    IDirect3DDevice9_SetFVF(dev, D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
    hr = IDirect3DDevice9_DrawPrimitiveUP(dev, D3DPT_TRIANGLELIST, 1, v, sizeof v[0]);
    if (FAILED(hr)) LOG("  DrawPrimitiveUP 0x%08lx\n", (unsigned long)hr);
    IDirect3DDevice9_EndScene(dev);
    hr = IDirect3DDevice9_GetBackBuffer(dev, 0, 0, D3DBACKBUFFER_TYPE_MONO, &bb);
    if (SUCCEEDED(hr)) hr = IDirect3DDevice9_CreateRenderTarget(dev, W, H, D3DFMT_X8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &rt, NULL);
    if (SUCCEEDED(hr)) hr = IDirect3DDevice9_StretchRect(dev, bb, NULL, rt, NULL, D3DTEXF_NONE);
    if (SUCCEEDED(hr)) hr = IDirect3DDevice9_CreateOffscreenPlainSurface(dev, W, H, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM, &sys, NULL);
    if (SUCCEEDED(hr)) hr = IDirect3DDevice9_GetRenderTargetData(dev, rt, sys);
    if (SUCCEEDED(hr)) hr = IDirect3DSurface9_LockRect(sys, &lr, NULL, D3DLOCK_READONLY);
    if (FAILED(hr)) LOG("  type %d quality %d: resolve / readback 0x%08lx\n", type, quality, (unsigned long)hr);
    else {
#define PX(xx, yy) ((((DWORD *)((BYTE *)lr.pBits + (yy) * lr.Pitch))[xx] >> 16) & 0xff)
        if (PX(40, 40) < 0xf0 || PX(620, 440) > 0x10) LOG("  type %d quality %d: not the scene: inside %02lx, outside %02lx, centre %02lx, cooperative 0x%08lx\n", type, quality, (unsigned long)PX(40, 40), (unsigned long)PX(620, 440), (unsigned long)PX(200, 150), (unsigned long)IDirect3DDevice9_TestCooperativeLevel(dev));
        else {
            for (y = 24; y < 456; y++) for (x = 24; x < W; x++) seen[PX(x, y)] = 1;
            for (n = 0, x = 1; x < 255; x++) n += seen[x];
        }
        IDirect3DSurface9_UnlockRect(sys);
    }
    hr = IDirect3DDevice9_Present(dev, NULL, NULL, NULL, NULL);
    LOG("  type %2d quality %d: %d shades on the edge, Present 0x%08lx\n", type, quality, n, (unsigned long)hr);
    if (sys) IDirect3DSurface9_Release(sys);
    if (rt) IDirect3DSurface9_Release(rt);
    if (bb) IDirect3DSurface9_Release(bb);
    IDirect3DDevice9_Release(dev);
    return n;
}

int main(void)
{
    IDirect3D9 *d3d;
    D3DCAPS9 c;
    HWND w;
    DWORD q, levels = 0;
    int t, i, counts[4], nc = 0, n;
    char name[96];

    lf = guest_log_open("MS9TEST.LOG", "w");
    w = CreateWindowA("STATIC", "ms9test", WS_POPUP | WS_VISIBLE, 0, 0, W, H, NULL, NULL, GetModuleHandleA(NULL), NULL);
    d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d) { LOG("ms9test: no Direct3D 9\n"); return 1; }
    IDirect3D9_GetDeviceCaps(d3d, 0, D3DDEVTYPE_HAL, &c);
    LOG("Caps3 0x%08lx\n", (unsigned long)c.Caps3);
    verdict("Caps3 claims ALPHA_FULLSCREEN_FLIP_OR_DISCARD", (c.Caps3 & 0x20) != 0);
    for (t = 1; t <= 16; t++) {
        HRESULT a = IDirect3D9_CheckDeviceMultiSampleType(d3d, 0, D3DDEVTYPE_HAL, D3DFMT_X8R8G8B8, FALSE, (D3DMULTISAMPLE_TYPE)t, &q);
        HRESULT b = IDirect3D9_CheckDeviceMultiSampleType(d3d, 0, D3DDEVTYPE_HAL, D3DFMT_D24S8, FALSE, (D3DMULTISAMPLE_TYPE)t, NULL);
        if (SUCCEEDED(a) || SUCCEEDED(b)) LOG("  type %2d: colour 0x%08lx levels %lu, D24S8 0x%08lx\n", t, (unsigned long)a, SUCCEEDED(a) ? q : 0, (unsigned long)b);
        if (FAILED(a)) continue;
        if (t == 1) levels = q; else if (nc < 4) counts[nc++] = t;
    }
    verdict("NONMASKABLE has a level per sample count", levels == (DWORD)nc);
    if (!nc) {
        LOG("ms9test: %d cases, %d failed (not offered: no multisample type)\n", cases, failed);
        IDirect3D9_Release(d3d);
        return 0;
    }
    n = run(d3d, w, counts[0], 0);
    LOG("the first multisampled device (not judged): %s\n", n < 0 ? "BLACK, the known fault" : "right");
    n = run(d3d, w, 0, 0);
    verdict("no multisampling: a hard edge", n == 0);
    for (i = 0; i < nc; i++) {
        n = run(d3d, w, counts[i], 0);
        sprintf(name, "%d samples: %d shades", counts[i], n);
        verdict(name, n > 0 && n <= counts[i] - 1 && n >= counts[i] / 2);
    }
    for (i = 0; i < (int)levels && i < nc; i++) {
        n = run(d3d, w, 1, i);
        sprintf(name, "NONMASKABLE level %d is %d samples: %d shades", i, counts[i], n);
        verdict(name, n > 0 && n <= counts[i] - 1 && n >= counts[i] / 2);
    }
    LOG("ms9test: %d cases, %d failed\n", cases, failed);
    IDirect3D9_Release(d3d);
    return failed != 0;
}
