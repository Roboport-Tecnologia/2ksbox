/*
 * dsclock.c: DSCLOCK.EXE, DirectSound's play cursor against the guest's
 * clocks, into C:\2KSBOX\DSCLOCK.LOG (guestlog.h).
 *
 *   DSCLOCK.EXE [seconds] [rate] [period]        (15, 44100, 1)
 *
 * period is the timeBeginPeriod it asks for first, in ms; 0 asks for none.
 * At 1 ms (what games ask for) XP reprograms its clock interrupt to 1 kHz,
 * which is where its clock lost ticks before QEMU patch 102 (69 % under
 * TCG on a Windows host, 73 % under WHPX; 99.7 % with no period asked).
 *
 * A title that keeps its picture in step with its music reads the music's
 * position off the buffer's play cursor: 3DMark2001's demo does
 * (sndmfc.dll's S_Sound::getPlayingPosition is the bytes it has decoded
 * minus the bytes between GetCurrentPosition's play cursor and its own
 * write position). If the cursor reports a position behind what is
 * heard, the sound runs ahead of the picture; if it moves at another rate
 * than the clock the title times its frames by, they drift apart. Both
 * are guest-visible, so this program measures them where the title does:
 *
 *   start      ms from Play() until the play cursor first moves
 *   steps      how the cursor moves: the median and largest step between
 *              two different readings, in ms of audio, and the longest
 *              time it stood still (a cursor that moves a whole DMA
 *              buffer at a time reads up to that far behind)
 *   lead       the write cursor's lead over the play cursor, in ms: how
 *              much DirectSound says is committed past the play cursor
 *   rate       audio played by the cursor over QueryPerformanceCounter's
 *              time since it first moved, in % (100 = in step), whole run
 *              and per second; timeGetTime and GetTickCount against QPC
 *
 * Like 3DMark: priority level on the desktop window, the primary buffer
 * set to the rate, 16-bit stereo, a one-second looping secondary buffer
 * with DSBCAPS_GETCURRENTPOSITION2, a quiet 440 Hz tone. Window-less, so
 * a harness starts it from the Run box or a batch file.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windows.h>
#include <mmsystem.h>
#include <dsound.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include "guestlog.h"

#define MAX_STEPS 200000

static FILE *f;
static double step_ms[MAX_STEPS];

static void out(const char *fmt, ...)
{
    va_list a;

    va_start(a, fmt);
    vfprintf(f, fmt, a);
    va_end(a);
    fflush(f);
}

static int cmp_d(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;

    return x < y ? -1 : x > y;
}

int WINAPI WinMain(HINSTANCE h, HINSTANCE p, LPSTR cmd, int show)
{
    LPDIRECTSOUND ds = NULL;
    LPDIRECTSOUNDBUFFER prim = NULL, buf = NULL;
    DSBUFFERDESC d;
    WAVEFORMATEX wf;
    LARGE_INTEGER fq, t0, t1, t, tfirst, tsec;
    DWORD secs = 15, rate = 44100, period = 1, bps, size, play, wr, last_play, first_play;
    DWORD tg0, tc0, tg_first = 0, tc_first = 0, n = 0, still_max_n = 0;
    double total = 0, sec_total = 0, still_ms = 0, still_max = 0, lead_sum = 0;
    double lead_min = 1e9, lead_max = 0, start_ms = -1, elapsed;
    LONGLONG last_change;
    void *p1, *p2;
    DWORD n1, n2, i, nsteps = 0, reads = 0, second = 0;
    HRESULT hr;
    char *e;

    (void)h; (void)p; (void)show;
    f = guest_log_open("DSCLOCK.LOG", "w");
    if (!f)
        return 1;
    if (cmd && *cmd) {
        secs = strtoul(cmd, &e, 10);
        if (*e)
            rate = strtoul(e, &e, 10);
        if (*e)
            period = strtoul(e, NULL, 10);
        if (!secs)
            secs = 15;
        if (!rate)
            rate = 44100;
    }
    bps = rate * 4;
    size = bps;                                 /* one second */
    out("dsclock: %lu s at %lu Hz, 16-bit stereo, a %lu-byte looping buffer\n",
        secs, rate, size);

    hr = DirectSoundCreate(NULL, &ds, NULL);
    if (FAILED(hr)) {
        out("dsclock: DirectSoundCreate 0x%08lx\ndone\n", hr);
        return 1;
    }
    hr = IDirectSound_SetCooperativeLevel(ds, GetDesktopWindow(), DSSCL_PRIORITY);
    out("dsclock: SetCooperativeLevel(PRIORITY) 0x%08lx\n", hr);

    memset(&wf, 0, sizeof wf);
    wf.wFormatTag = WAVE_FORMAT_PCM;
    wf.nChannels = 2;
    wf.nSamplesPerSec = rate;
    wf.wBitsPerSample = 16;
    wf.nBlockAlign = 4;
    wf.nAvgBytesPerSec = bps;

    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DSBCAPS_PRIMARYBUFFER;
    if (SUCCEEDED(IDirectSound_CreateSoundBuffer(ds, &d, &prim, NULL))) {
        hr = IDirectSoundBuffer_SetFormat(prim, &wf);
        out("dsclock: primary SetFormat 0x%08lx\n", hr);
    }

    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DSBCAPS_GETCURRENTPOSITION2 | DSBCAPS_GLOBALFOCUS;
    d.dwBufferBytes = size;
    d.lpwfxFormat = &wf;
    hr = IDirectSound_CreateSoundBuffer(ds, &d, &buf, NULL);
    if (FAILED(hr)) {
        out("dsclock: CreateSoundBuffer 0x%08lx\ndone\n", hr);
        return 1;
    }
    {
        DSBCAPS c;
        c.dwSize = sizeof c;
        if (SUCCEEDED(IDirectSoundBuffer_GetCaps(buf, &c)))
            out("dsclock: buffer caps 0x%08lx (%s)\n", c.dwFlags,
                (c.dwFlags & DSBCAPS_LOCHARDWARE) ? "hardware" : "software");
    }
    if (SUCCEEDED(IDirectSoundBuffer_Lock(buf, 0, size, &p1, &n1, &p2, &n2, 0))) {
        short *s = p1;
        for (i = 0; i < n1 / 4; i++) {
            short v = (short)(1500.0 * sin(i * 2.0 * 3.14159265358979 * 440.0 / rate));
            s[2 * i] = s[2 * i + 1] = v;
        }
        IDirectSoundBuffer_Unlock(buf, p1, n1, p2, n2);
    }

    /* what games do: the multimedia timer at 1 ms, which on XP reprograms
     * the clock interrupt (0: leave the period alone) */
    if (period)
        timeBeginPeriod(period);
    out("dsclock: timeBeginPeriod(%lu)%s\n", period, period ? "" : ": not called");
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    QueryPerformanceFrequency(&fq);
    IDirectSoundBuffer_GetCurrentPosition(buf, &play, &wr);
    out("dsclock: QPC at %.0f Hz; before Play: play %lu write %lu\n",
        (double)fq.QuadPart, play, wr);
    last_play = first_play = play;

    QueryPerformanceCounter(&t0);
    tg0 = timeGetTime();
    tc0 = GetTickCount();
    hr = IDirectSoundBuffer_Play(buf, 0, 0, DSBPLAY_LOOPING);
    QueryPerformanceCounter(&t1);
    out("dsclock: Play 0x%08lx, took %.2f ms\n", hr,
        (t1.QuadPart - t0.QuadPart) * 1000.0 / fq.QuadPart);
    last_change = t1.QuadPart;
    tfirst.QuadPart = 0;
    tsec.QuadPart = 0;

    for (;;) {
        QueryPerformanceCounter(&t);
        elapsed = (t.QuadPart - t0.QuadPart) * 1.0 / fq.QuadPart;
        if (elapsed > secs)
            break;
        if (FAILED(IDirectSoundBuffer_GetCurrentPosition(buf, &play, &wr)))
            break;
        reads++;
        if (play != last_play) {
            DWORD step = (play + size - last_play) % size;
            double ms = (t.QuadPart - last_change) * 1000.0 / fq.QuadPart;

            if (start_ms < 0) {
                start_ms = (t.QuadPart - t0.QuadPart) * 1000.0 / fq.QuadPart;
                tfirst = t;
                tsec = t;
                tg_first = timeGetTime();
                tc_first = GetTickCount();
                out("dsclock: first move %lu -> %lu (%.2f ms of audio) after %.2f ms\n",
                    last_play, play, step * 1000.0 / bps, start_ms);
                step = 0;           /* the start is counted from here */
            } else {
                if (nsteps < MAX_STEPS)
                    step_ms[nsteps++] = step * 1000.0 / bps;
                if (ms > still_max) {
                    still_max = ms;
                    still_max_n = n;
                }
            }
            total += step;
            sec_total += step;
            last_play = play;
            last_change = t.QuadPart;
            n++;
            {
                double lead = ((wr + size - play) % size) * 1000.0 / bps;
                lead_sum += lead;
                if (lead < lead_min) lead_min = lead;
                if (lead > lead_max) lead_max = lead;
            }
        }
        if (tsec.QuadPart && t.QuadPart - tsec.QuadPart >= fq.QuadPart) {
            double s = (t.QuadPart - tsec.QuadPart) * 1.0 / fq.QuadPart;
            out("dsclock: second %2lu: %.1f %% (%.1f ms of audio in %.1f ms)\n",
                ++second, sec_total / bps / s * 100.0, sec_total * 1000.0 / bps, s * 1000.0);
            sec_total = 0;
            tsec = t;
        }
        Sleep(1);
    }
    (void)still_ms;
    IDirectSoundBuffer_Stop(buf);
    if (period)
        timeEndPeriod(period);

    if (start_ms < 0) {
        out("dsclock: the play cursor never moved in %lu s (%lu reads)\ndone\n", secs, reads);
        return 1;
    }
    {
        double q = (t.QuadPart - tfirst.QuadPart) * 1.0 / fq.QuadPart;
        double tg = (timeGetTime() - tg_first) / 1000.0, tc = (GetTickCount() - tc_first) / 1000.0;
        double med = 0, big = 0;

        if (nsteps) {
            qsort(step_ms, nsteps, sizeof step_ms[0], cmp_d);
            med = step_ms[nsteps / 2];
            big = step_ms[nsteps - 1];
        }
        out("dsclock: %lu reads, %lu moves; steps median %.2f ms, largest %.2f ms; "
            "longest still %.2f ms (move %lu)\n",
            reads, n, med, big, still_max, still_max_n);
        out("dsclock: write lead %.2f ms average, %.2f..%.2f\n",
            n ? lead_sum / n : 0, lead_min, lead_max);
        out("dsclock: timeGetTime %.3f %%, GetTickCount %.3f %% of QPC\n",
            tg / q * 100.0, tc / q * 100.0);
        out("dsclock: RESULT start %.1f ms, step %.2f ms (largest %.2f), still %.1f ms, "
            "lead %.1f ms, rate %.2f %%\n",
            start_ms, med, big, still_max, n ? lead_sum / n : 0, total / bps / q * 100.0);
    }
    (void)tg0; (void)tc0; (void)first_play;
    IDirectSoundBuffer_Release(buf);
    if (prim)
        IDirectSoundBuffer_Release(prim);
    IDirectSound_Release(ds);
    out("done\n");
    return 0;
}
