/*
 * GAMEFIX: per-game fixes from the guest tools disc, applied to games already
 * installed in this machine. Windows 98 and 2000/XP, one EXE.
 *
 * Some games refuse what 2ksbox's machine is, for a reason in their own data:
 * Age of Mythology looks the graphics card's PCI vendor up in its gfxconfig
 * folder, finds no file for ours (1234:3d00), and stops at "unsupported
 * graphics card". The fix is a file in the game's folder, which is what this
 * program puts there. Nothing changes for any other game, and no driver or
 * hardware identity is touched.
 *
 * The fixes are data on the disc, next to this EXE, so another one is a
 * manifest entry and its files, not a new build:
 *
 *   GAMEFIX\FIXES.INI      [fixes] 1=<id>, 2=<id>, ...; then per fix [<id>]:
 *                            Name=, What=   what the window says
 *                            Marker=        a file that must be in the folder
 *                            Reg<n>=HKLM\<key>,<value>  where the installer
 *                                           said it put the game (a folder or
 *                                           an EXE in it); HKCU\ also taken
 *                            Dir<n>=        folders to try, relative to
 *                                           Program Files (or X:\...)
 *                            Copy<n>=<file in GAMEFIX\<id>>,<path in the game>
 *   GAMEFIX\<id>\...       the files a fix copies
 *
 * A copy goes only into a folder that exists (Age of Mythology's gfxconfig2
 * is there only with The Titans). A file it overwrites is kept as
 * <name>.2ksbox-orig, and Undo puts it back; a file it created, Undo deletes.
 *
 * With no arguments it is a window. Verbs, for a harness or a batch file:
 *   GAMEFIX /LIST                 every fix: id, state, the game's folder
 *   GAMEFIX /APPLY <id>|ALL       apply (only to games that are installed)
 *   GAMEFIX /UNDO <id>|ALL        take it back out
 * They print to a redirected stdout and to C:\2KSBOX\GAMEFIX.LOG
 * (guestlog.h). Exit 0, 1 when a copy failed, 2 for a bad command line.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windows.h>
#include <commctrl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "guestlog.h"

#define MAXFIX 64
#define MAXCOPY 16
#define MAXFIND 8

enum { ST_ABSENT, ST_NOTHING, ST_OFF, ST_PARTLY, ST_ON };
static const char *const state_name[] = { "not installed", "nothing to do here", "not applied",
                                          "partly applied", "applied" };

typedef struct {
    char id[32];
    char name[128];
    char what[512];
    char marker[64];
    char dir[MAX_PATH];        /* the game's folder, "" when not found */
    int ncopy;
    char src[MAXCOPY][MAX_PATH];
    char dst[MAXCOPY][MAX_PATH]; /* relative to dir */
    int state;
} Fix;

static Fix fixes[MAXFIX];
static int nfix;
static char here[MAX_PATH];     /* the folder this EXE (and FIXES.INI) is in */
static char ini[MAX_PATH];
static FILE *lg;

static void say(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    if (lg) {
        vfprintf(lg, fmt, ap);
        fflush(lg);
    }
    va_end(ap);
    va_start(ap, fmt);
    vprintf(fmt, ap);
    fflush(stdout);
    va_end(ap);
}

static int exists(const char *path)
{
    return GetFileAttributesA(path) != INVALID_FILE_ATTRIBUTES;
}

static int is_dir(const char *path)
{
    DWORD a = GetFileAttributesA(path);
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
}

/* A path past MAX_PATH comes out cut short, and then fails as a file that is
 * not there, which is what it is to Windows 98 anyway. */
#pragma GCC diagnostic ignored "-Wformat-truncation"
static void join(char *out, size_t n, const char *a, const char *b)
{
    size_t la = strlen(a);
    snprintf(out, n, "%s%s%s", a, (la && a[la - 1] != '\\') ? "\\" : "", b);
}

/* The folder `path` is in (its last component cut off), in place. */
static void cut_last(char *path)
{
    char *s = strrchr(path, '\\');
    if (s) {
        *s = 0;
    }
}

/* Same bytes? A missing file is never the same. */
static int same_file(const char *a, const char *b)
{
    FILE *fa = fopen(a, "rb"), *fb = fopen(b, "rb");
    int same = fa && fb;
    char ba[4096], bb[4096];

    while (same) {
        size_t na = fread(ba, 1, sizeof ba, fa), nb = fread(bb, 1, sizeof bb, fb);
        if (na != nb || memcmp(ba, bb, na)) {
            same = 0;
        } else if (na == 0) {
            break;
        }
    }
    if (fa) {
        fclose(fa);
    }
    if (fb) {
        fclose(fb);
    }
    return same;
}

static void ini_get(const char *sect, const char *key, char *out, DWORD n)
{
    GetPrivateProfileStringA(sect, key, "", out, n, ini);
}

/* A registry value naming the game's place: a folder, or an EXE in it. */
static int from_registry(const char *spec, char *out, size_t n)
{
    char key[MAX_PATH], *comma;
    HKEY root = HKEY_LOCAL_MACHINE, h;
    const char *path = spec;
    char value[MAX_PATH];
    DWORD type, len = sizeof value;
    int ok = 0;

    snprintf(key, sizeof key, "%s", spec);
    comma = strrchr(key, ',');
    if (!comma) {
        return 0;
    }
    *comma = 0;
    path = key;
    if (!strnicmp(path, "HKLM\\", 5)) {
        path += 5;
    } else if (!strnicmp(path, "HKCU\\", 5)) {
        root = HKEY_CURRENT_USER;
        path += 5;
    }
    if (RegOpenKeyExA(root, path, 0, KEY_READ, &h) != ERROR_SUCCESS) {
        return 0;
    }
    if (RegQueryValueExA(h, comma + 1, NULL, &type, (BYTE *)value, &len) == ERROR_SUCCESS
        && (type == REG_SZ || type == REG_EXPAND_SZ) && len > 1) {
        value[sizeof value - 1] = 0;
        len = (DWORD)strlen(value);
        while (len && (value[len - 1] == '\\' || value[len - 1] == '"')) {
            value[--len] = 0;
        }
        if (len > 4 && !stricmp(value + len - 4, ".exe")) {
            cut_last(value);
        }
        snprintf(out, n, "%s", value[0] == '"' ? value + 1 : value);
        ok = 1;
    }
    RegCloseKey(h);
    return ok;
}

/* Program Files as this Windows names it ("Arquivos de programas" ...). */
static void program_files(char *out, size_t n)
{
    HKEY h;
    DWORD len = (DWORD)n, type;

    snprintf(out, n, "C:\\Program Files");
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion", 0,
                      KEY_READ, &h) == ERROR_SUCCESS) {
        if (RegQueryValueExA(h, "ProgramFilesDir", NULL, &type, (BYTE *)out, &len) != ERROR_SUCCESS) {
            snprintf(out, n, "C:\\Program Files");
        }
        RegCloseKey(h);
    }
}

/* Is `dir` the game: there, and with its marker file in it? */
static int is_game(const Fix *f, const char *dir)
{
    char m[MAX_PATH];
    if (!is_dir(dir)) {
        return 0;
    }
    if (!f->marker[0]) {
        return 1;
    }
    join(m, sizeof m, dir, f->marker);
    return exists(m);
}

static void find_game(Fix *f)
{
    char key[16], spec[MAX_PATH], dir[MAX_PATH], pf[MAX_PATH];
    int i;

    f->dir[0] = 0;
    for (i = 1; i <= MAXFIND; i++) {
        sprintf(key, "Reg%d", i);
        ini_get(f->id, key, spec, sizeof spec);
        if (spec[0] && from_registry(spec, dir, sizeof dir) && is_game(f, dir)) {
            snprintf(f->dir, sizeof f->dir, "%s", dir);
            return;
        }
    }
    program_files(pf, sizeof pf);
    for (i = 1; i <= MAXFIND; i++) {
        sprintf(key, "Dir%d", i);
        ini_get(f->id, key, spec, sizeof spec);
        if (!spec[0]) {
            continue;
        }
        if (spec[1] == ':') {
            snprintf(dir, sizeof dir, "%s", spec);
        } else {
            join(dir, sizeof dir, pf, spec);
        }
        if (is_game(f, dir)) {
            snprintf(f->dir, sizeof f->dir, "%s", dir);
            return;
        }
    }
}

/* The source on the disc and the destination in the game, of copy `i`;
 * 0 when the destination's folder is not there (nothing to do). */
static int copy_paths(const Fix *f, int i, char *src, char *dst)
{
    char folder[MAX_PATH], sub[MAX_PATH];

    snprintf(sub, sizeof sub, "%s\\%s", f->id, f->src[i]);
    join(src, MAX_PATH, here, sub);
    join(dst, MAX_PATH, f->dir, f->dst[i]);
    snprintf(folder, sizeof folder, "%s", dst);
    cut_last(folder);
    return is_dir(folder);
}

static void update_state(Fix *f)
{
    char src[MAX_PATH], dst[MAX_PATH];
    int i, want = 0, have = 0;

    find_game(f);
    if (!f->dir[0]) {
        f->state = ST_ABSENT;
        return;
    }
    for (i = 0; i < f->ncopy; i++) {
        if (copy_paths(f, i, src, dst)) {
            want++;
            have += same_file(src, dst);
        }
    }
    f->state = want == 0 ? ST_NOTHING : have == 0 ? ST_OFF : have < want ? ST_PARTLY : ST_ON;
}

static void load(void)
{
    char key[16], line[MAX_PATH * 2], *comma;
    int i, j;

    GetModuleFileNameA(NULL, here, sizeof here);
    cut_last(here);
    join(ini, sizeof ini, here, "FIXES.INI");
    nfix = 0;
    for (i = 1; nfix < MAXFIX && i <= MAXFIX; i++) {
        Fix *f = &fixes[nfix];
        sprintf(key, "%d", i);
        memset(f, 0, sizeof *f);
        ini_get("fixes", key, f->id, sizeof f->id);
        if (!f->id[0]) {
            break;
        }
        ini_get(f->id, "Name", f->name, sizeof f->name);
        ini_get(f->id, "What", f->what, sizeof f->what);
        ini_get(f->id, "Marker", f->marker, sizeof f->marker);
        if (!f->name[0]) {
            strcpy(f->name, f->id); /* an id is 32 bytes, a name 128 */
        }
        for (j = 1; j <= MAXCOPY; j++) {
            sprintf(key, "Copy%d", j);
            ini_get(f->id, key, line, sizeof line);
            comma = strchr(line, ',');
            if (!line[0] || !comma) {
                continue;
            }
            *comma = 0;
            snprintf(f->src[f->ncopy], MAX_PATH, "%s", line);
            snprintf(f->dst[f->ncopy], MAX_PATH, "%s", comma + 1);
            f->ncopy++;
        }
        update_state(f);
        nfix++;
    }
}

/* Apply one fix. 0, or the number of copies that failed. */
static int apply(Fix *f)
{
    char src[MAX_PATH], dst[MAX_PATH], orig[MAX_PATH + 16];
    int i, failed = 0;

    for (i = 0; i < f->ncopy; i++) {
        if (!copy_paths(f, i, src, dst) || same_file(src, dst)) {
            continue;
        }
        snprintf(orig, sizeof orig, "%s.2ksbox-orig", dst);
        if (exists(dst) && !exists(orig)) {
            /* the game's own file, kept for Undo */
            SetFileAttributesA(dst, FILE_ATTRIBUTE_NORMAL);
            if (!MoveFileA(dst, orig)) {
                say("%s: cannot keep %s (error %lu)\n", f->id, dst, GetLastError());
                failed++;
                continue;
            }
        }
        SetFileAttributesA(dst, FILE_ATTRIBUTE_NORMAL);
        if (!CopyFileA(src, dst, FALSE)) {
            say("%s: cannot copy %s to %s (error %lu)\n", f->id, src, dst, GetLastError());
            failed++;
            continue;
        }
        /* from a CD it arrives read-only, and Undo could not delete it */
        SetFileAttributesA(dst, FILE_ATTRIBUTE_NORMAL);
        say("%s: %s -> %s\n", f->id, src, dst);
    }
    update_state(f);
    return failed;
}

static int undo(Fix *f)
{
    char src[MAX_PATH], dst[MAX_PATH], orig[MAX_PATH + 16];
    int i, failed = 0;

    for (i = 0; i < f->ncopy; i++) {
        if (!copy_paths(f, i, src, dst)) {
            continue;
        }
        snprintf(orig, sizeof orig, "%s.2ksbox-orig", dst);
        if (same_file(src, dst)) {
            SetFileAttributesA(dst, FILE_ATTRIBUTE_NORMAL);
            if (!DeleteFileA(dst)) {
                say("%s: cannot remove %s (error %lu)\n", f->id, dst, GetLastError());
                failed++;
                continue;
            }
            say("%s: removed %s\n", f->id, dst);
        }
        if (exists(orig) && !exists(dst)) {
            if (MoveFileA(orig, dst)) {
                say("%s: put back %s\n", f->id, dst);
            } else {
                failed++;
            }
        }
    }
    update_state(f);
    return failed;
}

/* ------------------------------------------------------------------ window */

enum { ID_LIST = 100, ID_APPLY, ID_UNDO, ID_REFRESH, ID_CLOSE };
static HWND wnd, list, info, b_apply, b_undo;

static void gui_fill(void)
{
    int sel = (int)SendMessageA(list, LB_GETCURSEL, 0, 0), i;
    char line[256];

    SendMessageA(list, LB_RESETCONTENT, 0, 0);
    for (i = 0; i < nfix; i++) {
        snprintf(line, sizeof line, "%s: %s", fixes[i].name, state_name[fixes[i].state]);
        SendMessageA(list, LB_ADDSTRING, 0, (LPARAM)line);
    }
    if (nfix == 0) {
        SendMessageA(list, LB_ADDSTRING, 0, (LPARAM)"No fixes on this disc (FIXES.INI not found).");
    }
    SendMessageA(list, LB_SETCURSEL, sel >= 0 && sel < nfix ? sel : 0, 0);
}

static void gui_show(void)
{
    int sel = (int)SendMessageA(list, LB_GETCURSEL, 0, 0);
    char text[1024];
    const Fix *f = sel >= 0 && sel < nfix ? &fixes[sel] : NULL;

    if (!f) {
        SetWindowTextA(info, "");
        EnableWindow(b_apply, FALSE);
        EnableWindow(b_undo, FALSE);
        return;
    }
    if (f->dir[0]) {
        snprintf(text, sizeof text, "%s\r\n\r\nInstalled in %s", f->what, f->dir);
    } else {
        snprintf(text, sizeof text, "%s\r\n\r\nThis game is not installed in this machine.", f->what);
    }
    SetWindowTextA(info, text);
    EnableWindow(b_apply, f->state == ST_OFF || f->state == ST_PARTLY);
    EnableWindow(b_undo, f->state == ST_ON || f->state == ST_PARTLY);
}

static LRESULT CALLBACK gui_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    int sel;

    switch (msg) {
    case WM_SETFOCUS:
        SetFocus(list);
        return 0;
    case WM_COMMAND:
        sel = (int)SendMessageA(list, LB_GETCURSEL, 0, 0);
        switch (LOWORD(wp)) {
        case ID_LIST:
            if (HIWORD(wp) == LBN_SELCHANGE) {
                gui_show();
            }
            return 0;
        case IDOK:
        case ID_APPLY:
            if (sel >= 0 && sel < nfix && apply(&fixes[sel])) {
                MessageBoxA(w, "Some files could not be copied. GAMEFIX.LOG in C:\\2KSBOX says which.",
                            "Game fixes", MB_ICONWARNING);
            }
            gui_fill();
            gui_show();
            return 0;
        case ID_UNDO:
            if (sel >= 0 && sel < nfix) {
                undo(&fixes[sel]);
            }
            gui_fill();
            gui_show();
            return 0;
        case ID_REFRESH:
            for (sel = 0; sel < nfix; sel++) {
                update_state(&fixes[sel]);
            }
            gui_fill();
            gui_show();
            return 0;
        case IDCANCEL:
        case ID_CLOSE:
            DestroyWindow(w);
            return 0;
        }
        break;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static HWND button(const char *text, int id, int x, int y, HFONT font, int def)
{
    HWND b = CreateWindowA("BUTTON", text,
                           WS_CHILD | WS_VISIBLE | WS_TABSTOP | (def ? BS_DEFPUSHBUTTON : BS_PUSHBUTTON),
                           x, y, 90, 24, wnd, (HMENU)(INT_PTR)id, NULL, NULL);
    SendMessageA(b, WM_SETFONT, (WPARAM)font, TRUE);
    return b;
}

static int run_gui(void)
{
    WNDCLASSA wc;
    HFONT font = (HFONT)GetStockObject(DEFAULT_GUI_FONT);
    MSG m;

    /* Common Controls 6 (the manifest, gamefix.manifest): XP's look */
    InitCommonControls();
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = gui_proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hIcon = LoadIcon(NULL, IDI_APPLICATION);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "GamefixWindow";
    if (!RegisterClassA(&wc)) {
        return 1;
    }
    wnd = CreateWindowA("GamefixWindow", "2ksbox game fixes",
                        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                        CW_USEDEFAULT, CW_USEDEFAULT, 520, 360, NULL, NULL, wc.hInstance, NULL);
    if (!wnd) {
        return 1;
    }
    list = CreateWindowA("LISTBOX", NULL,
                         WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOTIFY,
                         8, 8, 390, 150, wnd, (HMENU)(INT_PTR)ID_LIST, NULL, NULL);
    SendMessageA(list, WM_SETFONT, (WPARAM)font, TRUE);
    info = CreateWindowA("STATIC", "", WS_CHILD | WS_VISIBLE, 8, 166, 490, 120, wnd, NULL, NULL, NULL);
    SendMessageA(info, WM_SETFONT, (WPARAM)font, TRUE);
    b_apply = button("&Apply", ID_APPLY, 406, 8, font, 1);
    b_undo = button("&Undo", ID_UNDO, 406, 40, font, 0);
    button("&Refresh", ID_REFRESH, 406, 72, font, 0);
    button("&Close", ID_CLOSE, 406, 294, font, 0);
    gui_fill();
    gui_show();
    ShowWindow(wnd, SW_SHOWNORMAL);
    UpdateWindow(wnd);
    SetFocus(list);
    while (GetMessageA(&m, NULL, 0, 0) > 0) {
        if (!IsDialogMessageA(wnd, &m)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
    }
    return 0;
}

/* ---------------------------------------------------------------- verbs */

static void usage(void)
{
    say("usage: GAMEFIX [/LIST | /APPLY <id>|ALL | /UNDO <id>|ALL]\n");
}

int main(int argc, char **argv)
{
    int i, failed = 0, matched = 0;

    lg = guest_log_open("GAMEFIX.LOG", "w");
    load();
    if (lg) {
        fprintf(lg, "GAMEFIX: %d fixes from %s\n", nfix, ini);
    }
    if (argc < 2) {
        return run_gui();
    }
    if (!stricmp(argv[1], "/LIST")) {
        for (i = 0; i < nfix; i++) {
            say("%s\t%s\t%s\n", fixes[i].id, state_name[fixes[i].state], fixes[i].dir);
        }
        return 0;
    }
    if ((!stricmp(argv[1], "/APPLY") || !stricmp(argv[1], "/UNDO")) && argc >= 3) {
        int doing_apply = !stricmp(argv[1], "/APPLY"), all = !stricmp(argv[2], "ALL");
        for (i = 0; i < nfix; i++) {
            Fix *f = &fixes[i];
            if (!all && stricmp(argv[2], f->id)) {
                continue;
            }
            matched++;
            if (f->state == ST_ABSENT || f->state == ST_NOTHING) {
                if (!all) {
                    say("%s: %s\n", f->id, state_name[f->state]);
                }
                continue;
            }
            failed += doing_apply ? apply(f) : undo(f);
            say("%s\t%s\t%s\n", f->id, state_name[f->state], f->dir);
        }
        if (!matched) {
            say("no fix called %s\n", argv[2]);
            return 2;
        }
        return failed ? 1 : 0;
    }
    usage();
    return 2;
}
