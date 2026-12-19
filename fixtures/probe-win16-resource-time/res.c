/* RES16.EXE: how long a Win16 program's FindResource, LoadResource and
   LockResource take. Its resources (genres.py) are 8-bit bitmaps of
   several sizes, MOVEABLE and PURE but not DISCARDABLE, as Konami's NFL
   Football's are, and one the size of the third that is DISCARDABLE.
   First, one load of each, the largest first, whose time in whole
   milliseconds is that of a resource not read before (`first_`). Then,
   for each resource, half a second twice of each step: FindResource
   alone; FindResource, LoadResource and FreeResource; and FindResource,
   LoadResource, LockResource, GlobalUnlock and FreeResource, as a game
   that loads a picture a frame does; and the loop with no call
   (`timer`), whose time is in each of theirs. The game-like loop of
   fixtures/probe-gdi-upload's cal.c (`bench`) gives the CPU's speed.
   Logs C:\RES.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L
#define MAX_CALLS 200000L

static HFILE log_file;
static HINSTANCE self;

enum step { FIND, LOAD, LOCK };
static const char *steps[] = {"find", "load_free", "load_lock_free"};
static const char *names[] = {"R65K", "R32K", "R16K", "R10K", "R4K", "R1K", "D10K"};
#define NAMES (sizeof(names) / sizeof(names[0]))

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

static volatile BYTE first_byte;

/* One step on the resource `name`; returns its size, or 0 if a call
   failed. */
static DWORD one(enum step s, const char *name)
{
    HRSRC found;
    HGLOBAL res;
    const BYTE FAR *p;
    DWORD size;
    found = FindResource(self, name, RT_BITMAP);
    if (!found)
        return 0;
    size = SizeofResource(self, found);
    if (s == FIND)
        return size;
    res = LoadResource(self, found);
    if (!res)
        return 0;
    if (s == LOCK) {
        p = (const BYTE FAR *)LockResource(res);
        if (!p) {
            FreeResource(res);
            return 0;
        }
        first_byte = p[0];
        GlobalUnlock(res);
    }
    FreeResource(res);
    return size;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    char line[160];
    DWORD start, elapsed, size;
    unsigned long calls;
    unsigned n, s, rep;
    (void)previous;
    (void)cmd;
    (void)show;

    self = instance;
    log_file = _lcreat("C:\\RES.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "ResProbe";
    RegisterClass(&wc);
    window = CreateWindow("ResProbe", "res", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();
    timeBeginPeriod(1);

    say("interface=win16\r\n");
    bench();
    for (n = 0; n < NAMES; ++n) {
        start = timeGetTime();
        size = one(LOCK, names[n]);
        elapsed = timeGetTime() - start;
        wsprintf(line, "first_%s size=%lu ms=%lu\r\n", (LPSTR)names[n], size, elapsed);
        say(line);
    }
    /* The loop's own time, with its timeGetTime, which is in each step's
       time too. */
    for (rep = 0; rep < 2; ++rep) {
        calls = 0;
        start = timeGetTime();
        do {
            ++calls;
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < MAX_CALLS);
        wsprintf(line, "timer rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n", rep, calls,
                elapsed, elapsed * 1000000UL / calls);
        say(line);
    }
    for (n = 0; n < NAMES; ++n) {
        for (s = FIND; s <= LOCK; ++s) {
            for (rep = 0; rep < 2; ++rep) {
                one((enum step)s, names[n]);
                pump();
                calls = 0;
                start = timeGetTime();
                do {
                    size = one((enum step)s, names[n]);
                    ++calls;
                    elapsed = timeGetTime() - start;
                } while (elapsed < TARGET_MS && calls < MAX_CALLS);
                wsprintf(line, "%s_%s size=%lu rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                        (LPSTR)steps[s], (LPSTR)names[n], size, rep, calls, elapsed,
                        elapsed * 1000000UL / calls);
                say(line);
            }
        }
    }
    bench();
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
