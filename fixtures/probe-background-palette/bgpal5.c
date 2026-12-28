/* bgpal5: a palette of 256 entries that a program always selects with
   bForceBackground, as Hell Cab (1993) does, with SetSystemPaletteUse and
   UnrealizeObject between its realizations. See README.md. Each case runs
   in a process of its own, after a mode of 16 bits a pixel and back, so no
   program's palette is in front. Writes C:\PRB\BGPAL5.TXT. */
#define BGPAL4
#include "bgpal3.c"

/* Whose colours the whole system palette holds: the runs of entries of one
   set, and how many entries have none of the probe's colours. */
static void whole(void)
{
    char buf[80];
    HDC dc = GetDC(NULL);
    int i, first = 0, count = 0, others = 0;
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
    wsprintfA(buf, " (%d), others %d\r\n", count, others);
    put(buf);
}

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
}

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

static void animate(HPALETTE p, int tag, BYTE flags)
{
    colors256(tag, flags);
    say("AnimatePalette", AnimatePalette(p, 1, 254, &lp.e[1]));
    whole();
}

/* The cases: whether UnrealizeObject and SetSystemPaletteUse are called,
   whether the palette is selected without bForceBackground, its flags, how
   many colours another palette in front has, and whether SetSysColors is
   called, which makes the shell paint, with a palette of its own. With
   `between`, a palette of 10 colours is realized behind before each
   realization that follows SetSystemPaletteUse. */
static const struct {
    const char *name;
    int nostatic, unrealize, fore, flags, other, colors, between;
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
    wsprintfA(buf, "%s, flags %d\r\n", kinds[k].name, f);
    put(buf);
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
        animate(p, 0x22, f);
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
        animate(p, 0x33, f);
    realize("window again", owner, p, 0, kinds[k].fore);
    if (kinds[k].unrealize) {
        say("UnrealizeObject", UnrealizeObject(p));
        realize("window, unrealized again", owner, p, 0, kinds[k].fore);
    }
    if (kinds[k].nostatic) {
        use(owner, SYSPAL_STATIC);
        if (kinds[k].unrealize)
            say("UnrealizeObject", UnrealizeObject(p));
        if (kinds[k].between)
            between(0x55);
        realize("window, static colours back", owner, p, 0, kinds[k].fore);
    }
    DeleteObject(p);
    if (a)
        DeleteObject(a);
}

void __stdcall start(void)
{
    WNDCLASSA wc;
    char buf[MAX_PATH + 8], path[MAX_PATH];
    const char *arg = GetCommandLineA();
    int i, n = lstrlenA(arg), k = -1;

    if (n > 2 && arg[n - 2] == '-')
        k = arg[n - 1] - 'a';
    out = CreateFileA("C:\\PRB\\BGPAL5.TXT", GENERIC_WRITE,
                      FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                      k < 0 ? CREATE_ALWAYS : OPEN_EXISTING, 0, NULL);
    if (k < 0) {
        wsprintfA(buf, "Windows %08lx\r\n", GetVersion());
        put(buf);
        GetModuleFileNameA(NULL, path, MAX_PATH);
        for (i = 0; i < sizeof(kinds) / sizeof(kinds[0]); i++) {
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
                           (kinds[k].other ? WS_VISIBLE : 0),
                           20, 160, 400, 130, owner, NULL, wc.hInstance, NULL);
    other = owner;
    pump();
    run(k);
    CloseHandle(out);
    ExitProcess(0);
}
