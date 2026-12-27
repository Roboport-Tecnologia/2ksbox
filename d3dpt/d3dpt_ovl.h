/*
 * d3dpt_ovl.h: the d3dpt-vga adapter's video overlay (CAP_OVERLAY), for
 * both sides: the QEMU device (d3dpt/hw/d3dpt_vga.c) and the XP display
 * driver (guest-tools/src/d3dptvid/nt/d3dptdisp.c).
 *
 * One overlay, as a 2000s card's. The display driver points OVL_ADDR at
 * a YUY2 or UYVY picture in VRAM (the source rectangle's first pixel,
 * OVL_PITCH bytes a row, OVL_SRC_W x OVL_SRC_H pixels) and names where it
 * goes on the screen (OVL_DST_*, stretched or shrunk to that size);
 * OVL_ENABLE shows it. The device converts it (BT.601, limited range) and
 * draws it over the primary in the frame it shows, through the console's
 * shadow, so nothing in VRAM changes, as a card's overlay is mixed at
 * scan-out. With OVL_FLAGS' DEST_CKEY it shows only where the primary's
 * pixel equals OVL_CKEY (in the primary's own format: an index, r5g6b5 or
 * x8r8g8b8), DirectDraw's destination colour key. A flip of an overlay
 * chain is an OVL_ADDR write. The registers take effect at the next
 * refresh.
 *
 * This is how a game of the era plays its videos: XP's DirectShow
 * (the Overlay Mixer) and the titles' own players create a
 * DDSCAPS_OVERLAY surface with a YUY2 FOURCC and UpdateOverlay it over
 * the primary. The Godfather (EA, 2006) does that for its FMVs alongside
 * Direct3D 9 and stops with an error when the card has no overlay.
 *
 * Not in d3dpt_fb.h, and no VERSION bump: the feature is found by its
 * CAP bit alone (d3dpt_fb.h, "Versions only add"), the registers sit in
 * the register page's free range (0x140..0x3ff, below the PALETTE block)
 * and nothing existing moves. Keeping it out of d3dpt_fb.h also keeps
 * the source hashes of the prebuilt WDDM and Win98 drivers
 * (scripts/windows-drivers.sh) unchanged, as neither uses it.
 *
 * -device d3dpt-vga,overlay=off leaves CAP_OVERLAY out: the driver then
 * offers no overlay, as before, the A/B.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#ifndef D3DPT_OVL_H
#define D3DPT_OVL_H

#define D3DPT_FB_CAP_OVERLAY     0x8000u /* the OVL registers below (CAPS bit 15) */

/* Not the overlay's: here, and not in d3dpt_fb.h, for the source hashes'
 * sake too. -device d3dpt-vga,log-surfaces=on: the XP driver logs every
 * surface, buffer and colour key (d3dptdisp.c map_regs), up to 4096 lines */
#define D3DPT_FB_CAP_LOG_SURF    0x1000000u /* CAPS bit 24 */

/* register page (byte offsets, 32-bit accesses); all 0 at reset */
#define D3DPT_FB_REG_OVL_ENABLE  0x140u  /* RW: 1 = the overlay below is shown over the primary */
#define D3DPT_FB_REG_OVL_ADDR    0x144u  /* RW: byte offset in VRAM of the source rectangle's first pixel */
#define D3DPT_FB_REG_OVL_PITCH   0x148u  /* RW: bytes from a source row to the next */
#define D3DPT_FB_REG_OVL_SRC_W   0x14cu  /* RW: source rectangle in pixels (1..D3DPT_FB_OVL_MAX_SRC) */
#define D3DPT_FB_REG_OVL_SRC_H   0x150u
#define D3DPT_FB_REG_OVL_DST_X   0x154u  /* RW: where on the screen (signed; clipped to the mode) */
#define D3DPT_FB_REG_OVL_DST_Y   0x158u
#define D3DPT_FB_REG_OVL_DST_W   0x15cu  /* RW: its size there (1..8192): the source scaled to it */
#define D3DPT_FB_REG_OVL_DST_H   0x160u
#define D3DPT_FB_REG_OVL_FORMAT  0x164u  /* RW: D3DPT_FB_OVL_* */
#define D3DPT_FB_REG_OVL_CKEY    0x168u  /* RW: the primary's pixel value the overlay shows through (DEST_CKEY) */
#define D3DPT_FB_REG_OVL_FLAGS   0x16cu  /* RW: D3DPT_FB_OVLF_* */

#define D3DPT_FB_OVL_YUY2        1u      /* bytes Y0 U Y1 V */
#define D3DPT_FB_OVL_UYVY        2u      /* bytes U Y0 V Y1 */
#define D3DPT_FB_OVLF_DEST_CKEY  0x1u    /* shown only where the primary holds OVL_CKEY */
#define D3DPT_FB_OVL_MAX_SRC     4096u
#define D3DPT_FB_OVL_MAX_DST     8192u

#endif
