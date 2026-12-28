/* bgpal5: a palette of 256 entries that a program always selects with
   bForceBackground, as Hell Cab (1993) does, with SetSystemPaletteUse and
   UnrealizeObject between its realizations. See README.md. Each case runs
   in a process of its own, after a mode of 16 bits a pixel and back, so no
   program's palette is in front. Writes C:\PRB\BGPAL5.TXT. */
#define BGPAL4
#include <intrin.h>
#include "bgpal3.c"

/* What the screen shows: the entries of the DAC, 6 bits a channel, that
   have the probe's colours, as runs of one set. Windows 98 lets a program
   read ports 3C7h and 3C9h. */
static void dac(void)
{
    static BYTE d[256][3];
    char buf[80];
    int i, c, first = 0, count = 0;
    __outbyte(0x3C7, 0);
    for (i = 0; i < 256; i++)
        for (c = 0; c < 3; c++)
            d[i][c] = __inbyte(0x3C9) & 63;
    put("    dac  ");
    for (i = 0; i < 256; i++) {
        if (i < 255 && d[i][2] == 0x5a >> 2 && d[i + 1][2] == 0x5a >> 2 &&
            d[i + 1][1] == d[i][1] &&
            (d[i + 1][0] == d[i][0] || d[i + 1][0] == d[i][0] + 1))
            continue;
        if (d[first][2] == 0x5a >> 2 && ++count <= 12) {
            wsprintfA(buf, " %d-%d=%02x:%d", first, i, d[first][1] << 2,
                      d[first][0] << 2);
            put(buf);
        }
        first = i + 1;
    }
    wsprintfA(buf, " (%d)\r\n", count);
    put(buf);
}

/* Whose colours the whole system palette holds: the runs of entries of one
   set, how many entries have none of the probe's colours, and how many of
   0 to 9 and 246 to 255 have their static colour. Then the DAC's. */
static void whole(void)
{
    char buf[80];
    HDC dc = GetDC(NULL);
    int i, first = 0, count = 0, others = 0, statics = 0;
    PALETTEENTRY e[20];
    GetSystemPaletteEntries(dc, 0, 256, sys);
    ReleaseDC(NULL, dc);
    put("    whole");
    for (i = 0; i < 256; i++) {
        if (i < 255 && sys[i].peBlue == 0x5a && sys[i + 1].peBlue == 0x5a &&
            sys[i + 1].peGreen == sys[i].peGreen &&
            sys[i + 1].peRed == (BYTE)(sys[i].peRed + 1))
            continue;
        if (sys[first].peBlue != 0x5a) {
            others++;
        } else if (++count <= 12) {
            wsprintfA(buf, " %d-%d=%02x:%d", first, i, sys[first].peGreen,
                      sys[first].peRed);
            put(buf);
        }
        first = i + 1;
    }
    GetPaletteEntries(GetStockObject(DEFAULT_PALETTE), 0, 20, e);
    for (i = 0; i < 20; i++) {
        PALETTEENTRY *is = &sys[i < 10 ? i : i + 236];
        if (is->peRed == e[i].peRed && is->peGreen == e[i].peGreen &&
            is->peBlue == e[i].peBlue)
            statics++;
    }
    wsprintfA(buf, " (%d), others %d, static %d\r\n", count, others, statics);
    put(buf);
    dac();
}

/* Whether black and white have the palette's flags too. */
static int flags_on_all;

/* The colours of `tag` in the entries 1 to 254 of `lp`, with black and
   white at its ends. */
static void colors256(int tag, BYTE flags)
{
    int i;
    lp.ver = 0x300;
    lp.n = 256;
    memset(lp.e, 0, sizeof(lp.e));
    for (i = 1; i < 255; i++)
        color(&lp.e[i], i, tag, flags);
    lp.e[255].peRed = lp.e[255].peGreen = lp.e[255].peBlue = 255;
    if (flags_on_all)
        lp.e[0].peFlags = lp.e[255].peFlags = flags;
}

/* Whether to draw in every way there is. */
static int all_ways;

/* Realize `p` with bForceBackground, or without it for `fore`: in a memory
   DC, or in the window's with what it draws as. */
static void realize(const char *what, HWND w, HPALETTE p, int memory, int fore)
{
    char buf[120];
    HDC win = GetDC(w), dc = memory ? CreateCompatibleDC(win) : win;
    HPALETTE old = SelectPalette(dc, p, !fore);
    UINT r;
    changed = 0;
    r = RealizePalette(dc);
    wsprintfA(buf, "  %s: realize %u\r\n", what, r);
    put(buf);
    whole();
    if (!memory) {
        window(w, dc, p, 256);
        if (all_ways)
            more(w, dc, p, 256);
        ddb(p, 256);
    }
    SelectPalette(dc, old, TRUE);
    if (memory)
        DeleteDC(dc);
    ReleaseDC(w, win);
    pump();
    say("changed", changed);
}

static void use(HWND w, UINT value)
{
    HDC dc = GetDC(w);
    say("SetSystemPaletteUse", SetSystemPaletteUse(dc, value));
    ReleaseDC(w, dc);
    whole();
}

/* AnimatePalette with `p` in no DC, and again, with its last 20 entries
   left alone, while the window's DC has it. */
static void animate(HPALETTE p, int tag, BYTE flags, int fore)
{
    HDC dc;
    HPALETTE old;
    colors256(tag, flags);
    say("AnimatePalette", AnimatePalette(p, 1, 254, &lp.e[1]));
    whole();
    dc = GetDC(owner);
    old = SelectPalette(dc, p, !fore);
    say("AnimatePalette, selected", AnimatePalette(p, 1, 234, &lp.e[1]));
    whole();
    SelectPalette(dc, old, TRUE);
    ReleaseDC(owner, dc);
}

/* The cases: whether UnrealizeObject and SetSystemPaletteUse are called,
   whether the palette is selected without bForceBackground, its flags, how
   many colours another palette in front has, and whether SetSysColors is
   called, which makes the shell paint, with a palette of its own. With
   `between`, a palette of 10 colours is realized behind before each
   realization that follows SetSystemPaletteUse. With `once`, UnrealizeObject
   is called only after the first SetSystemPaletteUse, so the palette has a
   map from SYSPAL_NOSTATIC when the static colours come back. With `all`,
   black and white have the flags too, as in Iron Helix. */
static const struct {
    const char *name;
    int nostatic, unrealize, fore, flags, other, colors, between, once, all;
} kinds[] = {
    {"as Hell Cab", 1, 1, 0, 1, 0, 1},
    {"no SetSysColors", 1, 1, 0, 1, 0},
    {"no UnrealizeObject", 1, 0, 0, 1, 0},
    {"no SetSystemPaletteUse", 0, 1, 0, 1, 0},
    {"no flags", 1, 1, 0, 0, 0},
    {"no flags, no SetSystemPaletteUse", 0, 1, 0, 0, 0},
    {"flags 5", 1, 1, 0, 5, 0},
    {"without bForceBackground", 1, 1, 1, 1, 0},
    {"behind another palette of 100", 1, 1, 0, 1, 100},
    {"behind another palette of 236", 1, 1, 0, 1, 236},
    {"behind another of 100, no SetSystemPaletteUse", 0, 1, 0, 1, 100},
    {"behind another of 236, no flags", 1, 1, 0, 0, 236},
    {"no UnrealizeObject, another between", 1, 0, 0, 1, 0, 0, 1},
    {"in front, no UnrealizeObject", 1, 0, 1, 1, 0},
    {"in front, no UnrealizeObject, no flags", 1, 0, 1, 0, 0},
    {"in front, no UnrealizeObject, another between", 1, 0, 1, 0, 0, 0, 1},
    {"UnrealizeObject once", 1, 1, 0, 1, 0, 0, 0, 1},
    {"UnrealizeObject once, another between", 1, 1, 0, 1, 0, 0, 1, 1},
    {"in front, UnrealizeObject once", 1, 1, 1, 1, 0, 0, 0, 1},
    {"in front, UnrealizeObject once, another between", 1, 1, 1, 1, 0, 0, 1, 1},
    {"in front, flags on all 256", 1, 1, 1, 1, 0, 0, 0, 0, 1},
    {"flags on all 256", 1, 1, 0, 1, 0, 0, 0, 0, 1},
};

/* Realize 10 colours of `tag` behind, and delete their palette. */
static void between(int tag)
{
    HPALETTE q = make(10, tag, 0, 0);
    realize("another, memory DC", owner, q, 1, 0);
    DeleteObject(q);
}

static void run(int k)
{
    char buf[120];
    BYTE f = (BYTE)kinds[k].flags;
    HPALETTE p, a = 0;
    INT which = COLOR_BTNFACE;
    COLORREF was;
    int again = kinds[k].unrealize && !kinds[k].once;
    wsprintfA(buf, "%s, flags %d\r\n", kinds[k].name, f);
    put(buf);
    all_ways = !again;
    flags_on_all = kinds[k].all;
    mode(16, 640, 480);
    mode(8, 640, 480);
    whole();
    if (kinds[k].other)
        a = begin("the other one", kinds[k].other, 0);
    else
        front(owner);
    colors256(0x11, f);
    p = CreatePalette((LOGPALETTE *)&lp);
    realize("memory DC", owner, p, 1, kinds[k].fore);
    realize("window", owner, p, 0, kinds[k].fore);
    if (f & PC_RESERVED)
        animate(p, 0x22, f, kinds[k].fore);
    if (kinds[k].nostatic)
        use(owner, SYSPAL_NOSTATIC);
    if (kinds[k].colors) {
        was = GetSysColor(which);
        SetSysColors(1, &which, &was);
    }
    if (kinds[k].unrealize)
        say("UnrealizeObject", UnrealizeObject(p));
    whole();
    if (kinds[k].between)
        between(0x44);
    realize("window after that", owner, p, 0, kinds[k].fore);
    if (f & PC_RESERVED)
        animate(p, 0x33, f, kinds[k].fore);
    realize("window again", owner, p, 0, kinds[k].fore);
    if (again) {
        say("UnrealizeObject", UnrealizeObject(p));
        realize("window, unrealized again", owner, p, 0, kinds[k].fore);
    }
    if (kinds[k].nostatic) {
        use(owner, SYSPAL_STATIC);
        if (again)
            say("UnrealizeObject", UnrealizeObject(p));
        if (kinds[k].between)
            between(0x55);
        realize("window, static colours back", owner, p, 0, kinds[k].fore);
        if (!again) {
            use(owner, SYSPAL_NOSTATIC);
            if (kinds[k].between)
                between(0x66);
            realize("window, no static colours again", owner, p, 0,
                    kinds[k].fore);
            if (f & PC_RESERVED)
                animate(p, 0x77, f, kinds[k].fore);
            use(owner, SYSPAL_STATIC);
        }
    }
    DeleteObject(p);
    if (a)
        DeleteObject(a);
}

/* Each of `cases` cases in a process of its own, and in that one `run_case`,
   with the dialog shown where `two` says so. */
static void entry(const char *log, int cases, void (*run_case)(int),
                  int (*two)(int))
{
    WNDCLASSA wc;
    char buf[MAX_PATH + 8], path[MAX_PATH];
    const char *arg = GetCommandLineA();
    int i, n = lstrlenA(arg), k = -1;

    if (n > 2 && arg[n - 2] == '-')
        k = arg[n - 1] - 'a';
    out = CreateFileA(log, GENERIC_WRITE,
                      FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                      k < 0 ? CREATE_ALWAYS : OPEN_EXISTING, 0, NULL);
    if (k < 0) {
        wsprintfA(buf, "Windows %08lx\r\n", GetVersion());
        put(buf);
        GetModuleFileNameA(NULL, path, MAX_PATH);
        for (i = 0; i < cases; i++) {
            STARTUPINFOA si;
            PROCESS_INFORMATION pi;
            memset(&si, 0, sizeof(si));
            si.cb = sizeof(si);
            wsprintfA(buf, "%s -%c", path, 'a' + i);
            if (!CreateProcessA(NULL, buf, NULL, NULL, FALSE, 0, NULL, NULL,
                                &si, &pi)) {
                put("NO CHILD\r\n");
                break;
            }
            WaitForSingleObject(pi.hProcess, 120000);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            SetFilePointer(out, 0, NULL, FILE_END);
        }
        put("done\r\n");
        CloseHandle(out);
        ExitProcess(0);
    }
    SetFilePointer(out, 0, NULL, FILE_END);
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "bgpal";
    RegisterClassA(&wc);
    owner = CreateWindowA("bgpal", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 20, 400, 130, NULL, NULL, wc.hInstance, NULL);
    dialog = CreateWindowA("bgpal", "dialog", WS_POPUP | WS_CAPTION |
                           (two(k) ? WS_VISIBLE : 0),
                           20, 160, 400, 130, owner, NULL, wc.hInstance, NULL);
    other = owner;
    pump();
    run_case(k);
    CloseHandle(out);
    ExitProcess(0);
}

#ifndef BGPAL6
static int two(int k)
{
    return kinds[k].other;
}

void __stdcall start(void)
{
    entry("C:\\PRB\\BGPAL5.TXT", sizeof(kinds) / sizeof(kinds[0]), run, two);
}
#endif
