/*
 * d3dpthal.c: the ring-3 DirectDraw/Direct3D HAL for Windows 98/Me
 * (doc 19 §1, §2, §8; M10 step 3). Built as `d3dpt9hl.dll`.
 *
 * The third of the driver's three 9x binaries, and the only ordinary
 * user-mode Win32 DLL. DirectDraw loads it into the game's own process,
 * because on 9x the HAL runs in ring 3 rather than behind NT's kernel-mode
 * dxg. So it is also the only one that links our OS-independent core
 * (doc 19 §19). The 16-bit `.drv` and the ring-0 `.vxd` never see it.
 *
 * The `.drv` answers the `DCICOMMAND` escape `DDGET32BITDRIVERNAME` with
 * this DLL's name, the entry point `DriverInit`, and a context value that
 * is the linear address of the `d3dpt_hal9` block the two halves share
 * (`d3dpt9dd.c`). `DriverInit` fills that block's `cb32` table, and the
 * `.drv` copies the entries into the tables DirectDraw wants and calls
 * `lpSetInfo`.
 *
 * The adapter is reached with no ioctl and no ring transition. The
 * mini-VDD committed the register page and VRAM `PC_USER` in the shared
 * arena above 2 GiB, which 9x maps into every process, so the linear
 * addresses in the block are ordinary pointers here. This DLL writes the
 * DOORBELL register directly, as the XP driver does from kernel mode
 * (doc 19 §8).
 *
 * Freestanding with no CRT, like the XP driver and `vmhal9x`, so no runtime
 * gets loaded into every game.
 *
 * Build: guest-tools/build-driver9x.sh (mingw-w64, i686).
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windef.h>
#include <winbase.h>
#include <wingdi.h>
#include <ddraw.h>
#include <ddrawi.h>

#include "d3dpt_ddi.h"
#include "d3dpt_core.h"
#include "ddhal32.h"
#include "d3dpt9hal.h"
#include "../../../../d3dpt/d3dpt_fb.h"

static d3dpt_hal9 *hal;                 /* the block, shared with the .drv */
static HINSTANCE dll_instance;          /* ours, from DllMain */
static volatile ULONG *regs;            /* the adapter's register page */
static d3dpt_core core;

/* memcpy / memset come from ../kcrt.c, the same string-instruction pair the
 * NT drivers link. Every batch is copied through it (build-driver9x.sh). */

/* ------------------------------------------------------------ OS hooks for core */

/* The core's memory has to be as shared as the core. Every section of this
 * DLL is shared (build-driver9x.sh marks them, doc 19 §23), so the core's
 * globals, the surface table above all, are one copy for the whole machine,
 * reached from DDHELP and from every game. A process heap lives in the
 * private arena. A table one game grew stayed named by the shared pointer
 * after that game exited, and the next Direct3D process read, wrote and
 * freed a block its own heap never gave out. HEAP_SHARED (9x kernel32 only,
 * not in the SDK headers) puts the heap in the shared arena, at one address
 * in every process. */
#define HEAP_SHARED_ 0x04000000ul

static HANDLE core_heap;

void *d3dpt_os_alloc(ULONG bytes)
{
    void *p;

    if (!core_heap) {
        core_heap = HeapCreate(HEAP_SHARED_, 0x10000, 0);
        dbg_hex(&core, "d3dpthal: shared heap ", (ULONG)(ULONG_PTR)core_heap);
        dbg_puts(&core, core_heap ? "\n" : ": none, falling back to the process heap\n");
        if (!core_heap) {
            core_heap = GetProcessHeap();
        }
    }
    p = HeapAlloc(core_heap, HEAP_ZERO_MEMORY, bytes);
    if (p && (ULONG)(ULONG_PTR)p < 0x80000000ul) {
        static int said;
        if (!said) {
            said = 1;
            dbg_hex(&core, "d3dpthal: core block in the private arena at ", (ULONG)(ULONG_PTR)p);
            dbg_puts(&core, ": another process cannot see it\n");
        }
    }
    return p;
}

void d3dpt_os_free(void *p)
{
    if (p && core_heap) {
        HeapFree(core_heap, 0, p);
    }
}

void d3dpt_os_ticks(LONGLONG *now, LONGLONG *freq)
{
    if (freq) {
        QueryPerformanceFrequency((LARGE_INTEGER *)freq);
    }
    QueryPerformanceCounter((LARGE_INTEGER *)now);
}

/*
 * DirectDraw hands the 9x HAL a DDRAWI_DDRAWSURFACE_LCL, the same object the
 * NT layer casts directly. A DirectX 6 runtime passes an interface
 * (DDRAWI_DDRAWSURFACE_INT) in D3DHAL_CONTEXTCREATEDATA /
 * D3DHAL_SETRENDERTARGETDATA instead, but a 2ksbox Win98 machine runs
 * DirectX 9, and a logged check across a full ebtest (the DirectX 3 path)
 * and a d3d7test never saw one. So there is no pointer sniffing.
 */
static inline LPDDRAWI_DDRAWSURFACE_LCL surf_lcl(void *p)
{
    return (LPDDRAWI_DDRAWSURFACE_LCL)p;
}

static inline ULONG surf_handle(void *p)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(p);
    if (!s || !s->lpSurfMore) return 0;
    if (!s->lpSurfMore->dwSurfaceHandle) {
        static DWORD next_handle = 100;
        s->lpSurfMore->dwSurfaceHandle = ++next_handle;
    }
    return s->lpSurfMore->dwSurfaceHandle;
}

/* The handle a surface already has, or 0. For the two destroy callbacks,
 * which must not make one up. surf_handle's invented handles count up from
 * 101, in the range the runtime numbers its own surfaces in. One invented
 * for an unregistered surface and then released on the host could name a
 * live texture of the game's, and the host dropped it. */
static inline ULONG surf_handle_known(void *p)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(p);
    return (s && s->lpSurfMore) ? s->lpSurfMore->dwSurfaceHandle : 0;
}

BOOL d3dpt_os_surf(d3dpt_core *c, void *os, d3dpt_surf_desc *out)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(os);

    ULONG fmt = 0;

    if (!s || !s->lpGbl) {
        return FALSE;
    }
    if (hal && hal->bpp) {
        c->w = hal->width;
        c->h = hal->height;
        c->bpp = hal->bpp;
        c->pitch = hal->pitch;
    }
    out->os = s;
    out->handle = surf_handle(s);
    out->caps = s->ddsCaps.dwCaps;
    out->caps2 = (s->lpSurfMore) ? s->lpSurfMore->ddsCapsEx.dwCaps2 : 0;
    out->depth = (out->caps2 & DDSCAPS2_VOLUME_) ? (s->lpSurfMore->ddsCapsEx.dwCaps4 & 0xffff) : 0;
    out->samples = (s->lpSurfMore) ? d3dpt_ms_samples(s->lpSurfMore->ddsCapsEx.dwCaps3 & DDSCAPS3_MULTISAMPLE_MASK_,
                                                      (s->lpSurfMore->ddsCapsEx.dwCaps3 >> DDSCAPS3_MULTISAMPLE_QUALITY_SHIFT_) & 7)
                                   : 0;
    out->lwmip = s->lpSurfMore && (s->lpSurfMore->ddsCapsEx.dwCaps3 & DDSCAPS3_LIGHTWEIGHTMIPMAP_);
    out->autogen = s->lpSurfMore && (s->lpSurfMore->ddsCapsEx.dwCaps3 & DDSCAPS3_AUTOGENMIPMAP_);
    out->flags = s->dwFlags;
    out->w = s->lpGbl->wWidth;
    out->h = s->lpGbl->wHeight;
    out->pitch = (ULONG)s->lpGbl->lPitch;
    out->linear = s->lpGbl->dwLinearSize;
    out->vidmem = (ULONG)s->lpGbl->fpVidMem;
    if (hal && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY) && out->vidmem >= hal->vram_linear) {
        out->vidmem -= hal->vram_linear;
    }
    if ((s->dwFlags & DDRAWISURF_HASPIXELFORMAT) ||
        (s->lpGbl->ddpfSurface.dwFlags & (DDPF_RGB | DDPF_FOURCC | DDPF_ZBUFFER | DDPF_PALETTEINDEXED8 | DDPF_ALPHA_ |
                                          DDPF_LUMINANCE_ | DDPF_BUMPDUDV | DDPF_D3DFORMAT_))) {
        fmt = pf_format(&s->lpGbl->ddpfSurface);
        out->pf_flags = s->lpGbl->ddpfSurface.dwFlags;
    }
    if (!fmt) {
        ULONG bpp = (hal && hal->bpp) ? hal->bpp : c->bpp;
        fmt = (bpp == 32) ? D3DFMT_X8R8G8B8_ : D3DFMT_R5G6B5_;
        out->pf_flags = 0xffffffffu;
    }
    out->fmt = fmt;
    out->ck_lo = s->ddckCKSrcBlt.dwColorSpaceLowValue;
    out->ck_hi = s->ddckCKSrcBlt.dwColorSpaceHighValue;
    out->ck_dst_lo = s->ddckCKDestBlt.dwColorSpaceLowValue;
    return TRUE;
}

ULONG d3dpt_os_attached(void *os, void **out, ULONG max)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(os);
    LPATTACHLIST a;
    ULONG n = 0;

    if (!s) return 0;
    for (a = s->lpAttachList; a && n < max; a = a->lpLink) {
        LPDDRAWI_DDRAWSURFACE_LCL t = surf_lcl(a->lpAttached);
        if (t && t->lpGbl && !(t->ddsCaps.dwCaps & DDSCAPS_MIPMAP)) {
            out[n++] = t;
        }
    }
    return n;
}

ULONG d3dpt_os_attached_all(void *os, void **out, ULONG max)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(os);
    LPATTACHLIST a;
    ULONG n = 0;

    if (!s) return 0;
    for (a = s->lpAttachList; a && n < max; a = a->lpLink) {
        LPDDRAWI_DDRAWSURFACE_LCL t = surf_lcl(a->lpAttached);
        if (t && t->lpGbl) {
            out[n++] = t;
        }
    }
    return n;
}

void *d3dpt_os_next_mip(void *os)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(os);
    LPATTACHLIST a;

    if (!s) return NULL;
    /* lpAttachList holds the surfaces attached to s, never its parent, so a
     * level of the same size is the next one (a DXT chain's last levels are
     * all one block, as on NT); a cube's root lists its other faces too, of
     * the same size, so the next level is the same face's */
    for (a = s->lpAttachList; a; a = a->lpLink) {
        LPDDRAWI_DDRAWSURFACE_LCL t = surf_lcl(a->lpAttached);
        ULONG sf = s->lpSurfMore ? s->lpSurfMore->ddsCapsEx.dwCaps2 & DDSCAPS2_CUBEMAP_ALLFACES_ : 0;
        ULONG tf = (t && t->lpSurfMore) ? t->lpSurfMore->ddsCapsEx.dwCaps2 & DDSCAPS2_CUBEMAP_ALLFACES_ : 0;
        if (t && t->lpGbl && (t->ddsCaps.dwCaps & DDSCAPS_MIPMAP) && t != s && sf == tf &&
            t->lpGbl->wWidth <= s->lpGbl->wWidth && t->lpGbl->wHeight <= s->lpGbl->wHeight) {
            return t;
        }
    }
    return NULL;
}

/* --------------------------------------------------------- DirectDraw callbacks */

static DWORD __stdcall WaitForVerticalBlank32(d3dpt_ddhal_waitvb *d)
{
    static int said;

    if (!said) {
        said = 1;
        dbg_hex(&core, "d3dpthal: WaitForVerticalBlank, flags ", d->dwFlags);
        dbg_puts(&core, "\n");
    }
    d->ddRVal = DD_OK;
    if (!regs) {
        d->ddRVal = DDERR_UNSUPPORTED;
        return DDHAL_DRIVER_HANDLED;
    }
    switch (d->dwFlags) {
    case DDWAITVB_BLOCKBEGIN:
    case DDWAITVB_BLOCKEND:
        wait_frame(&core);
        break;
    case DDWAITVB_I_TESTVB:
        d->bIsInVB = vb_test(&core);
        break;
    default:
        d->ddRVal = DDERR_INVALIDPARAMS;
        break;
    }
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall CanCreateSurface32(d3dpt_ddhal_cancreatesurface *d)
{
    static int said, refused;

    if (said < 48) {
        said++;
        dbg_hex(&core, "d3dpthal: CanCreateSurface, caps ",
                d->lpDDSurfaceDesc ? d->lpDDSurfaceDesc->ddsCaps.dwCaps : 0);
        dbg_hex(&core, " diffpf ", d->bIsDifferentPixelFormat);
        if (d->lpDDSurfaceDesc) {
            dbg_hex(&core, " pf ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwFlags);
            dbg_hex(&core, " bpp ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwRGBBitCount);
            dbg_hex(&core, " rmask ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwRBitMask);
        }
        dbg_puts(&core, "\n");
    }
    if (!d->bIsDifferentPixelFormat) {
        d->ddRVal = DD_OK;
        return DDHAL_DRIVER_HANDLED;
    }
    if (core.d3d && d->lpDDSurfaceDesc && pf_format(&d->lpDDSurfaceDesc->ddpfPixelFormat) != 0) {
        d->ddRVal = DD_OK;
        return DDHAL_DRIVER_HANDLED;
    }
    /* a refused surface is a game's software fallback: which format, the
     * first few (NT's DdCanCreateSurface) */
    if (refused < 8 && d->lpDDSurfaceDesc) {
        refused++;
        dbg_hex(&core, "d3dpthal: refused pixel format, flags ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwFlags);
        dbg_hex(&core, " fourcc ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwFourCC);
        dbg_hex(&core, " bits ", d->lpDDSurfaceDesc->ddpfPixelFormat.dwRGBBitCount);
        dbg_hex(&core, " caps ", d->lpDDSurfaceDesc->ddsCaps.dwCaps);
        dbg_puts(&core, "\n");
    }
    d->ddRVal = DDERR_INVALIDPIXELFORMAT;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall CreateSurface32(d3dpt_ddhal_createsurface *d)
{
    DDSURFACEDESC *sd = d->lpDDSurfaceDesc;
    ULONG i, f;
    static int said;

    if (said < 48) {
        said++;
        dbg_hex(&core, "d3dpthal: CreateSurface, caps ",
                sd ? sd->ddsCaps.dwCaps : 0);
        dbg_hex(&core, " count ", d->dwSCnt);
        if (sd) {
            dbg_hex(&core, " w ", sd->dwWidth);
            dbg_hex(&core, " h ", sd->dwHeight);
            dbg_hex(&core, " flags ", sd->dwFlags);
            dbg_hex(&core, " pf ", sd->ddpfPixelFormat.dwFlags);
            dbg_hex(&core, " bpp ", sd->ddpfPixelFormat.dwRGBBitCount);
            dbg_hex(&core, " rmask ", sd->ddpfPixelFormat.dwRBitMask);
            dbg_hex(&core, " amask ", sd->ddpfPixelFormat.dwRGBAlphaBitMask);
        }
        dbg_puts(&core, "\n");
    }
    d->ddRVal = DD_OK;
    if (sd && d->dwSCnt && surf_lcl(d->lplpSList[0]) && surf_lcl(d->lplpSList[0])->lpSurfMore &&
        (surf_lcl(d->lplpSList[0])->lpSurfMore->ddsCapsEx.dwCaps2 & DDSCAPS2_VOLUME_)) {
        /* a volume texture (v12): the whole box as one block, as on NT
         * (DdCreateSurface in d3dptdisp.c) */
        ULONG fmt = pf_format(&sd->ddpfPixelFormat);     /* block rows for DXT, as on NT */
        for (i = 0; i < d->dwSCnt; i++) {
            LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lplpSList[i]);
            LPDDRAWI_DDRAWSURFACE_GBL g = s ? s->lpGbl : NULL;
            ULONG depth = (s && s->lpSurfMore) ? (s->lpSurfMore->ddsCapsEx.dwCaps4 & 0xffff) : 0, pitch, rows, size;

            if (!g) {
                continue;
            }
            pitch = fmt_is_dxt(fmt) ? fmt_row_bytes(fmt, g->wWidth) : (fmt_row_bytes(fmt, g->wWidth) + 3) & ~3u;
            rows = surf_rows(fmt, g->wHeight);
            size = pitch * rows * depth;
            if (!size || (s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
                continue;
            }
            g->lPitch = pitch;
            g->dwBlockSizeX = depth;                /* depth x (pitch x height): the block's height is the slice
                                                     * pitch, DX8's lSlicePitch in the same union (see NT's) */
            g->dwBlockSizeY = pitch * rows;
            g->fpVidMem = DDHAL_PLEASEALLOC_BLOCKSIZE;
        }
        return DDHAL_DRIVER_NOTHANDLED;
    }
    if (sd && d->dwSCnt == 1 && surf_lcl(d->lplpSList[0]) && surf_lcl(d->lplpSList[0])->lpGbl &&
        surf_lcl(d->lplpSList[0])->lpSurfMore &&
        (surf_lcl(d->lplpSList[0])->lpSurfMore->ddsCapsEx.dwCaps3 & DDSCAPS3_LIGHTWEIGHTMIPMAP_) &&
        (surf_lcl(d->lplpSList[0])->ddsCaps.dwCaps & DDSCAPS_TEXTURE) &&
        !(surf_lcl(d->lplpSList[0])->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
        /* A lightweight mipmap (surf_lw_layout): one surface that holds its
         * whole mip chain, as on NT (DdCreateSurface in d3dptdisp.c).
         * d3d9.dll leaves out the pixel format when it is the desktop's. */
        LPDDRAWI_DDRAWSURFACE_GBL g = surf_lcl(d->lplpSList[0])->lpGbl;
        ULONG fmt = (sd->dwFlags & DDSD_PIXELFORMAT) ? pf_format(&sd->ddpfPixelFormat) : 0, n = 0, size, pitch[16];

        if (!fmt) {
            fmt = core.bpp == 32 ? D3DFMT_X8R8G8B8_ : D3DFMT_R5G6B5_;
        }
        size = surf_lw_layout(fmt, g->wWidth, g->wHeight, NULL, pitch, &n);
        if (said < 48) {
            dbg_hex(&core, "d3dpthal: create lightweight mipmap, w ", g->wWidth);
            dbg_hex(&core, " h ", g->wHeight);
            dbg_hex(&core, " fmt ", fmt);
            dbg_hex(&core, " levels ", n);
            dbg_hex(&core, " -> ", size);
            dbg_puts(&core, "\n");
        }
        if (!size) {
            return DDHAL_DRIVER_NOTHANDLED;
        }
        if (fmt_is_dxt(fmt)) {
            g->dwLinearSize = surf_dxt_size(fmt, g->wWidth, g->wHeight);   /* the lPitch union, as for any DXT surface */
            sd->dwFlags |= DDSD_LINEARSIZE;
            sd->dwLinearSize = g->dwLinearSize;
        } else {
            g->lPitch = pitch[0];
            sd->dwFlags |= DDSD_PITCH;
            sd->lPitch = pitch[0];
        }
        g->dwBlockSizeX = size;
        g->dwBlockSizeY = 1;
        g->fpVidMem = DDHAL_PLEASEALLOC_BLOCKSIZE;
        return DDHAL_DRIVER_NOTHANDLED;
    }
    if (!sd || !(sd->ddpfPixelFormat.dwFlags & DDPF_FOURCC)) {
        return DDHAL_DRIVER_NOTHANDLED;
    }
    f = sd->ddpfPixelFormat.dwFourCC;
    if (fmt_fourcc_rows(f)) {
        /* Q8W8V8U8 (a D3DFORMAT as the FOURCC): dword-aligned texel rows */
        for (i = 0; i < d->dwSCnt; i++) {
            LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lplpSList[i]);
            LPDDRAWI_DDRAWSURFACE_GBL g = s ? s->lpGbl : NULL;
            ULONG pitch;

            if (!g) {
                continue;
            }
            pitch = (fmt_row_bytes(f, g->wWidth) + 3) & ~3u;
            g->lPitch = pitch;
            if (!(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
                g->dwBlockSizeX = pitch * g->wHeight;
                g->dwBlockSizeY = 1;
                g->fpVidMem = DDHAL_PLEASEALLOC_BLOCKSIZE;
            }
            if (i == 0) {
                sd->dwFlags |= DDSD_PITCH;
                sd->lPitch = pitch;
            }
        }
        return DDHAL_DRIVER_NOTHANDLED;
    }
    if (!fmt_is_dxt(f)) {
        return DDHAL_DRIVER_NOTHANDLED;
    }
    for (i = 0; i < d->dwSCnt; i++) {
        LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lplpSList[i]);
        LPDDRAWI_DDRAWSURFACE_GBL g = s ? s->lpGbl : NULL;
        ULONG size;

        if (!g) {
            continue;
        }
        size = surf_dxt_size(f, g->wWidth, g->wHeight);
        g->dwLinearSize = size;
        if (!(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
            g->dwBlockSizeX = size;
            g->dwBlockSizeY = 1;
            g->fpVidMem = DDHAL_PLEASEALLOC_BLOCKSIZE;
        }
        if (i == 0) {
            sd->dwFlags |= DDSD_LINEARSIZE;
            sd->dwLinearSize = size;
        }
    }
    return DDHAL_DRIVER_NOTHANDLED;
}

/* ----------------------------------------------- command window serialisation */

/* Re-entrant per thread. Keyed on the process, two threads of one game both
 * passed as the owner and raced the depth count. The owning process is kept
 * too (in the DLL's data, which is shared like the block) for
 * cmd_lock_break below. */
static DWORD cmd_lock_pid;

static void cmd_lock_acquire(void)
{
    DWORD self = GetCurrentThreadId();

    if (hal) {
        if (hal->cmd_lock_owner == self) {
            hal->cmd_lock_depth++;
            return;
        }
        while (InterlockedCompareExchange((LONG *)&hal->cmd_lock, 1, 0) != 0) {
            Sleep(0);
        }
        hal->cmd_lock_owner = self;
        hal->cmd_lock_depth = 1;
        cmd_lock_pid = GetCurrentProcessId();
    }
}

static void cmd_lock_release(void)
{
    if (hal) {
        if (--hal->cmd_lock_depth == 0) {
            hal->cmd_lock_owner = 0;
            cmd_lock_pid = 0;
            InterlockedExchange((LONG *)&hal->cmd_lock, 0);
        }
    }
}

/* A game that died inside a callback died holding the lock. dp2_run reads
 * the application's own command and vertex pointers, so a bad one faults in
 * the game's process with the lock taken, and the runtime then calls
 * ContextDestroyAll for that process. Waiting for the lock there would hang
 * the caller and every later Direct3D process of the session. */
static void cmd_lock_break(DWORD pid)
{
    if (hal && hal->cmd_lock && pid && cmd_lock_pid == pid && hal->cmd_lock_owner != GetCurrentThreadId()) {
        dbg_hex(&core, "d3dpthal: command window lock left held by process ", pid);
        dbg_puts(&core, ", released\n");
        hal->cmd_lock_owner = 0;
        hal->cmd_lock_depth = 0;
        cmd_lock_pid = 0;
        InterlockedExchange((LONG *)&hal->cmd_lock, 0);
    }
}

static DWORD __stdcall DestroyDriver32(d3dpt_ddhal_destroydriver *d)
{
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall SetMode32(d3dpt_ddhal_setmode *d)
{
    const d3dpt_ddhal_modeinfo *mi;
    const d3dpt_ddhal_modeinfo *m;

    dbg_hex(&core, "d3dpthal: SetMode, index ", d ? d->dwModeIndex : 0);
    dbg_puts(&core, "\n");

    if (!d || !hal || d->dwModeIndex >= D3DPT_HAL9_MAX_MODES) {
        if (d) d->ddRVal = DDERR_INVALIDMODE;
        return DDHAL_DRIVER_HANDLED;
    }

    mi = (const d3dpt_ddhal_modeinfo *)hal->modeinfo;
    m = &mi[d->dwModeIndex];
    if (!m->dwWidth || !m->dwHeight || !m->dwBPP) {
        d->ddRVal = DDERR_INVALIDMODE;
        return DDHAL_DRIVER_HANDLED;
    }

    cmd_lock_acquire();

    if (regs) {
        regs[D3DPT_FB_REG_ENABLE / 4] = 0;
        regs[D3DPT_FB_REG_WIDTH / 4] = m->dwWidth;
        regs[D3DPT_FB_REG_HEIGHT / 4] = m->dwHeight;
        regs[D3DPT_FB_REG_BPP / 4] = m->dwBPP;
        regs[D3DPT_FB_REG_PITCH / 4] = m->lPitch;
        regs[D3DPT_FB_REG_OFFSET / 4] = 0;
        regs[D3DPT_FB_REG_ENABLE / 4] = 1;
    }

    hal->width = m->dwWidth;
    hal->height = m->dwHeight;
    hal->bpp = m->dwBPP;
    hal->pitch = m->lPitch;

    core.w = m->dwWidth;
    core.h = m->dwHeight;
    core.bpp = m->dwBPP;
    core.pitch = m->lPitch;

    cmd_lock_release();

    dbg_hex(&core, "d3dpthal: SetMode switched to ", (m->dwWidth << 16) | m->dwHeight);
    dbg_hex(&core, " bpp ", m->dwBPP);
    dbg_puts(&core, "\n");

    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall DestroySurface32(d3dpt_ddhal_destroysurface *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);
    ULONG h = surf_handle_known(s);

    if (h) {
        cmd_lock_acquire();
        surf_forget(h);
        if (!(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
            d3d_handle_op(&core, D3DPT_OP_VRAM_RELEASE, h);
        }
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

static DWORD __stdcall Flip32(d3dpt_ddhal_flip *d)
{
    ULONG offset;
    LPDDRAWI_DDRAWSURFACE_LCL curr;
    LPDDRAWI_DDRAWSURFACE_LCL targ;
    static int said;

    if (!regs) {
        d->ddRVal = DDERR_UNSUPPORTED;
        return DDHAL_DRIVER_HANDLED;
    }
    if (!said) {
        said = 1;
        dbg_hex(&core, "d3dpthal: Flip curr ", (ULONG)(ULONG_PTR)d->lpSurfCurr);
        dbg_hex(&core, " targ ", (ULONG)(ULONG_PTR)d->lpSurfTarg);
        dbg_puts(&core, "\n");
    }
    if (!flip_done(&core)) {
        if (!(d->dwFlags & DDFLIP_WAIT)) {
            d->ddRVal = DDERR_WASSTILLDRAWING;
            return DDHAL_DRIVER_HANDLED;
        }
        wait_frame(&core);
        core.flip_pending = FALSE;
    }
    curr = surf_lcl((void *)d->lpSurfCurr);
    targ = surf_lcl((void *)d->lpSurfTarg);
    if (d3d_ctx_live) {
        cmd_lock_acquire();
        d3d_register_moved(&core, curr);
        d3d_register_moved(&core, targ);
        /* the host's frame where the display takes it: its scanout ring on
         * the GPU, or VRAM (SCANOUT, v30, track M26) */
        d3d_scanout(&core, surf_handle(targ));
        cmd_lock_release();
    }
    if (targ && targ->lpGbl) {
        offset = (ULONG)targ->lpGbl->fpVidMem;
        if (hal && offset >= hal->vram_linear) {
            offset -= hal->vram_linear;
        }
        regs[D3DPT_FB_REG_OFFSET / 4] = offset;
        flip_issued(&core);
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall GetFlipStatus32(d3dpt_ddhal_getflipstatus *d)
{
    d->ddRVal = (regs && !flip_done(&core)) ? DDERR_WASSTILLDRAWING : DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall GetBltStatus32(d3dpt_ddhal_getbltstatus *d)
{
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

/* A Z buffer written behind the host's back (doc 19 §34), by the title
 * through a Lock or by the runtime's own depth fill, which also goes through
 * a Lock. The core handles it on the Unlock (d3d_z_written). This layer only
 * tracks which Z buffer is locked for writing. A read-only lock is left
 * alone, so a title reading its depth (for the sun's occlusion, say) does
 * not wipe the frame's. */
static ULONG zlocks, zlocks_said;
static LPDDRAWI_DDRAWSURFACE_LCL zlock_surf;

static BOOL is_vram_z(LPDDRAWI_DDRAWSURFACE_LCL s)
{
    return s && s->lpGbl && (s->ddsCaps.dwCaps & DDSCAPS_ZBUFFER) && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY);
}

static void z_unlocked(LPDDRAWI_DDRAWSURFACE_LCL s)
{
    ULONG h = surf_handle_known(s);

    if (!core.d3d || !h) {
        return;
    }
    cmd_lock_acquire();
    d3d_z_written(&core, h, s->lpGbl->ddpfSurface.dwZBufferBitDepth, s->lpGbl->ddpfSurface.dwZBitMask);
    cmd_lock_release();
}

static ULONG locks_said;

static DWORD __stdcall Lock32(d3dpt_ddhal_lock *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);

    if (is_vram_z(s)) {
        zlocks++;
        if (zlocks_said < 16 || !(zlocks & 1023)) {
            zlocks_said++;
            dbg_hex(&core, "d3dpthal: Z lock ", zlocks);
            dbg_hex(&core, " of surface ", surf_handle_known(s));
            dbg_hex(&core, " flags ", d->dwFlags);
            dbg_hex(&core, " rect ", d->bHasRect);
            dbg_puts(&core, "\n");
        }
        zlock_surf = (d->dwFlags & DDLOCK_READONLY) ? NULL : s;
    }
    if (locks_said < 64) {
        locks_said++;
        dbg_hex(&core, "d3dpthal: Lock32 s=", (ULONG)(ULONG_PTR)s);
        dbg_hex(&core, " caps=", s ? s->ddsCaps.dwCaps : 0);
        dbg_hex(&core, " ctx_live=", d3d_ctx_live);
        if (s && s->lpGbl) {
            dbg_hex(&core, " wh=", ((ULONG)s->lpGbl->wWidth << 16) | s->lpGbl->wHeight);
            dbg_hex(&core, " pitch=", (ULONG)s->lpGbl->lPitch);
            dbg_hex(&core, " vidmem=", (ULONG)s->lpGbl->fpVidMem);
        }
        dbg_hex(&core, " flags=", d->dwFlags);
        dbg_hex(&core, " hasrect=", d->bHasRect);
        dbg_puts(&core, "\n");
    }
    if (d3d_ctx_live && s && surf_is_target(s->ddsCaps.dwCaps)) {
        cmd_lock_acquire();
        d3d_register_moved(&core, s);
        d3d_readback(&core, surf_handle(s));
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

static DWORD __stdcall Unlock32(d3dpt_ddhal_unlock *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);

    if (core.d3d && s && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY) &&
        ((s->ddsCaps.dwCaps & DDSCAPS_TEXTURE) || (d3d_ctx_live && surf_is_target(s->ddsCaps.dwCaps)))) {
        cmd_lock_acquire();
        d3d_handle_op(&core, D3DPT_OP_VRAM_DIRTY, surf_handle(s));
        cmd_lock_release();
    }
    if (s && s == zlock_surf) {
        zlock_surf = NULL;
        z_unlocked(s);
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

/* Always declined. This driver has no blitter, and DirectDraw's own draws.
 * It logs the first 64, because nothing else shows which blits the runtime
 * hands us, and that is the question behind a 2D title that comes out
 * wrong. A depth fill never comes here. Without DDCAPS_BLT the runtime does
 * it itself through a Lock, and Unlock32 sees it (doc 19 §34). */
static ULONG blts_said;

static DWORD __stdcall Blt32(d3dpt_ddhal_blt *d)
{
    if (blts_said < 64) {
        LPDDRAWI_DDRAWSURFACE_LCL dst = d ? surf_lcl(d->lpDDDestSurface) : NULL;
        LPDDRAWI_DDRAWSURFACE_LCL src = d ? surf_lcl(d->lpDDSrcSurface) : NULL;

        blts_said++;
        dbg_hex(&core, "d3dpthal: Blt flags ", d ? d->dwFlags : 0);
        dbg_hex(&core, " rop ", d ? d->dwROPFlags : 0);
        dbg_hex(&core, " dst caps ", dst ? dst->ddsCaps.dwCaps : 0);
        dbg_hex(&core, " src caps ", src ? src->ddsCaps.dwCaps : 0);
        if (src && src->lpGbl) {
            dbg_hex(&core, " src bpp ", src->lpGbl->ddpfSurface.dwRGBBitCount);
            dbg_hex(&core, " src pf ", src->lpGbl->ddpfSurface.dwFlags);
            dbg_hex(&core, " src rmask ", src->lpGbl->ddpfSurface.dwRBitMask);
        }
        if (d) {
            dbg_hex(&core, " dst ", ((ULONG)d->rDest.left << 16) | (d->rDest.top & 0xffff));
            dbg_hex(&core, "..", ((ULONG)d->rDest.right << 16) | (d->rDest.bottom & 0xffff));
            dbg_hex(&core, " src ", ((ULONG)d->rSrc.left << 16) | (d->rSrc.top & 0xffff));
            dbg_hex(&core, "..", ((ULONG)d->rSrc.right << 16) | (d->rSrc.bottom & 0xffff));
            dbg_hex(&core, " fill ", d->bltFX.dwFillColor);
        }
        dbg_puts(&core, "\n");
    }
    return DDHAL_DRIVER_NOTHANDLED;
}

static ULONG keys_said;

static DWORD __stdcall SetColorKey32(d3dpt_ddhal_setcolorkey *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);
    BOOL ours;

    /* Only a texture's key is ours. This layer sets a colour key on the
     * host's copy of a texture, for the Direct3D path. It has no blitter, so
     * DirectDraw's own blitter has to apply a key on any other surface.
     * Answering DDHAL_DRIVER_HANDLED for those told the runtime the hardware
     * had taken the key, and then nobody applied it. */
    ours = core.d3d && s && (d->dwFlags & DDCKEY_SRCBLT) &&
           !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY) &&
           (s->ddsCaps.dwCaps & DDSCAPS_TEXTURE);

    if (keys_said < 16) {
        keys_said++;
        dbg_hex(&core, "d3dpthal: SetColorKey flags ", d ? d->dwFlags : 0);
        dbg_hex(&core, " caps ", s ? s->ddsCaps.dwCaps : 0);
        dbg_hex(&core, " lo ", d ? d->ckNew.dwColorSpaceLowValue : 0);
        dbg_hex(&core, " hi ", d ? d->ckNew.dwColorSpaceHighValue : 0);
        dbg_puts(&core, ours ? " -> texture\n" : " -> DirectDraw's\n");
    }

    if (!ours) {
        return DDHAL_DRIVER_NOTHANDLED;
    }
    cmd_lock_acquire();
    surf_colorkey_set(&core, surf_handle(s), d->ckNew.dwColorSpaceLowValue, d->ckNew.dwColorSpaceHighValue);
    cmd_lock_release();
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

/* ------------------------------------------------------------ Direct3D HAL */

static D3DHAL_CALLBACKS d3d_callbacks;

static const GUID guid_d3dcallbacks2 = {
    0x0ba584e1, 0x70b6, 0x11d0, { 0x88, 0x9d, 0x00, 0xaa, 0x00, 0xbb, 0xb7, 0x6a }
};
static const GUID guid_d3dcallbacks3 = {
    0xddf41230, 0xec0a, 0x11d0, { 0xa9, 0xb6, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e }
};
static const GUID guid_d3dextendedcaps = {
    0x7de41f80, 0x9d93, 0x11d0, { 0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29 }
};
static const GUID guid_zpixelformats = {
    0x93869880, 0x36cf, 0x11d1, { 0x9b, 0x1b, 0x00, 0xaa, 0x00, 0xbb, 0xb8, 0xae }
};
static const GUID guid_misc2callbacks = {
    0x406b2f00, 0x3e5a, 0x11d1, { 0xb6, 0x40, 0x00, 0xaa, 0x00, 0xa1, 0xf9, 0x6a }
};
static const GUID guid_parseunknown = {
    0x2e04ffa0, 0x98e4, 0x11d1, { 0x8c, 0xe1, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8 }
};
static const GUID guid_stereomode = {
    0xf828169c, 0xa8e8, 0x11d2, { 0xa1, 0xf2, 0x00, 0xa0, 0xc9, 0x83, 0xea, 0xf6 }
};
static const GUID guid_moresurfacecaps = {
    0x3b8a0466, 0xf269, 0x11d1, { 0x88, 0x0b, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5 }
};

static inline BOOL guid_eq(const GUID *a, const GUID *b)
{
    const ULONG *x = (const ULONG *)a, *y = (const ULONG *)b;
    return x[0] == y[0] && x[1] == y[1] && x[2] == y[2] && x[3] == y[3];
}

static DWORD __stdcall ContextCreate32(D3DHAL_CONTEXTCREATEDATA *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL rt = surf_lcl(d->lpDDSLcl), z = surf_lcl(d->lpDDSZLcl);

    d->ddrval = DDERR_GENERIC;
    if (!core.d3d || !rt || !rt->lpGbl) {
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    d3d_register_chain(&core, rt);
    if (z) {
        d3d_register_chain(&core, z);
    }
    d->ddrval = ctx_create(&core, &d->dwhContext, d->dwPID, surf_handle(rt), z ? surf_handle(z) : 0);
    cmd_lock_release();
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall ContextDestroy32(D3DHAL_CONTEXTDESTROYDATA *d)
{
    if (core.d3d) {
        cmd_lock_acquire();
        d->ddrval = ctx_destroy_one(&core, d->dwhContext);
        cmd_lock_release();
    } else {
        d->ddrval = DD_OK;
    }
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall ContextDestroyAll32(D3DHAL_CONTEXTDESTROYALLDATA *d)
{
    cmd_lock_break(d->dwPID);
    if (core.d3d) {
        cmd_lock_acquire();
        ctx_destroy_all(&core, d->dwPID);
        cmd_lock_release();
    }
    d->ddrval = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall SceneCapture32(D3DHAL_SCENECAPTUREDATA *d)
{
    if (core.d3d) {
        cmd_lock_acquire();
        d->ddrval = ctx_scene_capture(&core, d->dwhContext, d->dwFlag == D3DHAL_SCENE_CAPTURE_END);
        cmd_lock_release();
    } else {
        d->ddrval = DD_OK;
    }
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall SetRenderTarget32(D3DHAL_SETRENDERTARGETDATA *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL rt = surf_lcl(d->lpDDSLcl), z = surf_lcl(d->lpDDSZLcl);

    d->ddrval = DDERR_GENERIC;
    if (!core.d3d || !ctx_of(&core, d->dwhContext) || !rt || !rt->lpGbl) {
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    d3d_register_chain(&core, rt);
    if (z) {
        d3d_register_chain(&core, z);
    }
    d->ddrval = ctx_set_render_target(&core, d->dwhContext, surf_handle(rt),
                                      z ? surf_handle(z) : 0);
    cmd_lock_release();
    return DDHAL_DRIVER_HANDLED;
}


static ULONG clears_said;

static DWORD __stdcall Clear2_32(D3DHAL_CLEAR2DATA *d)
{
    if (clears_said < 16) {
        ULONG z;

        clears_said++;
        memcpy(&z, &d->dvFillDepth, 4);
        dbg_hex(&core, "d3dpthal: Clear2 flags ", d->dwFlags);
        dbg_hex(&core, " colour ", d->dwFillColor);
        dbg_hex(&core, " z bits ", z);
        dbg_hex(&core, " rects ", d->dwNumRects);
        dbg_puts(&core, "\n");
    }
    if (!core.d3d) {
        d->ddrval = DDERR_GENERIC;
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    d->ddrval = ctx_clear2(&core, d->dwhContext, d->dwFlags, d->dwFillColor, d->dvFillDepth,
                           d->dwFillStencil, d->lpRects, d->dwNumRects);
    cmd_lock_release();
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall ValidateTextureStageState32(D3DHAL_VALIDATETEXTURESTAGESTATEDATA *d)
{
    d->dwNumPasses = 1;
    d->ddrval = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

/* The DirectX 5 texture handles TextureCreate32 hands out, and the surface
 * each stands for, for TextureGetSurf32. This layer keeps the pointers
 * itself because the core's table keeps none (doc 19 §36). The runtime
 * holds a texture handle only while its texture lives and gives it back in
 * TextureDestroy32. Accessed under the command-window lock. */
#define TEX_HANDLES 1024
static struct {
    ULONG handle;
    LPDDRAWI_DDRAWSURFACE_LCL lcl;
} tex_handles[TEX_HANDLES];

static void tex_handle_set(ULONG handle, LPDDRAWI_DDRAWSURFACE_LCL s)
{
    ULONG i, spare = TEX_HANDLES;

    for (i = 0; i < TEX_HANDLES; i++) {
        if (tex_handles[i].handle == handle) {
            tex_handles[i].handle = s ? handle : 0;
            tex_handles[i].lcl = s;
            return;
        }
        if (!tex_handles[i].handle && spare == TEX_HANDLES) {
            spare = i;
        }
    }
    if (s && spare < TEX_HANDLES) {
        tex_handles[spare].handle = handle;
        tex_handles[spare].lcl = s;
    }
}

static LPDDRAWI_DDRAWSURFACE_LCL tex_handle_get(ULONG handle)
{
    ULONG i;

    for (i = 0; handle && i < TEX_HANDLES; i++) {
        if (tex_handles[i].handle == handle) {
            return tex_handles[i].lcl;
        }
    }
    return NULL;
}

static DWORD __stdcall TextureCreate32(D3DHAL_TEXTURECREATEDATA *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lpDDSLcl);

    if (!core.d3d || !s || !s->lpGbl) {
        d->ddrval = DDERR_GENERIC;
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    d3d_register_chain(&core, s);
    d->dwHandle = surf_handle(s);
    tex_handle_set(d->dwHandle, s);
    d->ddrval = DD_OK;
    cmd_lock_release();
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall TextureDestroy32(D3DHAL_TEXTUREDESTROYDATA *d)
{
    cmd_lock_acquire();
    tex_handle_set(d->dwHandle, NULL);
    cmd_lock_release();
    d->ddrval = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall TextureSwap32(D3DHAL_TEXTURESWAPDATA *d)
{
    d->ddrval = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall TextureGetSurf32(D3DHAL_TEXTUREGETSURFDATA *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s;

    if (!core.d3d) {
        d->ddrval = DDERR_GENERIC;
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    s = tex_handle_get(d->dwHandle);
    cmd_lock_release();
    if (!s) {
        d->ddrval = DDERR_GENERIC;
        return DDHAL_DRIVER_HANDLED;
    }
    d->lpDDSLcl = s;
    d->ddrval = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall DrawPrimitives2_32(D3DHAL_DRAWPRIMITIVES2DATA *d)
{
    d3dpt_dp2_call call;
    d3dpt_dp2_result res;
    LPDDRAWI_DDRAWSURFACE_LCL cmds = surf_lcl(d->lpDDCommands);
    LPDDRAWI_DDRAWSURFACE_LCL vtxs = (d->dwFlags & D3DHALDP2_USERMEMVERTICES) ? NULL : surf_lcl(d->lpDDVertex);

    if (!core.d3d || !cmds || !cmds->lpGbl) {
        d->ddrval = DDERR_GENERIC;
        return DDHAL_DRIVER_HANDLED;
    }
    cmd_lock_acquire();
    memset(&call, 0, sizeof(call));
    call.ctx = d->dwhContext;
    call.cmd = (const UCHAR *)cmds->lpGbl->fpVidMem + d->dwCommandOffset;
    call.clen = d->dwCommandLength;
    if (d->dwFlags & D3DHALDP2_USERMEMVERTICES) {
        call.vtx = (const UCHAR *)d->lpVertices + d->dwVertexOffset;
    } else if (vtxs && vtxs->lpGbl) {
        call.vtx = (const UCHAR *)vtxs->lpGbl->fpVidMem + d->dwVertexOffset;
    }
    call.vsize = d->dwVertexSize;
    if (d->dwFlags & D3DHALDP2_EXECUTEBUFFER) {
        call.vsize = 32;
    } else if (call.vsize == 0 || call.vsize >= 0x10000) {
        call.vsize = fvf_stride(d->dwVertexType);
        if (!call.vsize) call.vsize = 32;
    }
    call.vcount = d->dwVertexLength;
    call.vlen = call.vtx ? call.vcount * call.vsize : 0;
    if (call.vlen > (32u << 20)) call.vlen = (32u << 20);
    call.vall = call.vlen;
    if (call.vtx && !(d->dwFlags & D3DHALDP2_USERMEMVERTICES) &&
        vtxs && vtxs->lpGbl && vtxs->lpGbl->dwLinearSize > d->dwVertexOffset) {
        call.vall = vtxs->lpGbl->dwLinearSize - d->dwVertexOffset;
        if (call.vall > (32u << 20)) call.vall = call.vlen;
    }
    call.flags = d->dwFlags;
    call.vertex_type = d->dwVertexType;
    call.eb = (d->dwFlags & D3DHALDP2_EXECUTEBUFFER) != 0;
    call.rstates = d->lpdwRStates;
    call.resp = (UCHAR *)cmds->lpGbl->fpVidMem;
    call.resp_max = cmds->lpGbl->dwLinearSize;

    dp2_run(&core, &call, &res);
    d->ddrval = res.hr;
    /* On success a DX9 runtime reads dwErrorOffset as the bytes of query
     * responses at the buffer's start (dp2_run), as on NT */
    d->dwErrorOffset = res.bounce ? d->dwCommandOffset + res.offset : res.hr == DD_OK ? res.resp_bytes : res.offset;
    cmd_lock_release();
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall CreateSurfaceEx32(DDHAL_CREATESURFACEEXDATA *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lpDDSLcl);

    if (core.d3d && s && s->lpGbl) {
        cmd_lock_acquire();
        d3d_register_chain(&core, s);
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

/* The runtime's device-info queries (D3DDEVINFOID_*). Nothing to report: a
 * failure, which d3d8's GetInfo returns as S_FALSE (NT's DdGetDriverState) */
static DWORD __stdcall GetDriverState32(DDHAL_GETDRIVERSTATEDATA *d)
{
    d->ddRVal = DDERR_UNSUPPORTED;
    return DDHAL_DRIVER_HANDLED;
}

/* ---------------------------------------------- Execute Buffer callbacks */

static DWORD __stdcall CanCreateExecuteBuffer32(d3dpt_ddhal_cancreatesurface *d)
{
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_HANDLED;
}

static DWORD __stdcall CreateExecuteBuffer32(d3dpt_ddhal_createsurface *d)
{
    ULONG i, size = 0;
    static int said;

    if (!core.d3d) {
        d->ddRVal = DDERR_UNSUPPORTED;
        return DDHAL_DRIVER_HANDLED;
    }
    /* 9x's runtime gives a buffer's size in dwWidth (DDSD_WIDTH), NT's in
     * dwLinearSize */
    if (d->lpDDSurfaceDesc) {
        size = d->lpDDSurfaceDesc->dwLinearSize;
        if (!size && (d->lpDDSurfaceDesc->dwFlags & DDSD_WIDTH)) size = d->lpDDSurfaceDesc->dwWidth;
    }
    if (said < 16 && d->lpDDSurfaceDesc) {
        said++;
        dbg_hex(&core, "d3dpthal: CreateExecuteBuffer, caps ", d->lpDDSurfaceDesc->ddsCaps.dwCaps);
        dbg_hex(&core, " size ", size);
        dbg_puts(&core, "\n");
    }
    if (!(ddflags(&core) & DDF_NO_HWVB) && d->lpDDSurfaceDesc &&
        (d->lpDDSurfaceDesc->ddsCaps.dwCaps & DDSCAPS_VIDEOMEMORY) &&
        (d->lpDDSurfaceDesc->ddsCaps.dwCaps & DDSCAPS_EXECUTEBUFFER) && size &&
        d->dwSCnt && d->lplpSList) {
        for (i = 0; i < d->dwSCnt; i++) {
            LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lplpSList[i]);
            LPDDRAWI_DDRAWSURFACE_GBL g = s ? s->lpGbl : NULL;
            if (!g) continue;
            g->dwLinearSize = size;
            g->dwBlockSizeX = size;
            g->dwBlockSizeY = 1;
            g->fpVidMem = DDHAL_PLEASEALLOC_BLOCKSIZE;
        }
        d->lpDDSurfaceDesc->dwLinearSize = size;
        d->lpDDSurfaceDesc->dwFlags |= DDSD_LINEARSIZE;
        d->ddRVal = DD_OK;
        return DDHAL_DRIVER_NOTHANDLED;
    }
    for (i = 0; i < d->dwSCnt; i++) {
        LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl(d->lplpSList[i]);
        if (s) {
            s->ddsCaps.dwCaps |= DDSCAPS_SYSTEMMEMORY;
            s->ddsCaps.dwCaps &= ~DDSCAPS_VIDEOMEMORY;
        }
    }
    if (d->lpDDSurfaceDesc) {
        d->lpDDSurfaceDesc->ddsCaps.dwCaps |= DDSCAPS_SYSTEMMEMORY;
        d->lpDDSurfaceDesc->ddsCaps.dwCaps &= ~DDSCAPS_VIDEOMEMORY;
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

static DWORD __stdcall DestroyExecuteBuffer32(d3dpt_ddhal_destroysurface *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);
    ULONG h = surf_handle_known(s);

    if (h) {
        cmd_lock_acquire();
        surf_forget(h);
        if (core.d3d && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
            d3d_handle_op(&core, D3DPT_OP_VRAM_RELEASE, h);
        }
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

static DWORD __stdcall LockExecuteBuffer32(d3dpt_ddhal_lock *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);

    if (core.d3d && s && s->lpGbl && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
        cmd_lock_acquire();
        surf_lock_range(surf_handle(s), d->bHasRect, d->rArea.left, d->rArea.right);
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

static DWORD __stdcall UnlockExecuteBuffer32(d3dpt_ddhal_unlock *d)
{
    LPDDRAWI_DDRAWSURFACE_LCL s = surf_lcl((void *)d->lpDDSurface);

    if (core.d3d && s && !(s->ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
        cmd_lock_acquire();
        surf_unlock_dirty(&core, surf_handle(s));
        cmd_lock_release();
    }
    d->ddRVal = DD_OK;
    return DDHAL_DRIVER_NOTHANDLED;
}

/* --------------------------------------------------------- GetDriverInfo */

static void info_copy(DDHAL_GETDRIVERINFODATA *d, const void *src, ULONG n)
{
    ULONG i;
    if (n > d->dwExpectedSize) n = d->dwExpectedSize;
    for (i = 0; i < n; i++) ((UCHAR *)d->lpvData)[i] = ((const UCHAR *)src)[i];
    d->dwActualSize = n;
    d->ddRVal = DD_OK;
}

/* the runtime's GetDriverInfo2 queries: the core answers (core_caps.c) */
static void gdi2_answer(d3dpt_core *p, DDHAL_GETDRIVERINFODATA *d)
{
    ULONG actual;

    d->ddRVal = core_gdi2_answer(p, d->lpvData, &actual);
    d->dwActualSize = actual;
}

static DWORD __stdcall GetDriverInfo32(DDHAL_GETDRIVERINFODATA *d)
{
    dbg_hex(&core, "d3dpthal: dd getinfo ", d->guidInfo.Data1);
    dbg_hex(&core, " expected ", d->dwExpectedSize);
    dbg_puts(&core, "\n");
    if (core.d3d && (ddflags(&core) & DDF_NO_D3D_INFO)) {
        d->ddRVal = DDERR_CURRENTLYNOTAVAIL;
    } else if (core.d3d && !(ddflags(&core) & DDF_NO_D3D_CB3) && guid_eq(&d->guidInfo, &guid_d3dcallbacks3)) {
        D3DHAL_CALLBACKS3 cb;
        memset(&cb, 0, sizeof(cb));
        cb.dwSize = sizeof(cb);
        cb.dwFlags = D3DHAL3_CB32_CLEAR2 | D3DHAL3_CB32_VALIDATETEXTURESTAGESTATE | D3DHAL3_CB32_DRAWPRIMITIVES2;
        cb.Clear2 = Clear2_32;
        cb.ValidateTextureStageState = ValidateTextureStageState32;
        cb.DrawPrimitives2 = DrawPrimitives2_32;
        info_copy(d, &cb, sizeof(cb));
    } else if (core.d3d && guid_eq(&d->guidInfo, &guid_d3dcallbacks2)) {
        D3DHAL_CALLBACKS2 cb;
        memset(&cb, 0, sizeof(cb));
        cb.dwSize = sizeof(cb);
        /* SetRenderTarget only. Clear belongs to CALLBACKS3 as Clear2, and a
         * DirectX 7+ runtime never enters the CALLBACKS2 Clear (the NT layer
         * does not publish it either). */
        cb.dwFlags = D3DHAL2_CB32_SETRENDERTARGET;
        cb.SetRenderTarget = SetRenderTarget32;
        info_copy(d, &cb, sizeof(cb));
    } else if (core.d3d && guid_eq(&d->guidInfo, &guid_d3dextendedcaps)) {
        D3DHAL_D3DEXTENDEDCAPS_ ext = d3d_extcaps;
        ext.dwSize = d->dwExpectedSize <= sizeof(ext) ? d->dwExpectedSize : sizeof(ext);
        info_copy(d, &ext, ext.dwSize);
    } else if (core.d3d && guid_eq(&d->guidInfo, &guid_zpixelformats)) {
        info_copy(d, &d3d_zformats, sizeof(d3d_zformats));
    } else if (core.d3d && !(ddflags(&core) & DDF_NO_CUBE) && guid_eq(&d->guidInfo, &guid_moresurfacecaps)) {
        /* DDMORESURFACECAPS: dwSize, ddsCapsMore (dwCaps2..4), then one
         * pair of DDSCAPSEX heap restrictions per heap (ours: one heap, no
         * restrictions). 9x DirectDraw puts a cube map in video memory only
         * if dwCaps2 claims DDSCAPS2_CUBEMAP. Without it every cube stayed a
         * system-memory copy, the runtime bound texture handle 0, and
         * 3DMark2001 SE's Pixel Shader ocean (a texm3x3vspec into a cube)
         * drew black (doc 19 §39). NT's dxg never asks for this. */
        ULONG more[10];
        memset(more, 0, sizeof(more));
        more[0] = d->dwExpectedSize <= sizeof(more) ? d->dwExpectedSize : sizeof(more);
        more[1] = DDSCAPS2_CUBEMAP_;
        info_copy(d, more, more[0]);
    } else if (core.d3d && !(ddflags(&core) & DDF_NO_MISC2) && guid_eq(&d->guidInfo, &guid_misc2callbacks)) {
        DDHAL_DDMISCELLANEOUS2CALLBACKS cb;
        memset(&cb, 0, sizeof(cb));
        cb.dwSize = sizeof(cb);
        cb.dwFlags = DDHAL_MISC2CB32_CREATESURFACEEX | DDHAL_MISC2CB32_GETDRIVERSTATE;
        cb.CreateSurfaceEx = (LPDDHAL_CREATESURFACEEX)CreateSurfaceEx32;
        cb.GetDriverState = (LPDDHAL_GETDRIVERSTATE)GetDriverState32;
        info_copy(d, &cb, sizeof(cb));
    } else if (core.d3d && !(ddflags(&core) & DDF_NO_PARSEUNKNOWN) && guid_eq(&d->guidInfo, &guid_parseunknown)) {
        core.parse_unknown = (HRESULT (WINAPI *)(PVOID, PVOID *))d->lpvData;
        d->dwActualSize = d->dwExpectedSize;
        d->ddRVal = DD_OK;
    } else if (core.d3d && !(ddflags(&core) & DDF_NO_DX8) && guid_eq(&d->guidInfo, &guid_stereomode) &&
               d->lpvData && d->dwExpectedSize >= sizeof(DD_GETDRIVERINFO2DATA_) &&
               ((DD_GETDRIVERINFO2DATA_ *)d->lpvData)->dwMagic == D3DGDI2_MAGIC_) {
        gdi2_answer(&core, d);
    } else {
        d->ddRVal = DDERR_CURRENTLYNOTAVAIL;
    }
    return DDHAL_DRIVER_HANDLED;
}

/* ------------------------------------------------------------ DriverInit */

DWORD __stdcall DriverInit(LPVOID ptr)
{
    d3dpt_hal9 *h = (d3dpt_hal9 *)ptr;

    if (!h) {
        return 0;
    }
    if (h->magic != D3DPT_HAL9_MAGIC || h->size != sizeof(d3dpt_hal9)) {
        return 0;
    }
    regs = (volatile ULONG *)h->regs_linear;
    if (h->version != D3DPT_HAL9_VERSION) {
        dbg_hex(&core, "d3dpthal: shared block version ", h->version);
        dbg_hex(&core, " but this DLL speaks ", D3DPT_HAL9_VERSION);
        dbg_puts(&core, ": install both halves from the same guest-tools ISO\n");
        regs = 0;
        return 0;
    }
    hal = h;
    h->dll_reg_magic = regs[D3DPT_FB_REG_MAGIC / 4];
    h->dll_reg_version = regs[D3DPT_FB_REG_VERSION / 4];

    core.regs = regs;
    core.fb = (PVOID)h->vram_linear;
    core.fb_len = h->vram_size;
    core.w = h->width;
    core.h = h->height;
    core.bpp = h->bpp;
    core.pitch = h->pitch;
    /* The adapter says where its command window is, as the NT layer reads
     * it. Deriving it from the VRAM size makes the layers drift (doc 19
     * §25). A derived offset that also subtracted the cursor encoded
     * batches 16 KiB below the window the device reads. Every call then
     * succeeded against an untouched header and every frame came back black
     * (ebtest 5/5 failed, with no `ddi:` line on the host). */
    core.cmd_offset = (regs[D3DPT_FB_REG_CAPS / 4] & D3DPT_FB_CAP_D3D) ?
                      regs[D3DPT_FB_REG_CMD_OFFSET / 4] : 0;
    core.dx9 = TRUE;            /* the DirectX 9 face (M16 step 5): d3d9.dll's GETDDIVERSION / GETD3DCAPS9 */
    core.pow2_mips = TRUE;      /* 9x DirectDraw's rule, whatever the caps say (core_caps.c) */
    d3d_init(&core);

    dbg_hex(&core, "d3dpthal: DriverInit, block at ", (ULONG)(ULONG_PTR)h);
    dbg_hex(&core, " regs ", h->regs_linear);
    dbg_hex(&core, " vram ", h->vram_linear);
    dbg_hex(&core, " mode ", (h->width << 16) | h->height);
    dbg_hex(&core, " bpp ", h->bpp);
    dbg_puts(&core, "\n");

    if ((ULONG)(ULONG_PTR)dll_instance < 0x80000000ul) {
        dbg_hex(&core, "d3dpthal: relocated out of the shared arena, to ",
                (ULONG)(ULONG_PTR)dll_instance);
        dbg_puts(&core, ": the callbacks would be bad pointers in every game\n");
    }
    h->dll_hinstance = (unsigned long)(ULONG_PTR)dll_instance;
    h->cb32.WaitForVerticalBlank = (unsigned long)(ULONG_PTR)WaitForVerticalBlank32;
    h->cb32.CanCreateSurface     = (unsigned long)(ULONG_PTR)CanCreateSurface32;
    h->cb32.CreateSurface        = (unsigned long)(ULONG_PTR)CreateSurface32;
    h->cb32.SetMode              = (unsigned long)(ULONG_PTR)SetMode32;
    h->cb32.DestroyDriver        = (unsigned long)(ULONG_PTR)DestroyDriver32;
    h->cb32.DestroySurface       = (unsigned long)(ULONG_PTR)DestroySurface32;
    h->cb32.Flip                 = (unsigned long)(ULONG_PTR)Flip32;
    h->cb32.GetFlipStatus        = (unsigned long)(ULONG_PTR)GetFlipStatus32;
    h->cb32.GetBltStatus         = (unsigned long)(ULONG_PTR)GetBltStatus32;
    h->cb32.Lock                 = (unsigned long)(ULONG_PTR)Lock32;
    h->cb32.Unlock               = (unsigned long)(ULONG_PTR)Unlock32;
    h->cb32.Blt                  = (unsigned long)(ULONG_PTR)Blt32;
    h->cb32.SetColorKeySurface   = (unsigned long)(ULONG_PTR)SetColorKey32;
    h->cb32.GetDriverInfo        = (unsigned long)(ULONG_PTR)GetDriverInfo32;

    /* Direct3D is published only when there is one (doc 19 §40). `d3d_init`
     * refuses on a host with no executor (`no-exec=on`, where a game gets
     * the runtime's software device). Every D3D callback in this file
     * then refuses, and `d3d_global` stays zero because `d3d_caps_init` runs
     * inside `d3d_init`. The .drv reads the published pair to claim
     * DDCAPS_3D, DDSCAPS_3DDEVICE|TEXTURE|ZBUFFER|MIPMAP and the DXT
     * FourCCs, so publishing it anyway offered DirectDraw a 3D device backed
     * by a D3DHAL_GLOBALDRIVERDATA of zeros, and a DirectX 3 title
     * enumerated and created surfaces against it. The NT driver gates all of
     * this on `core.d3d` too. */
    if (core.d3d) {
        h->cb32.CanCreateExecuteBuffer = (unsigned long)(ULONG_PTR)CanCreateExecuteBuffer32;
        h->cb32.CreateExecuteBuffer    = (unsigned long)(ULONG_PTR)CreateExecuteBuffer32;
        h->cb32.DestroyExecuteBuffer   = (unsigned long)(ULONG_PTR)DestroyExecuteBuffer32;
        h->cb32.LockExecuteBuffer      = (unsigned long)(ULONG_PTR)LockExecuteBuffer32;
        h->cb32.UnlockExecuteBuffer    = (unsigned long)(ULONG_PTR)UnlockExecuteBuffer32;

        d3d_callbacks.dwSize = sizeof(d3d_callbacks);
        d3d_callbacks.ContextCreate = ContextCreate32;
        d3d_callbacks.ContextDestroy = ContextDestroy32;
        d3d_callbacks.ContextDestroyAll = ContextDestroyAll32;
        d3d_callbacks.SceneCapture = SceneCapture32;
        d3d_callbacks.TextureCreate = TextureCreate32;
        d3d_callbacks.TextureDestroy = TextureDestroy32;
        d3d_callbacks.TextureSwap = TextureSwap32;
        d3d_callbacks.TextureGetSurf = TextureGetSurf32;
        h->d3dhal_global = (unsigned long)(ULONG_PTR)&d3d_global;
        h->d3dhal_callbacks = (unsigned long)(ULONG_PTR)&d3d_callbacks;
    } else {
        h->cb32.CanCreateExecuteBuffer = 0;
        h->cb32.CreateExecuteBuffer    = 0;
        h->cb32.DestroyExecuteBuffer   = 0;
        h->cb32.LockExecuteBuffer      = 0;
        h->cb32.UnlockExecuteBuffer    = 0;
        h->d3dhal_global = 0;
        h->d3dhal_callbacks = 0;
        dbg_puts(&core, "d3dpthal: no Direct3D on this host, DirectDraw only\n");
    }

    h->dll_ready = 1;

    {
        char name[128];
        DWORD n = GetModuleFileNameA(NULL, name, sizeof(name) - 1);

        name[n < sizeof(name) ? n : sizeof(name) - 1] = 0;
        dbg_puts(&core, "d3dpthal:   in ");
        dbg_puts(&core, name);
        dbg_hex(&core, " pid ", GetCurrentProcessId());
        dbg_puts(&core, "\n");
    }
    dbg_hex(&core, "d3dpthal:   published vblank ", h->cb32.WaitForVerticalBlank);
    dbg_hex(&core, " cansurf ", h->cb32.CanCreateSurface);
    dbg_hex(&core, " setmode ", h->cb32.SetMode);
    dbg_hex(&core, " flip ", h->cb32.Flip);
    dbg_hex(&core, " getinfo ", h->cb32.GetDriverInfo);
    dbg_hex(&core, " d3dhal ", h->d3dhal_callbacks);
    dbg_hex(&core, " hinstance ", h->dll_hinstance);
    dbg_puts(&core, "\n");
    return 1;
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved)
{
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        dll_instance = inst;
    }
    return TRUE;
}

