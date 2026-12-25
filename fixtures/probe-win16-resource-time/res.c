/* RES16.EXE: how long a Win16 program's FindResource, LoadResource and
   LockResource take. Its resources (genres.py, res.rc) are 8-bit
   bitmaps of several sizes, MOVEABLE and PURE as Konami's NFL
   Football's are; copies of the 10 KB one that are DISCARDABLE (two,
   which the linker puts last), PRELOAD, and plain; RCDATA blobs of 200
   bytes to 8.3 KB, around 4 and 8 KB; and a table of 60 numbered and 60
   named RCDATA entries.

   First it logs where each resource is in the file (AccessResource)
   and the time of its first load, in whole milliseconds. Then it runs
   each step for half a second, twice, and logs the calls made and the
   time a call took: for each resource, FindResource with
   SizeofResource (`find`), FindResource alone (`find_only`), those
   with LoadResource and FreeResource (`load_free`), and with
   LockResource and GlobalUnlock too (`load_lock_free`), as a game that
   loads a picture a frame does; LoadResource and FreeResource of a
   resource whose handle is held (`load_held`); a load and lock of a
   discardable resource that GlobalDiscard dropped (`discarded`);
   loads of six bitmaps in turn (`cycle`); FindResource of the table's
   first, middle and last entries and of a missing one (`lookup`);
   LoadBitmap and DeleteObject (`load_bitmap`); and the loop with no
   call (`timer`), whose time is in each of theirs. The game-like loop
   of fixtures/probe-gdi-upload's cal.c (`bench`) gives the CPU's
   speed. Built with PARTS (RESP16.EXE), it then times the parts of a
   load (`part_`). Logs C:\RES.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L
#define MAX_CALLS 200000L

static HFILE log_file;
static HINSTANCE self;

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

/* A resource: its name (or, with `id`, its number) and type. */
struct res {
    const char *name;
    LPCSTR type;
};

#define BMP(n) {n, RT_BITMAP}
#define RC(n) {n, RT_RCDATA}

/* The bitmaps, in res.rc's order, and the RCDATA blobs. */
static const struct res all[] = {
    BMP("D10F"), BMP("R65K"),  BMP("R32K"),  BMP("R16K"),  BMP("R10K"),
    BMP("R4K"),  BMP("R1K"),   BMP("P10K"),  BMP("D10K"),  BMP("N10L"),
    RC("C200"),  RC("C1000"),  RC("C4000"),  RC("C4200"),  RC("C8100"),
    RC("C8300"),
};
#define ALL (sizeof(all) / sizeof(all[0]))

enum step { FIND, FIND_ONLY, LOAD, LOCK, HELD, DISCARDED, CYCLE, LOOKUP, LOAD_BITMAP };
static const char *steps[] = {"find",     "find_only", "load_free", "load_lock_free", "load_held",
                              "discarded", "cycle",     "lookup",    "load_bitmap"};

/* The resources `cycle` loads in turn, as an animation does. */
static const char *frames[] = {"R1K", "R4K", "R10K", "R16K", "R32K", "R65K"};
#define FRAMES (sizeof(frames) / sizeof(frames[0]))

/* What `lookup` finds in RCDATA's table of 60 numbered entries (100 to
   159) and 60 named ones (T00 to T59): the first, a middle one, the
   last, and one that isn't there. */
static const struct {
    const char *label;
    LPCSTR name;
} lookups[] = {
    {"id100", MAKEINTRESOURCE(100)}, {"id130", MAKEINTRESOURCE(130)},
    {"id159", MAKEINTRESOURCE(159)}, {"id999", MAKEINTRESOURCE(999)},
    {"T00", "T00"},                  {"T30", "T30"},
    {"T59", "T59"},                  {"NOPE", "NOPE"},
};
#define LOOKUPS (sizeof(lookups) / sizeof(lookups[0]))

static unsigned frame;

/* Load, lock and free `r`; returns its size, or 0 if a call failed. */
static DWORD load_lock_free(const struct res *r)
{
    HRSRC found = FindResource(self, r->name, r->type);
    HGLOBAL h;
    const BYTE FAR *p;
    DWORD size;
    if (!found)
        return 0;
    size = SizeofResource(self, found);
    h = LoadResource(self, found);
    if (!h)
        return 0;
    p = (const BYTE FAR *)LockResource(h);
    if (!p) {
        FreeResource(h);
        return 0;
    }
    first_byte = p[0];
    GlobalUnlock(h);
    FreeResource(h);
    return size;
}

/* One step on `r` (or, for `lookup`, on lookups[`which`]); returns a
   size, 1 where there is none, or 0 if a call failed. */
static DWORD one(enum step s, const struct res *r, unsigned which)
{
    HRSRC found;
    HGLOBAL h;
    HBITMAP b;
    DWORD size;
    const BYTE FAR *p;
    switch (s) {
    case FIND_ONLY:
        return FindResource(self, r->name, r->type) ? 1 : 0;
    case LOOKUP:
        /* A missing entry's step succeeds when it isn't found. */
        found = FindResource(self, lookups[which].name, RT_RCDATA);
        return (found != 0) == (which != 3 && which != 7);
    case CYCLE:
        frame = (frame + 1) % FRAMES;
        {
            struct res f;
            f.name = frames[frame];
            f.type = RT_BITMAP;
            return load_lock_free(&f);
        }
    case LOAD_BITMAP:
        b = LoadBitmap(self, r->name);
        if (!b)
            return 0;
        DeleteObject(b);
        return 1;
    case DISCARDED:
        found = FindResource(self, r->name, r->type);
        if (!found)
            return 0;
        h = LoadResource(self, found);
        if (!h)
            return 0;
        p = (const BYTE FAR *)LockResource(h);
        if (!p)
            return 0;
        first_byte = p[0];
        GlobalUnlock(h);
        GlobalDiscard(h);
        FreeResource(h);
        return 1;
    case LOCK:
        return load_lock_free(r);
    default:
        break;
    }
    found = FindResource(self, r->name, r->type);
    if (!found)
        return 0;
    size = SizeofResource(self, found);
    if (s == FIND)
        return size;
    /* LOAD and HELD: HELD runs with a handle to `r` already held. */
    h = LoadResource(self, found);
    if (!h)
        return 0;
    FreeResource(h);
    return size;
}

#ifdef PARTS
/* RESP16.EXE: after RES16's steps, the parts of a load, in the state in
   which WfW's LoadResource took 7 ms (step.c has the same parts):
   GlobalAlloc and GlobalFree of the resource's size, AllocResource and
   GlobalFree, AccessResource with an _lread into a buffer that stays,
   the same into a block from AllocResource, and LoadResource with
   FreeResource again. */
enum part { P_ALLOC, P_ALLOCRES, P_READ_KEPT, P_READ_NEW, P_LOAD };
static const char *parts[] = {"alloc_free", "allocres_free", "read_kept", "read_new",
                              "load_free"};
static BYTE FAR *kept;

static DWORD part(enum part s, const struct res *r)
{
    HRSRC found = FindResource(self, r->name, r->type);
    HGLOBAL h;
    HFILE file;
    BYTE FAR *p;
    DWORD size;
    if (!found)
        return 0;
    size = SizeofResource(self, found);
    switch (s) {
    case P_ALLOC:
        h = GlobalAlloc(GMEM_MOVEABLE, size);
        if (!h)
            return 0;
        GlobalFree(h);
        return size;
    case P_ALLOCRES:
        h = AllocResource(self, found, 0);
        if (!h)
            return 0;
        GlobalFree(h);
        return size;
    case P_READ_KEPT:
        file = AccessResource(self, found);
        if (file == HFILE_ERROR)
            return 0;
        size = _lread(file, kept, (UINT)size) == (UINT)size ? size : 0;
        _lclose(file);
        return size;
    case P_READ_NEW:
        h = AllocResource(self, found, 0);
        if (!h)
            return 0;
        p = (BYTE FAR *)GlobalLock(h);
        file = AccessResource(self, found);
        if (!p || file == HFILE_ERROR || _lread(file, p, (UINT)size) != (UINT)size)
            size = 0;
        if (file != HFILE_ERROR)
            _lclose(file);
        GlobalUnlock(h);
        GlobalFree(h);
        return size;
    case P_LOAD:
        h = LoadResource(self, found);
        if (!h)
            return 0;
        FreeResource(h);
        return size;
    }
    return 0;
}

static void timed_part(enum part s, const struct res *r)
{
    char line[160];
    DWORD start, elapsed, size = 0;
    unsigned long calls;
    unsigned rep;
    for (rep = 0; rep < 2; ++rep) {
        part(s, r);
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            size = part(s, r);
            ++calls;
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < MAX_CALLS);
        wsprintf(line, "part_%s_%s size=%lu rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                 (LPSTR)parts[s], (LPSTR)r->name, size, rep, calls, elapsed,
                 elapsed * 1000000UL / calls);
        say(line);
    }
}
#endif

/* Run step `s` for half a second, twice, and log it as `label`. */
static void timed(enum step s, const struct res *r, unsigned which, const char *label)
{
    char line[160];
    DWORD start, elapsed, size = 0;
    unsigned long calls;
    unsigned rep;
    for (rep = 0; rep < 2; ++rep) {
        one(s, r, which);
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            size = one(s, r, which);
            ++calls;
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < MAX_CALLS);
        wsprintf(line, "%s_%s size=%lu rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                (LPSTR)steps[s], (LPSTR)label, size, rep, calls, elapsed,
                elapsed * 1000000UL / calls);
        say(line);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    char line[160];
    DWORD start, elapsed, size;
    unsigned long calls;
    unsigned n, rep;
    HRSRC found;
    HFILE file;
    HGLOBAL held;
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
    /* Where each resource is in the file, and its first load, in
       whole milliseconds. */
    for (n = 0; n < ALL; ++n) {
        found = FindResource(self, all[n].name, all[n].type);
        file = found ? AccessResource(self, found) : HFILE_ERROR;
        wsprintf(line, "offset_%s at=%ld\r\n", (LPSTR)all[n].name,
                file == HFILE_ERROR ? -1L : _llseek(file, 0L, 1));
        say(line);
        if (file != HFILE_ERROR)
            _lclose(file);
    }
    for (n = 0; n < ALL; ++n) {
        start = timeGetTime();
        size = load_lock_free(&all[n]);
        elapsed = timeGetTime() - start;
        wsprintf(line, "first_%s size=%lu ms=%lu\r\n", (LPSTR)all[n].name, size, elapsed);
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
    for (n = 0; n < ALL; ++n) {
        timed(FIND, &all[n], 0, all[n].name);
        timed(FIND_ONLY, &all[n], 0, all[n].name);
        timed(LOAD, &all[n], 0, all[n].name);
        timed(LOCK, &all[n], 0, all[n].name);
    }
    /* A second handle to a non-discardable resource that is loaded. */
    found = FindResource(self, "R10K", RT_BITMAP);
    held = found ? LoadResource(self, found) : 0;
    timed(HELD, &all[4], 0, all[4].name);
    if (held)
        FreeResource(held);
    timed(DISCARDED, &all[8], 0, all[8].name);
    timed(CYCLE, &all[0], 0, "frames");
    for (n = 0; n < LOOKUPS; ++n)
        timed(LOOKUP, &all[0], n, lookups[n].label);
    timed(LOAD_BITMAP, &all[4], 0, all[4].name);
#ifdef PARTS
    {
        /* C4200, C8100 and R10K. */
        static const unsigned which[3] = {13, 14, 4};
        HGLOBAL buffer = GlobalAlloc(GMEM_MOVEABLE, 16384);
        enum part s;
        kept = buffer ? (BYTE FAR *)GlobalLock(buffer) : 0;
        for (n = 0; kept && n < 3; ++n)
            for (s = P_ALLOC; s <= P_LOAD; s = (enum part)(s + 1))
                timed_part(s, &all[which[n]]);
    }
#endif
    bench();
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
