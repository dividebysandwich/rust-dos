/* BLT16.EXE and BLT32.EXE: how long GDI's blits take. For each case,
   half a second twice of the same call, logging the calls made, the
   time a call took, what the last call returned and a pixel of the
   destination after it: BitBlt (SRCCOPY) from a bitmap of the display's
   format in a memory DC to a window, from one such bitmap to another,
   from the window to a bitmap and to itself, SRCINVERT and from a
   monochrome bitmap to the window, StretchBlt to the window at 1:1 and
   twice the size, blits that draw nothing (one the clip hides, to the
   window and to a bitmap, a PatBlt the clip hides, an empty one), and
   PatBlt to the window and to a bitmap, at several sizes. The first
   case (`timer`) makes no call: the time of the loop itself, with its
   timeGetTime, which fit.py takes off the others. The first blit runs
   again at the end, as a check that the machine's state didn't drift,
   and the game-like loop of fixtures/probe-gdi-upload's cal.c
   (`bench`) gives the CPU's speed. Logs C:\BLT.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L
#define MAX_CALLS 200000L

static HFILE log_file;

enum kind {
    TIMER,
    TO_WINDOW,
    TO_MEMORY,
    FROM_WINDOW,
    WITHIN_WINDOW,
    INVERT,
    MONO,
    STRETCH,
    HIDDEN,
    HIDDEN_MEMORY,
    HIDDEN_PAT,
    EMPTY,
    PAT_FILL,
    PAT_MEMORY
};
static const char *kinds[] = {"timer",  "window", "memory",        "from_window", "within",
                              "invert", "mono",   "stretch",       "hidden",      "hidden_memory",
                              "hidden_pattern",   "empty",         "pattern",     "pattern_memory"};

/* StretchBlt's source is w / stretch by h / stretch. */
static const struct {
    enum kind kind;
    int w, h, stretch;
} cases[] = {
    {TIMER, 0, 0, 1},           {TO_WINDOW, 1, 1, 1},        {TO_WINDOW, 64, 64, 1},
    {TO_WINDOW, 416, 158, 1},   {TO_WINDOW, 208, 316, 1},    {TO_WINDOW, 640, 480, 1},
    {TO_MEMORY, 1, 1, 1},       {TO_MEMORY, 64, 64, 1},      {TO_MEMORY, 416, 158, 1},
    {TO_MEMORY, 208, 316, 1},   {TO_MEMORY, 640, 480, 1},    {FROM_WINDOW, 1, 1, 1},
    {FROM_WINDOW, 64, 64, 1},   {FROM_WINDOW, 416, 158, 1},  {FROM_WINDOW, 640, 480, 1},
    {WITHIN_WINDOW, 1, 1, 1},   {WITHIN_WINDOW, 64, 64, 1},  {WITHIN_WINDOW, 416, 158, 1},
    {INVERT, 64, 64, 1},        {INVERT, 416, 158, 1},       {MONO, 64, 64, 1},
    {MONO, 416, 158, 1},        {STRETCH, 416, 158, 1},      {STRETCH, 416, 158, 2},
    {HIDDEN, 64, 64, 1},        {HIDDEN_MEMORY, 64, 64, 1},  {HIDDEN_PAT, 64, 64, 1},
    {EMPTY, 0, 0, 1},           {PAT_FILL, 1, 1, 1},         {PAT_FILL, 416, 158, 1},
    {PAT_FILL, 640, 480, 1},    {PAT_MEMORY, 1, 1, 1},       {PAT_MEMORY, 416, 158, 1},
    {TO_WINDOW, 1, 1, 1},
};

static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
}

static void pump(void)
{
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessage(&m);
    }
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(w, m, wp, lp);
}

/* cal.c's bench: passes a ms of a game-like loop, which give the CPU's
   speed in instructions a ms (fixtures/probe-gdi-upload/costs.py). The
   Win16 build leaves out its float multiply: Windows 98 SE refuses to
   start a Win16 program that the Open Watcom 2.0 beta of October 2026
   built with floating point, with the emulator (WIN87EM) or with 8087
   instructions ("Access to the specified device, path, or file is
   denied"), and its Win16 passes don't give the CPU's speed anyway. */
static volatile long sink;
#ifdef _WIN32
static volatile float fsink;
#endif
static long sines[256];
static long out_xy[128];
static void bench(void)
{
    long x, y, z, rx, rz, sx;
    unsigned k, a = 0;
    unsigned long passes = 0;
#ifdef _WIN32
    float f = 1.0f;
#endif
    DWORD start, elapsed;
    char line[100];
    for (k = 0; k < 256; ++k)
        sines[k] = (long)((k < 128 ? (long)k * (128 - k) : -(long)(k - 128) * (256 - k)) * 16L);
    start = timeGetTime();
    do {
        for (k = 0; k < 64; ++k) {
            x = (long)k << 12;
            y = (long)(k * 3) << 10;
            z = 0x40000L + ((long)k << 11);
            rx = x + (sines[(a + k) & 255] >> 4);
            rz = z + (sines[(a + k + 64) & 255] >> 4);
            sx = rx / ((rz >> 8) | 1);
            out_xy[(k * 2) & 127] = sx;
            out_xy[(k * 2 + 1) & 127] = y / ((rz >> 8) | 1);
#ifdef _WIN32
            if ((k & 7) == 0)
                f *= 1.0001f;
#endif
        }
        ++a;
        ++passes;
        elapsed = timeGetTime() - start;
    } while (elapsed < 2000);
    sink = out_xy[a & 127];
#ifdef _WIN32
    fsink = f;
#endif
    wsprintf(line, "bench passes=%lu ms=%lu\r\n", passes, elapsed);
    say(line);
}

static HDC wdc, src, dst, mono;

/* One call of case `c`; returns what it returned. */
static BOOL one(unsigned c)
{
    int w = cases[c].w, h = cases[c].h, k = cases[c].stretch;
    switch (cases[c].kind) {
    case TIMER:
        return TRUE;
    case TO_WINDOW:
        return BitBlt(wdc, 0, 0, w, h, src, 0, 0, SRCCOPY);
    case TO_MEMORY:
        return BitBlt(dst, 0, 0, w, h, src, 0, 0, SRCCOPY);
    case FROM_WINDOW:
        return BitBlt(dst, 0, 0, w, h, wdc, 0, 0, SRCCOPY);
    case WITHIN_WINDOW:
        return BitBlt(wdc, 0, 0, w, h, wdc, 200, 300, SRCCOPY);
    case INVERT:
        return BitBlt(wdc, 0, 0, w, h, src, 0, 0, SRCINVERT);
    case MONO:
        return BitBlt(wdc, 0, 0, w, h, mono, 0, 0, SRCCOPY);
    case STRETCH:
        return StretchBlt(wdc, 0, 0, w, h, src, 0, 0, w / k, h / k, SRCCOPY);
    case HIDDEN:
        return BitBlt(wdc, 2000, 2000, w, h, src, 0, 0, SRCCOPY);
    case HIDDEN_MEMORY:
        return BitBlt(dst, 2000, 2000, w, h, src, 0, 0, SRCCOPY);
    case HIDDEN_PAT:
        return PatBlt(wdc, 2000, 2000, w, h, PATCOPY);
    case EMPTY:
        return BitBlt(wdc, 0, 0, 0, 0, src, 0, 0, SRCCOPY);
    case PAT_FILL:
        return PatBlt(wdc, 0, 0, w, h, PATCOPY);
    case PAT_MEMORY:
        return PatBlt(dst, 0, 0, w, h, PATCOPY);
    }
    return FALSE;
}

/* The destination of case `c`, for its pixel. */
static HDC target(unsigned c)
{
    switch (cases[c].kind) {
    case TO_MEMORY:
    case FROM_WINDOW:
    case HIDDEN_MEMORY:
    case PAT_MEMORY:
        return dst;
    default:
        return wdc;
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    HDC screen;
    HBITMAP a, b, m;
    BOOL returned = FALSE;
    RECT r;
    char line[160];
    DWORD start, elapsed;
    unsigned long calls;
    unsigned c, rep, i;
    (void)previous;
    (void)cmd;
    (void)show;

    log_file = _lcreat("C:\\BLT.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "BltProbe";
    RegisterClass(&wc);
    window = CreateWindow("BltProbe", "blt", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();
    /* Above whatever Windows showed at its start, such as its welcome
       window, so that no other window clips the blits. */
    SetWindowPos(window, HWND_TOPMOST, 0, 0, 640, 480, SWP_SHOWWINDOW);
    UpdateWindow(window);
    pump();
    timeBeginPeriod(1);

    screen = GetDC(NULL);
    wdc = GetDC(window);
    src = CreateCompatibleDC(screen);
    dst = CreateCompatibleDC(screen);
    a = CreateCompatibleBitmap(screen, 640, 480);
    b = CreateCompatibleBitmap(screen, 640, 480);
    mono = CreateCompatibleDC(screen);
    m = CreateBitmap(640, 480, 1, 1, NULL);
    if (!a || !b || !m) {
        say("bitmap failed\r\n");
        return 5;
    }
    SelectObject(src, a);
    SelectObject(dst, b);
    SelectObject(mono, m);
    PatBlt(mono, 0, 0, 640, 480, WHITENESS);
    PatBlt(mono, 0, 0, 640, 240, BLACKNESS);
    /* Stripes of the stock brushes, so the bitmaps aren't one color. */
    for (i = 0; i < 48; ++i) {
        SetRect(&r, 0, i * 10, 640, i * 10 + 10);
        FillRect(src, &r, (HBRUSH)GetStockObject(i % 5));
        FillRect(dst, &r, (HBRUSH)GetStockObject((i + 2) % 5));
    }
    SelectObject(wdc, GetStockObject(GRAY_BRUSH));
    SelectObject(dst, GetStockObject(GRAY_BRUSH));
#ifdef _WIN32
    say("interface=win32\r\n");
#else
    say("interface=win16\r\n");
#endif
    wsprintf(line, "desktop=%ux%u bpp=%u rastercaps=%04x\r\n", GetDeviceCaps(screen, HORZRES),
            GetDeviceCaps(screen, VERTRES),
            GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES),
            GetDeviceCaps(screen, RASTERCAPS));
    say(line);
    bench();
    for (c = 0; c < sizeof(cases) / sizeof(cases[0]); ++c) {
        for (rep = 0; rep < 2; ++rep) {
            one(c);
            pump();
            calls = 0;
            start = timeGetTime();
            do {
                returned = one(c);
                ++calls;
                elapsed = timeGetTime() - start;
            } while (elapsed < TARGET_MS && calls < MAX_CALLS);
            wsprintf(line, "%s_%dx%d", (LPSTR)kinds[cases[c].kind], cases[c].w, cases[c].h);
            say(line);
            if (cases[c].stretch != 1) {
                wsprintf(line, "_from_%dx%d", cases[c].w / cases[c].stretch,
                        cases[c].h / cases[c].stretch);
                say(line);
            }
            wsprintf(line, " rep=%u calls=%lu ms=%lu ns_per_call=%lu returned=%d pixel=%08lx\r\n",
                    rep, calls, elapsed, elapsed * 1000000UL / calls, (int)returned,
                    (unsigned long)GetPixel(target(c), 0, 0));
            say(line);
        }
    }
    bench();
    say("done\r\n");
    DeleteDC(src);
    DeleteDC(dst);
    DeleteDC(mono);
    DeleteObject(m);
    DeleteObject(a);
    DeleteObject(b);
    ReleaseDC(window, wdc);
    ReleaseDC(NULL, screen);
    _lclose(log_file);
    return 0;
}
