/*
 * ovltest.c: the d3dpt-vga adapter's video overlay through DirectDraw
 * (d3dpt/d3dpt_ovl.h, CAP_OVERLAY), as a video player of the era uses it.
 *
 *   OVLTEST.EXE [seconds] [-uyvy] [-key]
 *
 * Prints the overlay caps DirectDraw reports, creates a 320x240 YUY2
 * (UYVY with -uyvy) overlay in video memory, fills it with four vertical
 * bars (red, green, blue, white), and shows it 1:1 at (64,64) and then
 * stretched 2x at (64,64) over the desktop, each for `seconds` (5 by
 * default), so a screendump on the host can check the colours: the
 * overlay is mixed at scan-out and never reaches VRAM, so nothing in the
 * guest can read it back. Then a flip chain of two YUY2 buffers (the
 * second all grey) is flipped and shown. With -key the primary gets a
 * destination colour key: the left half of the destination is painted
 * that colour first, and the overlay must show there only.
 *
 * The Godfather (EA, 2006) plays its FMVs this way and refuses to start
 * them without an overlay; "overlay ok" is the line that says this
 * driver gives one. Everything also goes to C:\2KSBOX\OVLTEST.LOG.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../guestlog.h"

static FILE *logf;
static void logp(const char *fmt, ...)
{
    va_list ap;
    char buf[512];
    va_start(ap, fmt);
    vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    fputs(buf, stdout);
    fflush(stdout);
    if (logf) {
        fputs(buf, logf);
        fflush(logf);
    }
}

/* BT.601 limited range: the bars' Y U V */
static const unsigned char bars[4][3] = {
    { 81, 90, 240 },        /* red */
    { 145, 54, 34 },        /* green */
    { 41, 240, 110 },       /* blue */
    { 235, 128, 128 },      /* white */
};

static void fill(IDirectDrawSurface7 *s, int uyvy, int grey)
{
    DDSURFACEDESC2 sd;
    unsigned x, y;
    HRESULT hr;

    memset(&sd, 0, sizeof(sd));
    sd.dwSize = sizeof(sd);
    hr = s->lpVtbl->Lock(s, NULL, &sd, DDLOCK_WAIT | DDLOCK_WRITEONLY, NULL);
    if (FAILED(hr)) {
        logp("overlay Lock %08lx  FAIL\n", hr);
        return;
    }
    for (y = 0; y < sd.dwHeight; y++) {
        unsigned char *row = (unsigned char *)sd.lpSurface + y * sd.lPitch;
        for (x = 0; x < sd.dwWidth; x += 2) {
            const unsigned char *c = bars[(x * 4) / sd.dwWidth];
            unsigned char Y = grey ? 126 : c[0], U = grey ? 128 : c[1], V = grey ? 128 : c[2];
            unsigned char *m = row + x * 2;
            if (uyvy) {
                m[0] = U; m[1] = Y; m[2] = V; m[3] = Y;
            } else {
                m[0] = Y; m[1] = U; m[2] = Y; m[3] = V;
            }
        }
    }
    s->lpVtbl->Unlock(s, NULL);
}

static IDirectDrawSurface7 *make_overlay(IDirectDraw7 *dd, int uyvy, int chain)
{
    IDirectDrawSurface7 *s = NULL;
    DDSURFACEDESC2 sd;
    HRESULT hr;

    memset(&sd, 0, sizeof(sd));
    sd.dwSize = sizeof(sd);
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.ddsCaps.dwCaps = DDSCAPS_OVERLAY | DDSCAPS_VIDEOMEMORY;
    if (chain) {
        sd.dwFlags |= DDSD_BACKBUFFERCOUNT;
        sd.ddsCaps.dwCaps |= DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        sd.dwBackBufferCount = 1;
    }
    sd.dwWidth = 320;
    sd.dwHeight = 240;
    sd.ddpfPixelFormat.dwSize = sizeof(DDPIXELFORMAT);
    sd.ddpfPixelFormat.dwFlags = DDPF_FOURCC;
    sd.ddpfPixelFormat.dwFourCC = uyvy ? MAKEFOURCC('U', 'Y', 'V', 'Y') : MAKEFOURCC('Y', 'U', 'Y', '2');
    hr = dd->lpVtbl->CreateSurface(dd, &sd, &s, NULL);
    logp("CreateSurface %s overlay%s: %08lx  %s\n", uyvy ? "UYVY" : "YUY2",
         chain ? " flip chain" : "", hr, SUCCEEDED(hr) ? "ok" : "FAIL");
    if (SUCCEEDED(hr)) {
        memset(&sd, 0, sizeof(sd));
        sd.dwSize = sizeof(sd);
        s->lpVtbl->GetSurfaceDesc(s, &sd);
        logp("  %lux%lu pitch %ld, caps %08lx (%s memory)\n", sd.dwWidth, sd.dwHeight, sd.lPitch,
             sd.ddsCaps.dwCaps, (sd.ddsCaps.dwCaps & DDSCAPS_VIDEOMEMORY) ? "video" : "system");
    }
    return SUCCEEDED(hr) ? s : NULL;
}

static int show(IDirectDrawSurface7 *ovl, IDirectDrawSurface7 *prim, RECT *dst, DWORD flags,
                DDOVERLAYFX *fx, const char *what, unsigned seconds)
{
    HRESULT hr = ovl->lpVtbl->UpdateOverlay(ovl, NULL, prim, dst, DDOVER_SHOW | flags, fx);

    logp("UpdateOverlay %s -> %ld,%ld-%ld,%ld: %08lx  %s\n", what, dst->left, dst->top,
         dst->right, dst->bottom, hr, SUCCEEDED(hr) ? "ok" : "FAIL");
    if (SUCCEEDED(hr)) {
        logp("shown: %s (screendump now)\n", what);
        Sleep(seconds * 1000);
    }
    return SUCCEEDED(hr);
}

int main(int argc, char **argv)
{
    IDirectDraw7 *dd = NULL;
    IDirectDrawSurface7 *prim = NULL, *ovl = NULL, *chain = NULL, *back = NULL;
    DDSURFACEDESC2 sd;
    DDCAPS hal, hel;
    DDSCAPS2 bc;
    DDOVERLAYFX fx;
    RECT dst;
    HRESULT hr;
    unsigned seconds = 5;
    int uyvy = 0, key = 0, ok = 1, i;

    for (i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "-uyvy")) uyvy = 1;
        else if (!strcmp(argv[i], "-key")) key = 1;
        else seconds = (unsigned)atoi(argv[i]);
    }
    logf = guest_log_open("OVLTEST.LOG", "w");
    logp("OVLTEST: the adapter's video overlay through DirectDraw\n");

    hr = DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    if (FAILED(hr)) {
        logp("DirectDrawCreateEx %08lx  FAIL\n", hr);
        return 1;
    }
    memset(&hal, 0, sizeof(hal)); hal.dwSize = sizeof(hal);
    memset(&hel, 0, sizeof(hel)); hel.dwSize = sizeof(hel);
    dd->lpVtbl->GetCaps(dd, &hal, &hel);
    logp("HAL caps %08lx caps2 %08lx ckey %08lx fx %08lx, %lu overlay(s), stretch %lu..%lu, %lu FOURCC\n",
         hal.dwCaps, hal.dwCaps2, hal.dwCKeyCaps, hal.dwFXCaps, hal.dwMaxVisibleOverlays,
         hal.dwMinOverlayStretch, hal.dwMaxOverlayStretch, hal.dwNumFourCCCodes);
    logp("overlay caps: OVERLAY %s, OVERLAYFOURCC %s, OVERLAYSTRETCH %s, DESTOVERLAY key %s, NOHARDWARE %s\n",
         (hal.dwCaps & DDCAPS_OVERLAY) ? "yes" : "no", (hal.dwCaps & DDCAPS_OVERLAYFOURCC) ? "yes" : "no",
         (hal.dwCaps & DDCAPS_OVERLAYSTRETCH) ? "yes" : "no",
         (hal.dwCKeyCaps & DDCKEYCAPS_DESTOVERLAY) ? "yes" : "no",
         (hal.dwCaps & DDCAPS_NOHARDWARE) ? "YES" : "no");
    if (!(hal.dwCaps & DDCAPS_OVERLAY)) {
        logp("no overlay  FAIL\n");
        return 1;
    }
    hr = dd->lpVtbl->SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);
    memset(&sd, 0, sizeof(sd));
    sd.dwSize = sizeof(sd);
    sd.dwFlags = DDSD_CAPS;
    sd.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    hr = dd->lpVtbl->CreateSurface(dd, &sd, &prim, NULL);
    if (FAILED(hr)) {
        logp("primary %08lx  FAIL\n", hr);
        return 1;
    }

    ovl = make_overlay(dd, uyvy, 0);
    if (!ovl) {
        return 1;
    }
    fill(ovl, uyvy, 0);
    memset(&fx, 0, sizeof(fx));
    fx.dwSize = sizeof(fx);
    if (key) {
        /* the left half of the destination in the key's colour: an
         * odd value no desktop pixel is likely to hold */
        DDBLTFX bfx;
        RECT half = { 64, 64, 224, 304 };
        DDPIXELFORMAT pf;
        memset(&pf, 0, sizeof(pf)); pf.dwSize = sizeof(pf);
        prim->lpVtbl->GetPixelFormat(prim, &pf);
        memset(&bfx, 0, sizeof(bfx)); bfx.dwSize = sizeof(bfx);
        bfx.dwFillColor = pf.dwRGBBitCount == 8 ? 5 : pf.dwRGBBitCount == 16 ? 0x0821 : 0x010203;
        hr = prim->lpVtbl->Blt(prim, &half, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &bfx);
        logp("key colour %08lx into the left half: %08lx\n", bfx.dwFillColor, hr);
        fx.dckDestColorkey.dwColorSpaceLowValue = fx.dckDestColorkey.dwColorSpaceHighValue = bfx.dwFillColor;
    }
    SetRect(&dst, 64, 64, 64 + 320, 64 + 240);
    ok &= show(ovl, prim, &dst, key ? DDOVER_KEYDESTOVERRIDE : 0, key ? &fx : NULL, "1:1", seconds);
    SetRect(&dst, 64, 64, 64 + 640, 64 + 480);
    ok &= show(ovl, prim, &dst, key ? DDOVER_KEYDESTOVERRIDE : 0, key ? &fx : NULL, "stretched 2x", seconds);
    hr = ovl->lpVtbl->SetOverlayPosition(ovl, 32, 32);
    logp("SetOverlayPosition 32,32: %08lx  %s\n", hr, SUCCEEDED(hr) ? "ok" : "FAIL");
    ok &= SUCCEEDED(hr);
    hr = ovl->lpVtbl->UpdateOverlay(ovl, NULL, prim, NULL, DDOVER_HIDE, NULL);
    logp("UpdateOverlay hide: %08lx  %s\n", hr, SUCCEEDED(hr) ? "ok" : "FAIL");
    ok &= SUCCEEDED(hr);
    ovl->lpVtbl->Release(ovl);

    /* a flip chain: the front shows the bars, the back is grey; one Flip
     * and the grey one must be on the screen */
    chain = make_overlay(dd, uyvy, 1);
    if (chain) {
        memset(&bc, 0, sizeof(bc));
        bc.dwCaps = DDSCAPS_BACKBUFFER;
        hr = chain->lpVtbl->GetAttachedSurface(chain, &bc, &back);
        logp("back buffer: %08lx  %s\n", hr, SUCCEEDED(hr) ? "ok" : "FAIL");
        if (SUCCEEDED(hr)) {
            fill(chain, uyvy, 0);
            fill(back, uyvy, 1);
            SetRect(&dst, 64, 64, 64 + 320, 64 + 240);
            ok &= show(chain, prim, &dst, 0, NULL, "flip chain front (bars)", seconds);
            hr = chain->lpVtbl->Flip(chain, NULL, DDFLIP_WAIT);
            logp("Flip: %08lx  %s\n", hr, SUCCEEDED(hr) ? "ok" : "FAIL");
            ok &= SUCCEEDED(hr);
            if (SUCCEEDED(hr)) {
                logp("shown: flip chain after Flip (grey) (screendump now)\n");
                Sleep(seconds * 1000);
            }
            back->lpVtbl->Release(back);
        } else {
            ok = 0;
        }
        chain->lpVtbl->UpdateOverlay(chain, NULL, prim, NULL, DDOVER_HIDE, NULL);
        chain->lpVtbl->Release(chain);
    } else {
        ok = 0;
    }
    prim->lpVtbl->Release(prim);
    dd->lpVtbl->Release(dd);
    logp(ok ? "overlay ok\n" : "overlay FAIL\n");
    if (logf) {
        fclose(logf);
    }
    return ok ? 0 : 1;
}
