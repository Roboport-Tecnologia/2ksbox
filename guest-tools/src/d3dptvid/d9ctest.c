/*
 * D9CTEST.EXE: the resources d3d9.dll creates on the driver, one line per
 * call with its HRESULT (track M16, step 5). Written for the cases Wine's
 * device.c and visual.c found failing on Win98 and passing on XP, so that
 * one short process shows them with the driver's log whole:
 *   textures of a non-power-of-two size, mipmapped, in every pool;
 *   cube textures of edge 3 and 4, volume textures (Wine's 2x4x8 of 4
 *   levels in system memory among them);
 *   a render target cleared and read back through GetRenderTargetData in
 *   A8R8G8B8, A16B16G16R16F and A32B32G32R32F (the first texel and the
 *   pitch, against the clear colour);
 *   a full-screen device at 640x480 (last, since it changes the mode).
 * `-readback` runs the readback part alone (the driver logs only the first
 * few dozen surfaces of a process). `-modechange` replays Wine's
 * test_wndproc's first case: a device window apart from the focus window,
 * a mode change under the full-screen device, focus to the desktop and
 * back (messages pumped, as the test's flush_events), Reset, then new
 * full-screen devices; `-modechange -nolock` with Win98's foreground lock
 * off first.
 * `-blits` checks pixels instead, each case read back (Crysis on XP,
 * 2026-12-21): StretchRect from a multisampled target, of a rectangle and
 * over a target the CPU wrote; a managed DXT1 cube and a managed DXT1
 * texture whose LOD leaves a small top level, 300 managed 1 MiB textures
 * drawn twice (more than the DirectDraw heap holds). It ends with "N failed".
 * `-alpha` checks that a full-screen A8R8G8B8 back buffer, plain and
 * multisampled, keeps its alpha in a StretchRect (Scarface, 2026-12-22).
 * Log: C:\2KSBOX\D9CTEST.LOG. Runs on XP too, where every line is the
 * answer to compare with.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <d3d9.h>
#include "../guestlog.h"

static FILE *out;

static void say(const char *fmt, ...)
{
    va_list ap;

    va_start(ap, fmt);
    vfprintf(out, fmt, ap);
    va_end(ap);
    fflush(out);
}

static LRESULT CALLBACK wndproc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

static const struct {
    D3DPOOL pool;
    const char *name;
} pools[] = {
    { D3DPOOL_DEFAULT, "DEFAULT" },
    { D3DPOOL_MANAGED, "MANAGED" },
    { D3DPOOL_SYSTEMMEM, "SYSTEMMEM" },
    { D3DPOOL_SCRATCH, "SCRATCH" },
};

/* A full-screen device of 640x480 on the focus window */
static HRESULT fullscreen2(IDirect3D9 *d3d, HWND focus, HWND wnd, IDirect3DDevice9 **dev);

static HRESULT fullscreen(IDirect3D9 *d3d, HWND wnd, IDirect3DDevice9 **dev)
{
    return fullscreen2(d3d, wnd, wnd, dev);
}

/* the same with a device window other than the focus window, as Wine's tests */
static HRESULT fullscreen2(IDirect3D9 *d3d, HWND focus, HWND wnd, IDirect3DDevice9 **dev)
{
    D3DPRESENT_PARAMETERS pp;

    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = 640;
    pp.BackBufferHeight = 480;
    pp.BackBufferFormat = D3DFMT_A8R8G8B8;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = wnd;
    pp.EnableAutoDepthStencil = TRUE;
    pp.AutoDepthStencilFormat = D3DFMT_D24S8;
    return IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, focus, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, dev);
}

/* Wine's flush_events: messages for 200 ms (d3d9 learns of activation
 * through the focus window's own) */
static void pump(void)
{
    DWORD end = GetTickCount() + 200;
    MSG msg;

    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static HRESULT reset640(IDirect3DDevice9 *dev, HWND wnd)
{
    D3DPRESENT_PARAMETERS pp;

    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = 640;
    pp.BackBufferHeight = 480;
    pp.BackBufferFormat = D3DFMT_A8R8G8B8;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = wnd;
    pp.EnableAutoDepthStencil = TRUE;
    pp.AutoDepthStencilFormat = D3DFMT_D24S8;
    return IDirect3DDevice9_Reset(dev, &pp);
}

/* Wine's test_wndproc in short: the mode changed under a full-screen
 * device, focus dropped, the device released; then full-screen devices
 * again (on Win98 every one after it failed DDERR_HWNDALREADYSET) */
static void modechange(IDirect3D9 *d3d, HWND wnd)
{
    IDirect3DDevice9 *dev = NULL;
    HWND devwnd;
    DEVMODEA dm;
    HRESULT hr;
    LONG ret;
    unsigned i;

    devwnd = CreateWindowA("D9CTEST", "D9CTEST device", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL,
                           NULL, NULL);
    hr = fullscreen2(d3d, wnd, devwnd, &dev);
    say("modechange: CreateDevice fullscreen, device window apart from the focus window: 0x%08lx\n", hr);
    if (FAILED(hr))
        return;
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    dm.dmPelsWidth = 1024;
    dm.dmPelsHeight = 768;
    pump();
    ret = ChangeDisplaySettingsA(&dm, CDS_FULLSCREEN);
    pump();
    say("modechange: ChangeDisplaySettings 1024x768: %ld\n", ret);
    say("modechange: TestCooperativeLevel: 0x%08lx\n", IDirect3DDevice9_TestCooperativeLevel(dev));
    SetForegroundWindow(GetDesktopWindow());
    pump();
    say("modechange: after focus loss: 0x%08lx\n", IDirect3DDevice9_TestCooperativeLevel(dev));
    /* the test's way back: minimize, restore, SetForegroundWindow twice */
    ShowWindow(wnd, SW_SHOWMINNOACTIVE);
    pump();
    ShowWindow(wnd, SW_RESTORE);
    SetForegroundWindow(wnd);
    pump();
    SetForegroundWindow(wnd);
    pump();
    say("modechange: foreground %s, after restore: 0x%08lx\n", GetForegroundWindow() == wnd ? "ours" : "not ours",
        IDirect3DDevice9_TestCooperativeLevel(dev));
    say("modechange: Reset: 0x%08lx\n", reset640(dev, devwnd));
    say("modechange: Release: %lu\n", IDirect3DDevice9_Release(dev));
    DestroyWindow(devwnd);
    dev = NULL;
    ret = ChangeDisplaySettingsA(NULL, 0);
    say("modechange: ChangeDisplaySettings back: %ld\n", ret);
    for (i = 0; i < 2; i++) {
        HWND w2 = CreateWindowA("D9CTEST", "D9CTEST 2", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL,
                                NULL, NULL, NULL);

        SetForegroundWindow(wnd);
        hr = fullscreen2(d3d, wnd, w2, &dev);
        say("modechange: CreateDevice fullscreen, another device window: 0x%08lx\n", hr);
        if (SUCCEEDED(hr)) {
            IDirect3DDevice9_Release(dev);
            dev = NULL;
        }
        /* Wine's test_wndproc makes a new focus window per case */
        SetForegroundWindow(w2);
        hr = fullscreen2(d3d, w2, w2, &dev);
        say("modechange: CreateDevice fullscreen, another focus window: 0x%08lx\n", hr);
        if (SUCCEEDED(hr)) {
            IDirect3DDevice9_Release(dev);
            dev = NULL;
        }
        DestroyWindow(w2);
        hr = fullscreen(d3d, wnd, &dev);
        say("modechange: CreateDevice fullscreen again: 0x%08lx\n", hr);
        if (SUCCEEDED(hr)) {
            IDirect3DDevice9_Release(dev);
            dev = NULL;
        }
    }
}

static void textures(IDirect3DDevice9 *dev)
{
    static const UINT sizes[] = { 10, 16 };
    IDirect3DTexture9 *t;
    IDirect3DCubeTexture9 *c;
    IDirect3DVolumeTexture9 *v;
    unsigned i, s, l;
    HRESULT hr;

    for (i = 0; i < 4; i++) {
        for (s = 0; s < 2; s++)
            for (l = 0; l <= 2; l++) {
                hr = IDirect3DDevice9_CreateTexture(dev, sizes[s], sizes[s], l, 0, D3DFMT_X8R8G8B8, pools[i].pool, &t,
                                                    NULL);
                say("CreateTexture %ux%u levels %u %s: 0x%08lx\n", sizes[s], sizes[s], l, pools[i].name, hr);
                if (SUCCEEDED(hr))
                    IDirect3DTexture9_Release(t);
            }
        for (s = 3; s <= 4; s++)
            for (l = 0; l <= 1; l++) {
                hr = IDirect3DDevice9_CreateCubeTexture(dev, s, l, 0, D3DFMT_X8R8G8B8, pools[i].pool, &c, NULL);
                say("CreateCubeTexture edge %u levels %u %s: 0x%08lx\n", s, l, pools[i].name, hr);
                if (SUCCEEDED(hr))
                    IDirect3DCubeTexture9_Release(c);
            }
        hr = IDirect3DDevice9_CreateVolumeTexture(dev, 2, 4, 8, 4, 0, D3DFMT_X8R8G8B8, pools[i].pool, &v, NULL);
        say("CreateVolumeTexture 2x4x8 levels 4 %s: 0x%08lx\n", pools[i].name, hr);
        if (SUCCEEDED(hr))
            IDirect3DVolumeTexture9_Release(v);
        hr = IDirect3DDevice9_CreateVolumeTexture(dev, 8, 8, 8, 1, 0, D3DFMT_X8R8G8B8, pools[i].pool, &v, NULL);
        say("CreateVolumeTexture 8x8x8 levels 1 %s: 0x%08lx\n", pools[i].name, hr);
        if (SUCCEEDED(hr))
            IDirect3DVolumeTexture9_Release(v);
        hr = IDirect3DDevice9_CreateVolumeTexture(dev, 8, 8, 8, 0, 0, D3DFMT_A8R8G8B8, pools[i].pool, &v, NULL);
        say("CreateVolumeTexture 8x8x8 A8R8G8B8 levels 0 %s: 0x%08lx\n", pools[i].name, hr);
        if (SUCCEEDED(hr))
            IDirect3DVolumeTexture9_Release(v);
    }
}

static void readback(IDirect3DDevice9 *dev, D3DFORMAT fmt, const char *name, unsigned bytes)
{
    IDirect3DSurface9 *rt = NULL, *sys = NULL, *old = NULL;
    D3DLOCKED_RECT lr;
    const unsigned char *p;
    HRESULT hr;
    unsigned i;

    hr = IDirect3DDevice9_CreateRenderTarget(dev, 64, 64, fmt, D3DMULTISAMPLE_NONE, 0, FALSE, &rt, NULL);
    say("CreateRenderTarget 64x64 %s: 0x%08lx\n", name, hr);
    if (FAILED(hr))
        return;
    hr = IDirect3DDevice9_CreateOffscreenPlainSurface(dev, 64, 64, fmt, D3DPOOL_SYSTEMMEM, &sys, NULL);
    say("CreateOffscreenPlainSurface 64x64 %s SYSTEMMEM: 0x%08lx\n", name, hr);
    if (FAILED(hr))
        goto done;
    IDirect3DDevice9_GetRenderTarget(dev, 0, &old);
    hr = IDirect3DDevice9_SetRenderTarget(dev, 0, rt);
    say("SetRenderTarget: 0x%08lx\n", hr);
    hr = IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0xff4080c0, 1.0f, 0);
    say("Clear 0xff4080c0: 0x%08lx\n", hr);
    hr = IDirect3DDevice9_GetRenderTargetData(dev, rt, sys);
    say("GetRenderTargetData: 0x%08lx\n", hr);
    hr = IDirect3DSurface9_LockRect(sys, &lr, NULL, D3DLOCK_READONLY);
    say("LockRect: 0x%08lx pitch %ld\n", hr, SUCCEEDED(hr) ? (long)lr.Pitch : 0L);
    if (SUCCEEDED(hr)) {
        p = lr.pBits;
        say("  texel (0,0):");
        for (i = 0; i < bytes; i++)
            say(" %02x", p[i]);
        p = (const unsigned char *)lr.pBits + 33 * lr.Pitch + 17 * bytes;
        say("\n  texel (17,33):");
        for (i = 0; i < bytes; i++)
            say(" %02x", p[i]);
        say("\n");
        IDirect3DSurface9_UnlockRect(sys);
    }
    if (old) {
        IDirect3DDevice9_SetRenderTarget(dev, 0, old);
        IDirect3DSurface9_Release(old);
    }
done:
    if (sys)
        IDirect3DSurface9_Release(sys);
    IDirect3DSurface9_Release(rt);
}

/* --- -blits --- */
static unsigned bad;
#define BT 64           /* the targets' edge */

/* texel (px, py) of a BT x BT A8R8G8B8 target, through system memory */
static DWORD texel(IDirect3DDevice9 *dev, IDirect3DSurface9 *rt, unsigned px, unsigned py)
{
    D3DSURFACE_DESC d;
    IDirect3DSurface9 *sys = NULL;
    D3DLOCKED_RECT lr;
    DWORD v = 0xdeadbeef;

    IDirect3DSurface9_GetDesc(rt, &d);
    if (FAILED(IDirect3DDevice9_CreateOffscreenPlainSurface(dev, d.Width, d.Height, d.Format, D3DPOOL_SYSTEMMEM, &sys, NULL)))
        return v;
    if (SUCCEEDED(IDirect3DDevice9_GetRenderTargetData(dev, rt, sys)) &&
        SUCCEEDED(IDirect3DSurface9_LockRect(sys, &lr, NULL, D3DLOCK_READONLY))) {
        v = ((const DWORD *)((const BYTE *)lr.pBits + py * lr.Pitch))[px];
        IDirect3DSurface9_UnlockRect(sys);
    }
    IDirect3DSurface9_Release(sys);
    return v;
}

/* within 8 of 255 on each colour channel (a DXT1 endpoint is 5:6:5) */
static void expect(const char *what, DWORD got, DWORD want)
{
    int i, ok = 1;

    for (i = 0; i < 24; i += 8) {
        int d = (int)((got >> i) & 255) - (int)((want >> i) & 255);
        if (d < -8 || d > 8) ok = 0;
    }
    if (!ok) bad++;
    say("%s %s: 0x%08lx, want 0x%08lx\n", ok ? "ok  " : "FAIL", what, got, want);
}

/* every block of a locked DXT1 level one colour */
static void dxt1_fill(const D3DLOCKED_RECT *lr, unsigned w, unsigned h, DWORD c)
{
    WORD k = (WORD)((((c >> 19) & 0x1f) << 11) | (((c >> 10) & 0x3f) << 5) | ((c >> 3) & 0x1f));
    unsigned bx, by;

    for (by = 0; by < (h + 3) / 4; by++)
        for (bx = 0; bx < (w + 3) / 4; bx++) {
            WORD *b = (WORD *)((BYTE *)lr->pBits + by * lr->Pitch) + bx * 4;
            b[0] = b[1] = k;
            b[2] = b[3] = 0;
        }
}

/* the whole target drawn with t sampled at (u, v, w) */
static void draw_with(IDirect3DDevice9 *dev, IDirect3DSurface9 *rt, IDirect3DBaseTexture9 *t, float u, float v, float w)
{
    struct { float x, y, z, rhw, u, v, w; } q[4];
    IDirect3DSurface9 *old = NULL;
    unsigned i;

    for (i = 0; i < 4; i++) {
        q[i].x = (i & 1) ? (float)BT : 0.0f;
        q[i].y = (i & 2) ? (float)BT : 0.0f;
        q[i].z = 0.5f;
        q[i].rhw = 1.0f;
        q[i].u = u;
        q[i].v = v;
        q[i].w = w;
    }
    IDirect3DDevice9_GetRenderTarget(dev, 0, &old);
    IDirect3DDevice9_SetRenderTarget(dev, 0, rt);
    IDirect3DDevice9_SetDepthStencilSurface(dev, NULL);
    IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0xff000000, 1.0f, 0);
    IDirect3DDevice9_BeginScene(dev);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_LIGHTING, FALSE);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
    IDirect3DDevice9_SetTexture(dev, 0, t);
    IDirect3DDevice9_SetFVF(dev, D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0));
    IDirect3DDevice9_DrawPrimitiveUP(dev, D3DPT_TRIANGLESTRIP, 2, q, sizeof q[0]);
    IDirect3DDevice9_SetTexture(dev, 0, NULL);
    IDirect3DDevice9_EndScene(dev);
    IDirect3DDevice9_SetRenderTarget(dev, 0, old);
    if (old) IDirect3DSurface9_Release(old);
}

static void clear_rt(IDirect3DDevice9 *dev, IDirect3DSurface9 *rt, DWORD c)
{
    IDirect3DSurface9 *old = NULL;

    IDirect3DDevice9_GetRenderTarget(dev, 0, &old);
    IDirect3DDevice9_SetDepthStencilSurface(dev, NULL);
    IDirect3DDevice9_SetRenderTarget(dev, 0, rt);
    IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, c, 1.0f, 0);
    IDirect3DDevice9_SetRenderTarget(dev, 0, old);
    if (old) IDirect3DSurface9_Release(old);
}

/* GDI on a target's DC, which the driver hears nothing of */
static void dc_fill(IDirect3DSurface9 *s, int x1, COLORREF c)
{
    RECT r = { 0, 0, x1, BT };
    HDC dc = NULL;
    HRESULT hr = IDirect3DSurface9_GetDC(s, &dc);

    if (SUCCEEDED(hr)) {
        HBRUSH br = CreateSolidBrush(c);
        FillRect(dc, &r, br);
        DeleteObject(br);
        GdiFlush();
        IDirect3DSurface9_ReleaseDC(s, dc);
    } else {
        bad++;
        say("FAIL GetDC: 0x%08lx\n", hr);
    }
}

/* what GDI drew before a blit is under it, what it drew after stays */
static void blit_and_gdi(IDirect3DDevice9 *dev)
{
    IDirect3DSurface9 *src = NULL, *dst = NULL;
    RECT half = { 0, 0, BT / 2, BT };

    IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_X8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &src, NULL);
    IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_X8R8G8B8, D3DMULTISAMPLE_NONE, 0, TRUE, &dst, NULL);
    if (!src || !dst) {
        bad++;
        say("FAIL no X8R8G8B8 targets\n");
    } else {
        clear_rt(dev, dst, 0xff0000ff);
        expect("before GDI", texel(dev, dst, 17, 33), 0xff0000ff);
        dc_fill(dst, BT, RGB(255, 0, 0));
        clear_rt(dev, src, 0xff20c020);
        IDirect3DDevice9_StretchRect(dev, src, NULL, dst, NULL, D3DTEXF_NONE);
        expect("a whole blit over GDI's pixels", texel(dev, dst, 17, 33), 0xff20c020);
        dc_fill(dst, BT, RGB(255, 0, 0));
        IDirect3DDevice9_StretchRect(dev, src, &half, dst, &half, D3DTEXF_NONE);
        expect("a half blit over GDI's pixels, inside", texel(dev, dst, 10, 33), 0xff20c020);
        expect("a half blit over GDI's pixels, outside", texel(dev, dst, 50, 33), 0xffff0000);
        IDirect3DDevice9_StretchRect(dev, src, NULL, dst, NULL, D3DTEXF_NONE);
        dc_fill(dst, BT / 2, RGB(255, 255, 0));
        expect("GDI over a blit, inside", texel(dev, dst, 10, 33), 0xffffff00);
        expect("GDI over a blit, outside", texel(dev, dst, 50, 33), 0xff20c020);
    }
    if (src) IDirect3DSurface9_Release(src);
    if (dst) IDirect3DSurface9_Release(dst);
}

static void blits(IDirect3DDevice9 *dev)
{
    static const DWORD col[6] = { 0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00, 0xff00ffff, 0xffff00ff };
    static const float dir[6][3] = { { 1, 0, 0 }, { -1, 0, 0 }, { 0, 1, 0 }, { 0, -1, 0 }, { 0, 0, 1 }, { 0, 0, -1 } };
    IDirect3DSurface9 *ms = NULL, *a = NULL, *b = NULL, *xrt = NULL;
    IDirect3DCubeTexture9 *cube = NULL;
    IDirect3DTexture9 *tex = NULL;
    D3DLOCKED_RECT lr;
    RECT half = { 0, 0, BT / 2, BT };
    HRESULT hr;
    unsigned f, l, e;
    char what[64];

    hr = IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_4_SAMPLES, 0, FALSE, &ms, NULL);
    say("CreateRenderTarget 4 samples: 0x%08lx\n", hr);
    hr = IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, TRUE, &a, NULL);
    say("CreateRenderTarget lockable: 0x%08lx\n", hr);
    hr = IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &b, NULL);
    if (!a || !b) {
        bad++;
        say("FAIL no render targets\n");
        goto done;
    }
    if (ms) {
        clear_rt(dev, a, 0xff102030);
        clear_rt(dev, ms, 0xff4080c0);
        hr = IDirect3DDevice9_StretchRect(dev, ms, NULL, a, NULL, D3DTEXF_NONE);
        if (FAILED(hr)) bad++;
        say("StretchRect 4 samples -> plain: 0x%08lx\n", hr);
        expect("multisampled target resolved", texel(dev, a, 17, 33), 0xff4080c0);
        /* the CPU writes the target, then a blit covers all of it */
        hr = IDirect3DSurface9_LockRect(a, &lr, NULL, 0);
        if (SUCCEEDED(hr)) {
            for (l = 0; l < BT; l++) memset((BYTE *)lr.pBits + l * lr.Pitch, 0xff, BT * 4);
            IDirect3DSurface9_UnlockRect(a);
        }
        clear_rt(dev, ms, 0xffc08040);
        IDirect3DDevice9_StretchRect(dev, ms, NULL, a, NULL, D3DTEXF_NONE);
        expect("resolved over a target the CPU wrote", texel(dev, a, 17, 33), 0xffc08040);
    }
    /* the back buffer (X8R8G8B8) into an A8R8G8B8 target */
    hr = IDirect3DDevice9_CreateRenderTarget(dev, BT, BT, D3DFMT_X8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &xrt, NULL);
    if (SUCCEEDED(hr)) {
        clear_rt(dev, xrt, 0xff30a060);
        clear_rt(dev, a, 0xff000000);
        hr = IDirect3DDevice9_StretchRect(dev, xrt, NULL, a, NULL, D3DTEXF_NONE);
        IDirect3DSurface9_Release(xrt);
    }
    say("StretchRect X8R8G8B8 -> A8R8G8B8: 0x%08lx\n", hr);
    expect("X8R8G8B8 into A8R8G8B8", texel(dev, a, 17, 33), 0xff30a060);
    clear_rt(dev, a, 0xff20c020);
    clear_rt(dev, b, 0xffc02020);
    hr = IDirect3DDevice9_StretchRect(dev, a, &half, b, &half, D3DTEXF_NONE);
    say("StretchRect of a half: 0x%08lx\n", hr);
    expect("rectangle, inside", texel(dev, b, 10, 33), 0xff20c020);
    expect("rectangle, outside", texel(dev, b, 50, 33), 0xffc02020);

    blit_and_gdi(dev);

    /* a managed DXT1 cube: whole, then its LOD at the 8-texel level (what
     * d3d9.dll copies comes from system-memory faces with no pixel format).
     * A colour per level: a copy refused leaves the memory of the cube
     * before, which must not look right */
    hr = IDirect3DDevice9_CreateCubeTexture(dev, 128, 0, 0, D3DFMT_DXT1, D3DPOOL_MANAGED, &cube, NULL);
    say("CreateCubeTexture 128 DXT1 MANAGED: 0x%08lx\n", hr);
    if (SUCCEEDED(hr)) {
        for (f = 0; f < 6; f++)
            for (l = 0, e = 128; l < IDirect3DCubeTexture9_GetLevelCount(cube); l++, e = e > 1 ? e / 2 : 1)
                if (SUCCEEDED(IDirect3DCubeTexture9_LockRect(cube, (D3DCUBEMAP_FACES)f, l, &lr, NULL, 0))) {
                    dxt1_fill(&lr, e, e, col[(f + l) % 6]);
                    IDirect3DCubeTexture9_UnlockRect(cube, (D3DCUBEMAP_FACES)f, l);
                }
        for (l = 0; l <= 4; l += 4) {
            IDirect3DCubeTexture9_SetLOD(cube, l);
            for (f = 0; f < 6; f++) {
                draw_with(dev, b, (IDirect3DBaseTexture9 *)cube, dir[f][0], dir[f][1], dir[f][2]);
                sprintf(what, "DXT1 cube, LOD %u, face %u", l, f);
                expect(what, texel(dev, b, 17, 33), col[(f + l) % 6]);
            }
        }
        IDirect3DCubeTexture9_Release(cube);
    } else
        bad++;

    /* UpdateSurface into each face of a default-pool cube, twice: the
     * first face has the cube's own handle, and a copy into it that is
     * refused leaves the memory of before (Wine's test_cube_wrap). A
     * source of its own for every copy: d3d9.dll reads it only when the
     * commands go, so one written again meanwhile gives its last colour */
    cube = NULL;
    hr = IDirect3DDevice9_CreateCubeTexture(dev, 16, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_DEFAULT, &cube, NULL);
    say("CreateCubeTexture 16 A8R8G8B8 DEFAULT: 0x%08lx\n", hr);
    if (SUCCEEDED(hr)) {
        IDirect3DSurface9 *src[2][6] = { { NULL } }, *fs;
        unsigned pass, x, y;

        for (pass = 0; pass < 2; pass++) {
            for (f = 0; f < 6; f++) {
                IDirect3DSurface9 *mem = NULL;

                if (FAILED(IDirect3DDevice9_CreateOffscreenPlainSurface(dev, 16, 16, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &mem, NULL))) {
                    bad++;
                    continue;
                }
                src[pass][f] = mem;
                if (SUCCEEDED(IDirect3DSurface9_LockRect(mem, &lr, NULL, 0))) {
                    for (y = 0; y < 16; y++)
                        for (x = 0; x < 16; x++)
                            ((DWORD *)((BYTE *)lr.pBits + y * lr.Pitch))[x] = col[(f + pass) % 6];
                    IDirect3DSurface9_UnlockRect(mem);
                }
                if (SUCCEEDED(IDirect3DCubeTexture9_GetCubeMapSurface(cube, (D3DCUBEMAP_FACES)f, 0, &fs))) {
                    IDirect3DDevice9_UpdateSurface(dev, mem, NULL, fs, NULL);
                    IDirect3DSurface9_Release(fs);
                }
            }
            for (f = 0; f < 6; f++) {
                draw_with(dev, b, (IDirect3DBaseTexture9 *)cube, dir[f][0], dir[f][1], dir[f][2]);
                sprintf(what, "UpdateSurface cube, pass %u, face %u", pass, f);
                expect(what, texel(dev, b, 17, 33), col[(f + pass) % 6]);
            }
        }
        for (pass = 0; pass < 2; pass++)
            for (f = 0; f < 6; f++)
                if (src[pass][f]) IDirect3DSurface9_Release(src[pass][f]);
        IDirect3DCubeTexture9_Release(cube);
    } else
        bad++;

    /* a managed DXT1 texture down to a level smaller than a block */
    hr = IDirect3DDevice9_CreateTexture(dev, 16, 128, 0, 0, D3DFMT_DXT1, D3DPOOL_MANAGED, &tex, NULL);
    say("CreateTexture 16x128 DXT1 MANAGED: 0x%08lx\n", hr);
    if (SUCCEEDED(hr)) {
        for (l = 0; l < IDirect3DTexture9_GetLevelCount(tex); l++)
            if (SUCCEEDED(IDirect3DTexture9_LockRect(tex, l, &lr, NULL, 0))) {
                dxt1_fill(&lr, 16 >> l ? 16 >> l : 1, 128 >> l, col[l % 6]);
                IDirect3DTexture9_UnlockRect(tex, l);
            }
        for (l = 0; l <= 6; l++) {
            IDirect3DTexture9_SetLOD(tex, l);
            draw_with(dev, b, (IDirect3DBaseTexture9 *)tex, 0.5f, 0.5f, 0.0f);
            sprintf(what, "DXT1 texture, LOD %u (%ux%u)", l, 16 >> l ? 16 >> l : 1, 128 >> l);
            expect(what, texel(dev, b, 17, 33), col[l % 6]);
        }
        IDirect3DTexture9_Release(tex);
        tex = NULL;
    } else
        bad++;

    /* a managed ATI2 texture (3Dc normal maps): its levels under 4x4 have no
     * room for a block in system memory and must still not be random: they
     * show the 4x4 level's, whose channels are the other way round. The
     * small ones first, before the memory could hold the right bytes */
    hr = IDirect3DDevice9_CreateTexture(dev, 64, 64, 0, 0, (D3DFORMAT)MAKEFOURCC('A', 'T', 'I', '2'), D3DPOOL_MANAGED, &tex, NULL);
    say("CreateTexture 64x64 ATI2 MANAGED: 0x%08lx\n", hr);
    if (SUCCEEDED(hr)) {
        DWORD top = 0;

        for (l = 0; l < IDirect3DTexture9_GetLevelCount(tex) && (64 >> l) >= 4; l++)
            if (SUCCEEDED(IDirect3DTexture9_LockRect(tex, l, &lr, NULL, 0))) {
                BYTE *p = (BYTE *)lr.pBits;
                for (e = 0; e < (64u >> l) * (64u >> l); e += 16) {
                    memset(p + e, 0, 16);
                    p[e] = p[e + 1] = (64 >> l) == 4 ? 0xc0 : 0x40;
                    p[e + 8] = p[e + 9] = (64 >> l) == 4 ? 0x40 : 0xc0;
                }
                IDirect3DTexture9_UnlockRect(tex, l);
            }
        for (f = 0; f <= 6; f++) {
            l = f ? 7 - f : 0;
            IDirect3DTexture9_SetLOD(tex, l);
            draw_with(dev, b, (IDirect3DBaseTexture9 *)tex, 0.5f, 0.5f, 0.0f);
            if (!l) {   /* which channel is where is the host's affair: level 0 says */
                top = texel(dev, b, 17, 33);
                if (((top >> 8) & 255) == ((top >> 16) & 255)) bad++;
                say("ATI2 texture, level 0: 0x%08lx\n", top);
                continue;
            }
            sprintf(what, "ATI2 texture, LOD %u (%ux%u)", l, 64 >> l, 64 >> l);
            expect(what, texel(dev, b, 17, 33),
                   l < 4 ? top : (top & 0xff0000ff) | ((top >> 8) & 0xff00) | ((top & 0xff00) << 8));
        }
        IDirect3DTexture9_Release(tex);
    }

    /* 300 managed textures of 1 MiB, more than the DirectDraw heap holds,
     * drawn twice over: each its own colour. What the video memory freed
     * between two rounds of d3d9.dll's resource manager is in the log */
    {
        static IDirect3DTexture9 *many[300];
        unsigned n, wrong = 0, round;

        for (n = 0; n < 300; n++) {
            if (FAILED(IDirect3DDevice9_CreateTexture(dev, 1024, 1024, 0, 0, D3DFMT_DXT5, D3DPOOL_MANAGED, &many[n], NULL)))
                break;
            for (l = 0; l < IDirect3DTexture9_GetLevelCount(many[n]); l++)
                if (SUCCEEDED(IDirect3DTexture9_LockRect(many[n], l, &lr, NULL, 0))) {
                    DWORD c = 0xff000000 | ((n * 40503u) & 0xf8f8f8);
                    WORD k = (WORD)((((c >> 19) & 0x1f) << 11) | (((c >> 10) & 0x3f) << 5) | ((c >> 3) & 0x1f));
                    unsigned i, blocks = 256u >> l ? 256u >> l : 1;

                    for (i = 0; i < blocks * blocks; i++) {
                        WORD *w = (WORD *)lr.pBits + i * 8;
                        w[0] = 0xffff;
                        w[1] = w[2] = w[3] = 0;
                        w[4] = w[5] = k;
                        w[6] = w[7] = 0;
                    }
                    IDirect3DTexture9_UnlockRect(many[n], l);
                }
        }
        say("%u managed textures, %lu MiB free before drawing\n", n, (unsigned long)(IDirect3DDevice9_GetAvailableTextureMem(dev) >> 20));
        for (round = 0; round < 2; round++) {
            DWORD t0 = GetTickCount();
            for (f = 0; f < n; f++) {
                draw_with(dev, b, (IDirect3DBaseTexture9 *)many[f], 0.5f, 0.5f, 0.0f);
                {
                    DWORD g = texel(dev, b, 17, 33), c = (f * 40503u) & 0xf8f8f8;
                    int i;
                    for (i = 0; i < 24; i += 8) {
                        int d = (int)((g >> i) & 255) - (int)((c >> i) & 255);
                        if (d < -8 || d > 8) { wrong++; break; }
                    }
                }
            }
            say("round %u: %lu ms, %lu MiB free\n", round + 1, GetTickCount() - t0, (unsigned long)(IDirect3DDevice9_GetAvailableTextureMem(dev) >> 20));
        }
        if (n != 300 || wrong) bad++;
        say("%s 300 managed textures of their own colour: %u made, %u wrong\n", n != 300 || wrong ? "FAIL" : "ok  ", n, wrong);
        while (n) IDirect3DTexture9_Release(many[--n]);
    }
done:
    if (ms) IDirect3DSurface9_Release(ms);
    if (a) IDirect3DSurface9_Release(a);
    if (b) IDirect3DSurface9_Release(b);
}

/* A full-screen back buffer with an alpha channel keeps it: Scarface
 * marks its characters there, copies the screen and darkens a shadow by
 * the copy's alpha. The X8R8G8B8 lines are for the record */
static void back_alpha(IDirect3D9 *d3d, HWND wnd)
{
    static const D3DMULTISAMPLE_TYPE ms[] = { D3DMULTISAMPLE_NONE, D3DMULTISAMPLE_4_SAMPLES };
    unsigned i;

    for (i = 0; i < 4; i++) {
        D3DPRESENT_PARAMETERS pp;
        IDirect3DDevice9 *dev = NULL;
        IDirect3DSurface9 *bb = NULL, *copy = NULL;
        D3DSURFACE_DESC desc;
        char what[80];
        unsigned frame;
        DWORD got;
        HRESULT hr;

        memset(&pp, 0, sizeof pp);
        pp.BackBufferWidth = 640;
        pp.BackBufferHeight = 480;
        pp.BackBufferFormat = i < 2 ? D3DFMT_A8R8G8B8 : D3DFMT_X8R8G8B8;
        pp.MultiSampleType = ms[i & 1];
        pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
        pp.hDeviceWindow = wnd;
        hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, wnd, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev);
        sprintf(what, "%s back buffer, %u samples", i < 2 ? "A8R8G8B8" : "X8R8G8B8", (unsigned)ms[i & 1]);
        if (FAILED(hr)) {
            bad++;
            say("FAIL %s: CreateDevice 0x%08lx\n", what, hr);
            continue;
        }
        hr = IDirect3DDevice9_CreateRenderTarget(dev, 640, 480, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &copy,
                                                 NULL);
        if (FAILED(hr)) {                               /* nothing was tested: not a pass */
            bad++;
            say("FAIL %s: CreateRenderTarget 0x%08lx\n", what, hr);
        }
        for (frame = 0; frame < 2 && copy; frame++) {   /* both buffers of the chain */
            hr = IDirect3DDevice9_GetBackBuffer(dev, 0, 0, D3DBACKBUFFER_TYPE_MONO, &bb);
            if (FAILED(hr)) {
                bad++;
                say("FAIL %s: GetBackBuffer 0x%08lx\n", what, hr);
                break;
            }
            IDirect3DSurface9_GetDesc(bb, &desc);
            clear_rt(dev, bb, 0x40203040);
            hr = IDirect3DDevice9_StretchRect(dev, bb, NULL, copy, NULL, D3DTEXF_NONE);
            got = FAILED(hr) ? 0 : texel(dev, copy, 17, 33);
            if (i < 2 && got != 0x40203040) bad++;
            say("%s %s: the copy reads 0x%08lx\n", i >= 2 ? "    " : got != 0x40203040 ? "FAIL" : "ok  ", what, got);
            if (desc.Format != pp.BackBufferFormat)
                say("     its format is %u\n", (unsigned)desc.Format);
            IDirect3DSurface9_Release(bb);
            IDirect3DDevice9_Present(dev, NULL, NULL, NULL, NULL);
        }
        if (copy) IDirect3DSurface9_Release(copy);
        IDirect3DDevice9_Release(dev);
    }
}

/* A game that ends with its queries alive: full screen in a mode that is
 * not the desktop's, 200 occlusion queries counted, then out with nothing
 * released. 0 when the count came, 2 when it never did (a game loops on
 * that for good), 1 for anything else */
static int query_child(IDirect3D9 *d3d, HWND wnd)
{
    D3DPRESENT_PARAMETERS pp;
    IDirect3DDevice9 *dev = NULL;
    static IDirect3DQuery9 *q[200];         /* more than the 128 the driver had room for */
    DWORD count, t;
    HRESULT hr;
    unsigned i;

    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = 640;
    pp.BackBufferHeight = 480;
    pp.BackBufferFormat = D3DFMT_X8R8G8B8;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = wnd;
    if (FAILED(IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, wnd, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev)))
        return 1;
    for (i = 0; i < 200; i++) {
        if (FAILED(IDirect3DDevice9_CreateQuery(dev, D3DQUERYTYPE_OCCLUSION, &q[i])))
            return 1;
        IDirect3DQuery9_Issue(q[i], D3DISSUE_BEGIN);
        IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0xff203040, 1.0f, 0);
        IDirect3DQuery9_Issue(q[i], D3DISSUE_END);
        t = GetTickCount();
        while ((hr = IDirect3DQuery9_GetData(q[i], &count, sizeof count, D3DGETDATA_FLUSH)) == S_FALSE)
            if (GetTickCount() - t > 3000)
                return 2;
        if (hr != S_OK)
            return 1;
    }
    IDirect3DDevice9_Present(dev, NULL, NULL, NULL, NULL);
    return 0;
}

/* that game three times over: each run must get its counts */
static void queries(const char *self)
{
    char cmd[MAX_PATH + 32];
    unsigned i;

    for (i = 1; i <= 3; i++) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        DWORD code = 99;

        memset(&si, 0, sizeof si);
        si.cb = sizeof si;
        sprintf(cmd, "\"%s\" -query-child", self);
        if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0)
                TerminateProcess(pi.hProcess, 98);
            WaitForSingleObject(pi.hProcess, 5000);
            GetExitCodeProcess(pi.hProcess, &code);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        if (code) bad++;
        say("%s run %u: %s (%lu)\n", code ? "FAIL" : "ok  ", i,
            code == 0 ? "every query answered" : code == 2 ? "a query never answered" : "it could not run", code);
    }
}

int main(int argc, char **argv)
{
    IDirect3D9 *(WINAPI *create)(UINT);
    D3DPRESENT_PARAMETERS pp;
    IDirect3DDevice9 *dev = NULL;
    WNDCLASSA wc = { 0 };
    HMODULE lib;
    HRESULT hr;
    HWND wnd;
    IDirect3D9 *d3d;
    unsigned i;

    if (argc >= 2 && !strcmp(argv[1], "-query-child"))
        out = stdout;                       /* the log is the parent's */
    else
        out = guest_log_open("D9CTEST.LOG", "w");
    if (!out)
        out = stdout;
    if (argc >= 2 && !strcmp(argv[1], "-query")) {
        char self[MAX_PATH] = "";

        GetModuleFileNameA(NULL, self, sizeof self - 1);
        queries(self);
        say("D9CTEST: query, %u failed\n", bad);
        return bad != 0;
    }
    lib = LoadLibraryA("d3d9.dll");
    create = lib ? (void *)GetProcAddress(lib, "Direct3DCreate9") : NULL;
    d3d = create ? create(D3D_SDK_VERSION) : NULL;
    if (!d3d) {
        say("D9CTEST: no Direct3D 9\n");
        return 1;
    }
    wc.lpfnWndProc = wndproc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "D9CTEST";
    RegisterClassA(&wc);
    wnd = CreateWindowA("D9CTEST", "D9CTEST", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL, NULL,
                        NULL);

    if (argc >= 3 && !strcmp(argv[2], "-nolock")) {
        /* Win98's foreground lock off, as for a user at the machine */
        BOOL r = SystemParametersInfoA(0x2001 /* SPI_SETFOREGROUNDLOCKTIMEOUT */, 0, (PVOID)0, SPIF_SENDCHANGE);
        say("foreground lock timeout 0: %s\n", r ? "set" : "refused");
    }
    if (argc >= 2 && !strcmp(argv[1], "-modechange")) {
        modechange(d3d, wnd);
        IDirect3D9_Release(d3d);
        DestroyWindow(wnd);
        say("D9CTEST: done\n");
        return 0;
    }
    if (argc >= 2 && !strcmp(argv[1], "-query-child"))
        ExitProcess(query_child(d3d, wnd)); /* nothing released, on purpose */
    if (argc >= 2 && !strcmp(argv[1], "-alpha")) {
        back_alpha(d3d, wnd);
        IDirect3D9_Release(d3d);
        DestroyWindow(wnd);
        say("D9CTEST: alpha, %u failed\n", bad);
        return bad != 0;
    }
    memset(&pp, 0, sizeof pp);
    pp.BackBufferWidth = 640;
    pp.BackBufferHeight = 480;
    pp.BackBufferFormat = D3DFMT_A8R8G8B8;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = wnd;
    pp.Windowed = TRUE;
    pp.EnableAutoDepthStencil = TRUE;
    pp.AutoDepthStencilFormat = D3DFMT_D24S8;
    if (argc >= 2 && !strcmp(argv[1], "-blits"))    /* multisampling is offered full screen only */
        pp.Windowed = FALSE;
    hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, wnd, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev);
    say("CreateDevice %s: 0x%08lx\n", pp.Windowed ? "windowed" : "full screen", hr);
    if (argc >= 2 && !strcmp(argv[1], "-blits")) {
        if (SUCCEEDED(hr)) {
            blits(dev);
            IDirect3DDevice9_Release(dev);
        } else
            bad++;
        IDirect3D9_Release(d3d);
        DestroyWindow(wnd);
        say("D9CTEST: blits, %u failed\n", bad);
        return bad != 0;
    }
    if (SUCCEEDED(hr)) {
        if (argc < 2 || strcmp(argv[1], "-readback"))
            textures(dev);
        readback(dev, D3DFMT_A8R8G8B8, "A8R8G8B8", 4);
        readback(dev, D3DFMT_A16B16G16R16F, "A16B16G16R16F", 8);
        readback(dev, D3DFMT_A32B32G32R32F, "A32B32G32R32F", 16);
        IDirect3DDevice9_Release(dev);
        dev = NULL;
    }

    for (i = 0; i < 3 && (argc < 2 || strcmp(argv[1], "-readback")); i++) {
        memset(&pp, 0, sizeof pp);
        pp.BackBufferWidth = 640;
        pp.BackBufferHeight = 480;
        pp.BackBufferFormat = i == 1 ? D3DFMT_X8R8G8B8 : D3DFMT_A8R8G8B8;
        pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
        pp.hDeviceWindow = wnd;
        pp.Windowed = FALSE;
        pp.EnableAutoDepthStencil = i != 2;
        pp.AutoDepthStencilFormat = D3DFMT_D24S8;
        hr = IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, wnd, D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp, &dev);
        say("CreateDevice fullscreen 640x480 %s %s: 0x%08lx\n", i == 1 ? "X8R8G8B8" : "A8R8G8B8",
            i == 2 ? "no depth" : "D24S8", hr);
        if (SUCCEEDED(hr)) {
            IDirect3DDevice9_Release(dev);
            dev = NULL;
        }
    }
    IDirect3D9_Release(d3d);
    DestroyWindow(wnd);
    say("D9CTEST: done\n");
    return 0;
}
