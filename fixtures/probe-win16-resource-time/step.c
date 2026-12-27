/* STEP16.EXE: where Windows for Workgroups 3.11's 7 ms step in
   LoadResource comes from (RES16.EXE's results: a non-discardable
   resource of 8,100 bytes or more took 7.1 ms and more to load again
   after FreeResource, one of 4,200 bytes or less 0.3 to 0.5 ms).

   Its resources (step.rc) are RES16.EXE's, so that the module and its
   resource table are alike, and RCDATA blobs of 5,000, 6,000, 7,000
   and 7,500 bytes, plain and DISCARDABLE, and a copy of
   fixtures/probe-gdi-upload's 10,230-byte RLE8 picture (L10K), which
   LOAD16.EXE loaded in 0.81 ms on WfW.

   It logs where each resource is in the file, then runs each step for
   half a second, twice, and logs the calls made and the time a call
   took: FindResource, LoadResource and FreeResource of each blob
   (`load_free`); of each discardable one, a load and lock after
   GlobalDiscard dropped it (`discarded`); and for a few, the parts of
   a load: GlobalAlloc and GlobalFree of the resource's size
   (`alloc_free`), AllocResource and GlobalFree (`allocres_free`),
   AccessResource with an _lread of the resource into a buffer that
   stays and _lclose (`read_kept`), the same into a block from
   AllocResource, freed after (`read_new`), and GlobalAlloc with
   GMEM_FIXED (`alloc_fixed`). Then it makes RES16.EXE's first loads,
   one at a time, each followed by loads of C8100 and R10K
   (`load_free_after_<resource>`), and GlobalAlloc and GlobalFree of 4
   KB to 256 KB with the heap's largest free block (`grow_`). The loop
   with no call (`timer`) is in each of their times. Logs C:\RES.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L
#define MAX_CALLS 200000L

static HFILE log_file;
static HINSTANCE self;
static BYTE FAR *kept;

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

struct res {
    const char *name;
    LPCSTR type;
};

#define BMP(n) {n, RT_BITMAP}
#define RC(n) {n, RT_RCDATA}

/* The non-discardable blobs by size, the discardable ones, and the
   resources whose load is taken apart. */
static const struct res plain[] = {
    RC("C4000"), RC("C4200"), RC("C5000"), RC("C6000"), RC("C7000"),
    RC("C7500"), RC("C8100"), BMP("R10K"), BMP("L10K"),
};
static const struct res loose[] = {
    RC("D5000"), RC("D6000"), RC("D7000"), RC("D7500"), RC("D8100"), BMP("D10K"),
};
static const struct res parts[] = {
    RC("C4200"), RC("C8100"), BMP("R10K"), BMP("L10K"),
};
#define COUNT(a) (sizeof(a) / sizeof(a[0]))

enum step { LOAD, DISCARDED, ALLOC, ALLOC_FIXED, ALLOCRES, READ_KEPT, READ_NEW };
static const char *steps[] = {"load_free",     "discarded", "alloc_free", "alloc_fixed",
                              "allocres_free", "read_kept", "read_new"};

static volatile BYTE first_byte;

/* One step on `r`; returns the resource's size, or 0 if a call
   failed. */
static DWORD one(enum step s, const struct res *r)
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
    case LOAD:
        h = LoadResource(self, found);
        if (!h)
            return 0;
        FreeResource(h);
        return size;
    case DISCARDED:
        h = LoadResource(self, found);
        if (!h)
            return 0;
        p = (BYTE FAR *)LockResource(h);
        if (!p)
            return 0;
        first_byte = p[0];
        GlobalUnlock(h);
        GlobalDiscard(h);
        FreeResource(h);
        return size;
    case ALLOC:
    case ALLOC_FIXED:
        h = GlobalAlloc(s == ALLOC ? GMEM_MOVEABLE : GMEM_FIXED, size);
        if (!h)
            return 0;
        GlobalFree(h);
        return size;
    case ALLOCRES:
        h = AllocResource(self, found, 0);
        if (!h)
            return 0;
        GlobalFree(h);
        return size;
    case READ_KEPT:
        file = AccessResource(self, found);
        if (file == HFILE_ERROR)
            return 0;
        size = _lread(file, kept, (UINT)size) == (UINT)size ? size : 0;
        _lclose(file);
        return size;
    case READ_NEW:
        h = AllocResource(self, found, 0);
        if (!h)
            return 0;
        p = (BYTE FAR *)GlobalLock(h);
        file = AccessResource(self, found);
        if (!p || file == HFILE_ERROR)
            size = 0;
        else if (_lread(file, p, (UINT)size) != (UINT)size)
            size = 0;
        if (file != HFILE_ERROR)
            _lclose(file);
        GlobalUnlock(h);
        GlobalFree(h);
        return size;
    }
    return 0;
}

/* Run step `s` on `r` for half a second, twice, and log it as
   `label` (the resource's name if 0). */
static void timed_as(enum step s, const struct res *r, const char *label)
{
    char line[160];
    DWORD start, elapsed, size = 0;
    unsigned long calls;
    unsigned rep;
    for (rep = 0; rep < 2; ++rep) {
        one(s, r);
        pump();
        calls = 0;
        start = timeGetTime();
        do {
            size = one(s, r);
            ++calls;
            elapsed = timeGetTime() - start;
        } while (elapsed < TARGET_MS && calls < MAX_CALLS);
        wsprintf(line, "%s_%s size=%lu rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                 (LPSTR)steps[s], (LPSTR)(label ? label : r->name), size, rep, calls, elapsed,
                 elapsed * 1000000UL / calls);
        say(line);
    }
}

static void timed(enum step s, const struct res *r)
{
    timed_as(s, r, 0);
}

/* RES16.EXE's resources, in the order of its first loads. */
static const struct res res16[] = {
    BMP("D10F"), BMP("R65K"),  BMP("R32K"),  BMP("R16K"),  BMP("R10K"),
    BMP("R4K"),  BMP("R1K"),   BMP("P10K"),  BMP("D10K"),  BMP("N10L"),
    RC("C200"),  RC("C1000"),  RC("C4000"),  RC("C4200"),  RC("C8100"),
    RC("C8300"),
};

/* Load, lock and free `r`, as RES16.EXE's first loads do. */
static void load_lock_free(const struct res *r)
{
    HRSRC found = FindResource(self, r->name, r->type);
    HGLOBAL h = found ? LoadResource(self, found) : 0;
    BYTE FAR *p = h ? (BYTE FAR *)LockResource(h) : 0;
    if (p) {
        first_byte = p[0];
        GlobalUnlock(h);
    }
    if (h)
        FreeResource(h);
}

static void where(const struct res *r)
{
    char line[160];
    HRSRC found = FindResource(self, r->name, r->type);
    HFILE file = found ? AccessResource(self, found) : HFILE_ERROR;
    wsprintf(line, "offset_%s at=%ld size=%lu\r\n", (LPSTR)r->name,
             file == HFILE_ERROR ? -1L : _llseek(file, 0L, 1),
             found ? SizeofResource(self, found) : 0UL);
    say(line);
    if (file != HFILE_ERROR)
        _lclose(file);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    char line[160];
    DWORD start, elapsed;
    unsigned long calls;
    unsigned n, rep;
    HGLOBAL buffer;
    (void)previous;
    (void)cmd;
    (void)show;

    self = instance;
    log_file = _lcreat("C:\\RES.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    buffer = GlobalAlloc(GMEM_MOVEABLE, 16384);
    kept = buffer ? (BYTE FAR *)GlobalLock(buffer) : 0;
    if (!kept)
        return 5;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "StepProbe";
    RegisterClass(&wc);
    window = CreateWindow("StepProbe", "step", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();
    timeBeginPeriod(1);

    say("interface=win16 probe=step\r\n");
    for (n = 0; n < COUNT(plain); ++n)
        where(&plain[n]);
    for (n = 0; n < COUNT(loose); ++n)
        where(&loose[n]);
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
    for (n = 0; n < COUNT(plain); ++n)
        timed(LOAD, &plain[n]);
    for (n = 0; n < COUNT(loose); ++n)
        timed(DISCARDED, &loose[n]);
    for (n = 0; n < COUNT(parts); ++n) {
        timed(ALLOC, &parts[n]);
        timed(ALLOC_FIXED, &parts[n]);
        timed(ALLOCRES, &parts[n]);
        timed(READ_KEPT, &parts[n]);
        timed(READ_NEW, &parts[n]);
    }
    /* The first ones again, to show the machine's state didn't drift. */
    timed(LOAD, &plain[1]);
    timed(LOAD, &plain[6]);
    /* RES16.EXE's first loads one by one, each followed by loads of
       C8100 and R10K (`after_`): which of them brings the step. */
    for (n = 0; n < COUNT(res16); ++n) {
        wsprintf(line, "after_%s", (LPSTR)res16[n].name);
        load_lock_free(&res16[n]);
        timed_as(LOAD, &plain[6], line);
        timed_as(LOAD, &plain[7], line);
    }
    timed(LOAD, &plain[1]);
    /* GlobalAlloc and GlobalFree of blocks of 4 KB to 256 KB
       (`grow_<bytes>`), with the largest free block and the free
       space before each (GlobalCompact(0), GetFreeSpace): whether a
       block bigger than the heap's free ones costs the time. */
    {
        static const DWORD sizes[] = {4096,   8192,   12288,  16384,  32768, 65536,
                                      98304,  131072, 196608, 262144};
        for (n = 0; n < COUNT(sizes); ++n) {
            DWORD largest = GlobalCompact(0);
            DWORD free = GetFreeSpace(0);
            for (rep = 0; rep < 2; ++rep) {
                calls = 0;
                start = timeGetTime();
                do {
                    HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, sizes[n]);
                    if (h)
                        GlobalFree(h);
                    ++calls;
                    elapsed = timeGetTime() - start;
                } while (elapsed < TARGET_MS && calls < MAX_CALLS);
                wsprintf(line,
                         "grow_%lu largest=%lu free=%lu rep=%u calls=%lu ms=%lu "
                         "ns_per_call=%lu\r\n",
                         sizes[n], largest, free, rep, calls, elapsed,
                         elapsed * 1000000UL / calls);
                say(line);
            }
        }
    }
    say("done\r\n");
    _lclose(log_file);
    GlobalUnlock(buffer);
    GlobalFree(buffer);
    return 0;
}
