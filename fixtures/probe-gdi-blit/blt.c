/* BLT16.EXE and BLT32.EXE: how long GDI's blits take. For each case,
   half a second twice of the same call, logging the calls made and the
   time a call took: BitBlt (SRCCOPY) from a bitmap of the display's
   format in a memory DC to a window, from one such bitmap to another,
   from the window to itself, a blit to the window that its clip hides
   all of, and PatBlt to the window, at several sizes. The first case
   (`timer`) makes no call: the time of the loop itself, with its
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

enum kind { TIMER, TO_WINDOW, TO_MEMORY, WITHIN_WINDOW, HIDDEN, HIDDEN_MEMORY, PAT_FILL };
static const char *kinds[] = {"timer", "window", "memory", "within", "hidden", "hidden_memory", "pattern"};

static const struct {
    enum kind kind;
    int w, h;
} cases[] = {
    {TIMER, 0, 0},
    {TO_WINDOW, 1, 1},       {TO_WINDOW, 64, 64},     {TO_WINDOW, 416, 158},
    {TO_WINDOW, 208, 316},   {TO_WINDOW, 640, 480},   {TO_MEMORY, 1, 1},
    {TO_MEMORY, 64, 64},     {TO_MEMORY, 416, 158},   {TO_MEMORY, 640, 480},
    {WITHIN_WINDOW, 1, 1},   {WITHIN_WINDOW, 416, 158}, {HIDDEN, 64, 64},   {HIDDEN_MEMORY, 64, 64},
    {PAT_FILL, 1, 1},         {PAT_FILL, 416, 158},     {TO_WINDOW, 1, 1},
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

static HDC wdc, src, dst;

static void one(unsigned c)
{
    int w = cases[c].w, h = cases[c].h;
    switch (cases[c].kind) {
    case TIMER:
        break;
    case TO_WINDOW:
        BitBlt(wdc, 0, 0, w, h, src, 0, 0, SRCCOPY);
        break;
    case TO_MEMORY:
        BitBlt(dst, 0, 0, w, h, src, 0, 0, SRCCOPY);
        break;
    case WITHIN_WINDOW:
        BitBlt(wdc, 0, 0, w, h, wdc, 200, 300, SRCCOPY);
        break;
    case HIDDEN:
        BitBlt(wdc, 2000, 2000, w, h, src, 0, 0, SRCCOPY);
        break;
    case HIDDEN_MEMORY:
        BitBlt(dst, 2000, 2000, w, h, src, 0, 0, SRCCOPY);
        break;
    case PAT_FILL:
        PatBlt(wdc, 0, 0, w, h, PATCOPY);
        break;
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    HDC screen;
    HBITMAP a, b;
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
    SelectObject(src, a);
    SelectObject(dst, b);
    /* Stripes of the stock brushes, so the bitmaps aren't one color. */
    for (i = 0; i < 48; ++i) {
        SetRect(&r, 0, i * 10, 640, i * 10 + 10);
        FillRect(src, &r, (HBRUSH)GetStockObject(i % 5));
        FillRect(dst, &r, (HBRUSH)GetStockObject((i + 2) % 5));
    }
    SelectObject(wdc, GetStockObject(GRAY_BRUSH));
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
                one(c);
                ++calls;
                elapsed = timeGetTime() - start;
            } while (elapsed < TARGET_MS && calls < MAX_CALLS);
            wsprintf(line, "%s_%dx%d rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                    (LPSTR)kinds[cases[c].kind], cases[c].w, cases[c].h, rep, calls, elapsed,
                    elapsed * 1000000UL / calls);
            say(line);
        }
    }
    bench();
    say("done\r\n");
    DeleteDC(src);
    DeleteDC(dst);
    DeleteObject(a);
    DeleteObject(b);
    ReleaseDC(window, wdc);
    ReleaseDC(NULL, screen);
    _lclose(log_file);
    return 0;
}
