/* DDRANGE.EXE: where in its address space Windows has the pixels of plain
   off-screen surfaces in system memory, and what is in front of them. For
   each surface, and for blocks HeapAlloc gives for the same sizes, it
   walks VirtualQuery down from the address to the start of the region and
   writes: the address, the region's start, how many bytes directly in
   front of the pixels can be written (all pages committed and writable),
   how many after their end, and the region's whole reserved length. Then
   it writes to the row in front of each surface, where there is one, as
   Metal Gear Solid's software renderer does, restores it and releases the
   surfaces. It does this with a heap that holds little else, after 32
   blocks of 4000 bytes, and in a full-screen mode. Writes
   C:\PRB\DDRANGE.TXT. Built without the C runtime (build.cmd). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static BOOL writable(const MEMORY_BASIC_INFORMATION *m)
{
    return m->State == MEM_COMMIT && m->Protect == PAGE_READWRITE;
}

/* Describe the memory around the `size` bytes at `at`, and return how many
   bytes in front of it can be written. */
static DWORD describe(const char *what, DWORD at, DWORD size)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD base, p, before, after, end;
    VirtualQuery((void *)at, &m, sizeof m);
    base = (DWORD)m.AllocationBase;
    /* The run of writable pages that holds `at`, downwards. */
    p = at & ~4095;
    while (p > base) {
        VirtualQuery((void *)(p - 4096), &m, sizeof m);
        if (!writable(&m) || (DWORD)m.AllocationBase != base)
            break;
        p -= 4096;
    }
    before = at - p;
    end = at + size;
    p = (end + 4095) & ~4095;
    for (;;) {
        VirtualQuery((void *)p, &m, sizeof m);
        if (!writable(&m) || (DWORD)m.AllocationBase != base)
            break;
        p = (DWORD)m.BaseAddress + m.RegionSize;
    }
    after = p - end;
    p = base;
    for (;;) {
        VirtualQuery((void *)p, &m, sizeof m);
        if (m.State == MEM_FREE || (DWORD)m.AllocationBase != base)
            break;
        p = (DWORD)m.BaseAddress + m.RegionSize;
    }
    put("%s: at %08X, region %08X of %Xh bytes, %Xh into it%s; "
        "writable: %Xh in front, %Xh after\r\n",
        what, at, base, p - base, at - base,
        (DWORD)GetProcessHeap() >= base && (DWORD)GetProcessHeap() < p ? " (the process heap's handle is in it)" : "",
        before, after);
    return before;
}

static IDirectDraw *dd;
static HWND hwnd;

static IDirectDrawSurface *create(DWORD w, DWORD h)
{
    DDSURFACEDESC d;
    IDirectDrawSurface *s = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = w;
    d.dwHeight = h;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (FAILED(hr))
        put("CreateSurface %ux%u: %08X\r\n", w, h, hr);
    return s;
}

/* Write to the row in front of a surface, and put back what was there. */
static void write_before(volatile WORD *at, DWORD pitch)
{
    static WORD old[8192];
    DWORD i, n = pitch / 2;
    volatile WORD *row = at - n;
    put("  a write to the %Xh bytes in front:", pitch);
    for (i = 0; i < n; i++)
        old[i] = row[i];
    for (i = 0; i < n; i++)
        row[i] = 0x1234;
    for (i = 0; i < n; i++)
        row[i] = old[i];
    put(" done\r\n");
}

static const DWORD sizes[][2] = {
    {320, 240}, {640, 480}, {16, 16}, {320, 240}, {1024, 768}, {33, 17},
    {1600, 1200}, {320, 240},
};
#define COUNT (sizeof sizes / sizeof sizes[0])

static void round_of(const char *name)
{
    IDirectDrawSurface *s[COUNT];
    void *blocks[COUNT];
    DWORD bytes[COUNT], i;
    char what[64];
    put("%s\r\n", name);
    for (i = 0; i < COUNT; i++) {
        DDSURFACEDESC d;
        bytes[i] = 0;
        s[i] = create(sizes[i][0], sizes[i][1]);
        if (!s[i])
            continue;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        if (FAILED(IDirectDrawSurface_Lock(s[i], NULL, &d, DDLOCK_WAIT, NULL)))
            continue;
        bytes[i] = d.lPitch * d.dwHeight;
        wsprintfA(what, "surface %ux%u, pitch %u", d.dwWidth, d.dwHeight, d.lPitch);
        if (describe(what, (DWORD)d.lpSurface, bytes[i]) >= (DWORD)d.lPitch)
            write_before(d.lpSurface, d.lPitch);
        else
            put("  a row in front doesn't fit\r\n");
        IDirectDrawSurface_Unlock(s[i], NULL);
    }
    for (i = 0; i < COUNT; i++) {
        blocks[i] = bytes[i] ? HeapAlloc(GetProcessHeap(), 0, bytes[i] + 8) : 0;
        wsprintfA(what, "HeapAlloc of %Xh", bytes[i] + 8);
        if (blocks[i])
            describe(what, (DWORD)blocks[i], bytes[i] + 8);
    }
    for (i = 0; i < COUNT; i++) {
        if (s[i])
            put("Release %u\r\n", IDirectDrawSurface_Release(s[i]));
        if (blocks[i])
            put("HeapFree %u\r\n", HeapFree(GetProcessHeap(), 0, blocks[i]));
    }
}

void start(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    HRESULT hr;
    Create create_dd;
    int i;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDRANGE.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X, process heap %08X\r\n", GetVersion(), GetProcessHeap());
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDRANGE", WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
    put("SetCooperativeLevel %08X\r\n", hr);
    round_of("windowed");
    /* As a program that has used its heap: the first holds 128 KB. */
    for (i = 0; i < 32; i++)
        HeapAlloc(GetProcessHeap(), 0, 4000);
    round_of("after 32 blocks of 4000 bytes");
    hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    put("SetCooperativeLevel %08X\r\n", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    put("SetDisplayMode 640x480x16 %08X\r\n", hr);
    round_of("full screen");
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_Release(dd);
done:
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
