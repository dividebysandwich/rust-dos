/* How fast a program flips that draws each frame through many locks, as
 * the credits of Enemy Infestation do (#5214). See README.md.
 * Log: C:\PRB\PACE.TXT, ends with "done". */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <stdarg.h>

#define FRAMES 90

static HANDLE out;
static IDirectDraw *dd;
static IDirectDrawSurface *front, *back;
static IDirectDraw7 *dd7; /* or through DirectX 7's interfaces */
static IDirectDrawSurface7 *front7, *back7;
static BOOL seven;
static unsigned per_us; /* the processor's clocks in a microsecond */
static unsigned refresh; /* microseconds from retrace to retrace */

static void say(const char *format, ...)
{
    char line[512];
    DWORD done;
    va_list args;
    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    lstrcatA(line, "\r\n");
    WriteFile(out, line, lstrlenA(line), &done, NULL);
    FlushFileBuffers(out);
}

static unsigned __int64 clocks(void)
{
    unsigned lo, hi;
    __asm__ __volatile__("rdtsc" : "=a"(lo), "=d"(hi));
    return (unsigned __int64)hi << 32 | lo;
}

static unsigned us(unsigned __int64 from, unsigned __int64 to)
{
    return (unsigned)((to - from) / per_us);
}

static void calibrate(void)
{
    LARGE_INTEGER f, a, b;
    unsigned __int64 t;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&a);
    t = clocks();
    do
        QueryPerformanceCounter(&b);
    while (b.QuadPart - a.QuadPart < f.QuadPart);
    t = clocks() - t;
    per_us = (unsigned)(t * f.QuadPart / (b.QuadPart - a.QuadPart) / 1000000);
}

static void pump(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(5);
    } while (GetTickCount() - start < ms);
}

struct sum { unsigned n, min, max, all; };

static void add(struct sum *s, unsigned v)
{
    if (!s->n || v < s->min)
        s->min = v;
    if (v > s->max)
        s->max = v;
    s->all += v;
    s->n++;
}

static unsigned mean(const struct sum *s)
{
    return s->n ? s->all / s->n : 0;
}

static HRESULT lock(BYTE **at)
{
    HRESULT r;
    if (seven) {
        DDSURFACEDESC2 d;
        ZeroMemory(&d, sizeof d);
        d.dwSize = sizeof d;
        r = IDirectDrawSurface7_Lock(back7, NULL, &d, DDLOCK_WAIT, NULL);
        *at = d.lpSurface;
    } else {
        DDSURFACEDESC d;
        ZeroMemory(&d, sizeof d);
        d.dwSize = sizeof d;
        r = IDirectDrawSurface_Lock(back, NULL, &d, DDLOCK_WAIT, NULL);
        *at = d.lpSurface;
    }
    return r;
}

static void unlock(void)
{
    if (seven)
        IDirectDrawSurface7_Unlock(back7, NULL);
    else
        IDirectDrawSurface_Unlock(back, NULL);
}

static HRESULT flip(DWORD flags)
{
    return seven ? IDirectDrawSurface7_Flip(front7, NULL, flags) : IDirectDrawSurface_Flip(front, NULL, flags);
}

enum { INSIDE, OUTSIDE };

/* FRAMES frames, each drawn in `pairs` locks that take `work` microseconds
 * together, not counting their waits, and flipped with `flags`. The work is
 * done with the surface locked, or after each Unlock. */
static void run(int pairs, unsigned work, DWORD flags, int where, int show)
{
    struct sum first = {0}, flips = {0};
    unsigned __int64 start = 0, end = 0, t, u;
    unsigned at[14], got[14], later = 0, latest = 0, locks = 0, refused = 0;
    HRESULT r, no_lock = 0, no_flip = 0;
    int f, i;
    /* Ten frames to settle. */
    for (f = -10; f < FRAMES; f++) {
        for (i = 0; i < pairs; i++) {
            BYTE *pixels;
            unsigned waited;
            t = clocks();
            r = lock(&pixels);
            u = clocks();
            if (r) {
                locks++;
                no_lock = r;
                continue;
            }
            waited = us(t, u);
            *(volatile BYTE *)pixels = (BYTE)i;
            if (where == OUTSIDE)
                unlock();
            while (us(u, clocks()) < work / pairs)
                ;
            if (where == INSIDE)
                unlock();
            if (f < 0)
                continue;
            if (!i) {
                add(&first, waited);
                if (f && f <= 14)
                    got[f - 1] = us(start, u);
            } else if (waited > 300) {
                later++;
                if (waited > latest)
                    latest = waited;
            }
        }
        t = clocks();
        r = flip(flags);
        u = clocks();
        if (f == -1)
            start = u;
        if (f >= 0) {
            if (r) {
                refused++;
                no_flip = r;
            }
            add(&flips, us(t, u));
            if (f < 14)
                at[f] = us(start, t);
        }
        end = u;
    }
    i = (int)us(start, end);
    say("%3d locks, %5u us of work %s, Flip(%X): %d frames in %d us, one each %d us = %d.%02d refreshes",
        pairs, work, where == INSIDE ? "in them" : "between them", flags, FRAMES, i, i / FRAMES,
        i / FRAMES / refresh, i / FRAMES % refresh * 100 / refresh);
    say("    the first lock waits %u..%u us, mean %u; later ones over 300 us: %u, longest %u",
        first.min, first.max, mean(&first), later, latest);
    say("    Flip takes %u..%u us, mean %u; flips refused: %u (%08X), locks: %u (%08X)",
        flips.min, flips.max, mean(&flips), refused, no_flip, locks, no_lock);
    if (show)
        for (i = 0; i < 13; i++)
            say("    flip at %u, the next lock has the surface at %u", at[i], got[i]);
}

static BOOL chain(DWORD buffers)
{
    HRESULT r;
    if (seven) {
        DDSURFACEDESC2 d;
        DDSCAPS2 c;
        ZeroMemory(&d, sizeof d);
        ZeroMemory(&c, sizeof c);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
        d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        d.dwBackBufferCount = buffers;
        r = IDirectDraw7_CreateSurface(dd7, &d, &front7, NULL);
        c.dwCaps = DDSCAPS_BACKBUFFER;
        if (!r)
            r = IDirectDrawSurface7_GetAttachedSurface(front7, &c, &back7);
    } else {
        DDSURFACEDESC d;
        DDSCAPS c;
        ZeroMemory(&d, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
        d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        d.dwBackBufferCount = buffers;
        r = IDirectDraw_CreateSurface(dd, &d, &front, NULL);
        c.dwCaps = DDSCAPS_BACKBUFFER;
        if (!r)
            r = IDirectDrawSurface_GetAttachedSurface(front, &c, &back);
    }
    if (r)
        say("%u back buffers: %08X", buffers, r);
    return !r;
}

static void drop(void)
{
    if (seven)
        IDirectDrawSurface7_Release(front7);
    else
        IDirectDrawSurface_Release(front);
}

/* Sets the mode through one of the interfaces and measures the refresh. */
static BOOL mode(HWND wnd, BOOL new, DWORD bits)
{
    unsigned __int64 t;
    HRESULT r;
    int i;
    seven = new;
    if (new) {
        r = DirectDrawCreateEx(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL);
        if (!r)
            r = IDirectDraw7_SetCooperativeLevel(dd7, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        if (!r)
            r = IDirectDraw7_SetDisplayMode(dd7, 800, 600, bits, 0, 0);
        if (!r)
            r = IDirectDraw7_QueryInterface(dd7, &IID_IDirectDraw, (void **)&dd);
    } else {
        r = DirectDrawCreate(NULL, &dd, NULL);
        if (!r)
            r = IDirectDraw_SetCooperativeLevel(dd, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        if (!r)
            r = IDirectDraw_SetDisplayMode(dd, 800, 600, bits);
    }
    pump(1500);
    if (r) {
        say("mode, %u bits: %08X", bits, r);
        return FALSE;
    }
    IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
    t = clocks();
    for (i = 0; i < 100; i++)
        IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
    refresh = us(t, clocks()) / 100;
    say("== 800x600, %u bits, %s: a refresh is %u us", bits,
        new ? "IDirectDraw7" : "IDirectDraw", refresh);
    return TRUE;
}

static void leave(void)
{
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_Release(dd);
    if (seven)
        IDirectDraw7_Release(dd7);
    pump(500);
}

static void card(void)
{
    IDirectDraw7 *d;
    DDDEVICEIDENTIFIER2 id;
    if (DirectDrawCreateEx(NULL, (void **)&d, &IID_IDirectDraw7, NULL))
        return;
    ZeroMemory(&id, sizeof id);
    if (!IDirectDraw7_GetDeviceIdentifier(d, &id, 0))
        say("card %s, driver %s %u.%u.%u.%u", id.szDescription, id.szDriver,
            HIWORD(id.liDriverVersion.HighPart), LOWORD(id.liDriverVersion.HighPart),
            HIWORD(id.liDriverVersion.LowPart), LOWORD(id.liDriverVersion.LowPart));
    IDirectDraw7_Release(d);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int cmd)
{
    /* Tenths of a refresh. */
    static const int works[] = { 2, 5, 8, 9, 10, 12, 15, 19, 21, 25, 29, 31 };
    static const int counts[] = { 1, 70, 150 };
    static const int few[] = { 5, 9, 12, 21, 29 };
    WNDCLASSA c;
    HWND wnd;
    int i, j, k;
    (void)prev; (void)args; (void)cmd;
    out = CreateFileA("C:\\PRB\\PACE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    ZeroMemory(&c, sizeof c);
    c.lpfnWndProc = DefWindowProcA;
    c.hInstance = inst;
    c.lpszClassName = "pace";
    RegisterClassA(&c);
    wnd = CreateWindowExA(0, "pace", "pace", WS_POPUP | WS_VISIBLE, 0, 0, 800, 600, NULL, NULL, inst, NULL);
    pump(500);
    card();
    calibrate();
    say("%u clocks in a microsecond", per_us);
    /* The game's mode, interface and flags. */
    if (mode(wnd, FALSE, 8)) {
        if (chain(1)) {
            for (j = 0; j < 3; j++)
                for (i = 0; i < 12; i++)
                    run(counts[j], refresh * works[i] / 10, 0, INSIDE, counts[j] == 150 && works[i] == 21);
            say("-- the work outside the locks, and Flip with DDFLIP_WAIT");
            for (i = 0; i < 5; i++) {
                run(150, refresh * few[i] / 10, 0, OUTSIDE, 0);
                run(150, refresh * few[i] / 10, DDFLIP_WAIT, INSIDE, 0);
            }
            drop();
        }
        leave();
    }
    /* One and two back buffers, in both depths and interfaces. */
    for (k = 0; k < 4; k++) {
        if (!mode(wnd, k & 1, k & 2 ? 16 : 8))
            continue;
        for (j = 1; j <= 2; j++) {
            if (!chain(j))
                continue;
            say("-- %d back buffers", j);
            for (i = 0; i < 5; i++)
                run(70, refresh * few[i] / 10, i & 1 ? DDFLIP_WAIT : 0, INSIDE, few[i] == 21);
            drop();
        }
        leave();
    }
    say("done");
    CloseHandle(out);
    return 0;
}
