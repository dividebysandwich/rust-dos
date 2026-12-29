/* DDKINDS.EXE: where Windows has the pixels of surfaces in system memory
   that aren't plain off-screen ones: textures, each level of a mipmap,
   Z buffers, render targets, compressed pixels, and surfaces that name
   system memory alone. For each one and each of its levels it writes the
   caps Windows gives it, the address, the region and how many bytes in
   front and after can be written (as ddrange.c does), and whether the
   address is in a block of the process heap: the distance from the
   block's start and the block's size, found with Heap32First. Then it reads
   and writes the row after the last one, as M.I.A.: Missing in Action
   reads it, and puts it back. It does so with a heap that nothing has used,
   with one that holds 128 KB, and with one that has freed blocks. Then it
   looks at the surfaces of a flip chain, of a cube map and of
   IDirectDraw 1, at a texture's memory after Release, and at what the
   heap's calls say of a texture's block. Writes C:\PRB\DDKINDS.TXT. Built
   with OpenWatcom (README.md). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>
#include <tlhelp32.h>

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
static IDirectDraw4 *dd4;
static HWND hwnd;
typedef BOOL(WINAPI *First)(LPHEAPENTRY32, DWORD, DWORD);
typedef BOOL(WINAPI *Next)(LPHEAPENTRY32);
static First heap_first;
static Next heap_next;

/* The process heap's block that holds `at`. */
static void block_of(DWORD at, DWORD size)
{
    static HEAPLIST32 l;
    static HEAPENTRY32 e;
    typedef HANDLE(WINAPI * Snap)(DWORD, DWORD);
    typedef BOOL(WINAPI * ListFirst)(HANDLE, LPHEAPLIST32);
    HMODULE k = GetModuleHandleA("KERNEL32.DLL");
    Snap snap = (Snap)GetProcAddress(k, "CreateToolhelp32Snapshot");
    ListFirst first = (ListFirst)GetProcAddress(k, "Heap32ListFirst");
    ListFirst next = (ListFirst)GetProcAddress(k, "Heap32ListNext");
    HANDLE h = snap(TH32CS_SNAPHEAPLIST, 0);
    BOOL more;
    l.dwSize = sizeof l;
    for (more = first(h, &l); more; more = next(h, &l)) {
        BOOL m;
        e.dwSize = sizeof e;
        for (m = heap_first(&e, l.th32ProcessID, l.th32HeapID); m; m = heap_next(&e)) {
            if (at >= e.dwAddress && at < e.dwAddress + e.dwBlockSize) {
                put("    in a block of %s heap: %Xh into it, %Xh bytes, %Xh after the pixels, flags %X\r\n",
                    l.dwFlags & HF32_DEFAULT ? "the process" : "another", at - e.dwAddress,
                    e.dwBlockSize, e.dwAddress + e.dwBlockSize - at - size, e.dwFlags);
                CloseHandle(h);
                return;
            }
            e.dwSize = sizeof e;
        }
        l.dwSize = sizeof l;
    }
    CloseHandle(h);
    put("    in no heap's block\r\n");
}

static DWORD writable_after(DWORD end)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD p = end;
    for (;;) {
        VirtualQuery((void *)(p & ~4095), &m, sizeof m);
        if (!writable(&m))
            return p - end;
        p = (DWORD)m.BaseAddress + m.RegionSize;
    }
}

static void look(IDirectDrawSurface4 *s, int level)
{
    DDSURFACEDESC2 d;
    char what[96];
    DWORD at, size, after;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface4_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        put("  Lock %08X\r\n", hr);
        return;
    }
    at = (DWORD)d.lpSurface;
    size = d.dwFlags & DDSD_LINEARSIZE ? d.dwLinearSize : d.lPitch * d.dwHeight;
    wsprintfA(what, "  level %d, %ux%u, pitch %u, caps %08X", level, d.dwWidth, d.dwHeight,
              d.dwFlags & DDSD_LINEARSIZE ? 0 : d.lPitch, d.ddsCaps.dwCaps);
    if (!(d.ddsCaps.dwCaps & DDSCAPS_SYSTEMMEMORY)) {
        put("%s: not in system memory\r\n", what);
        IDirectDrawSurface4_Unlock(s, NULL);
        return;
    }
    describe(what, at, size);
    block_of(at, size);
    after = writable_after(at + size);
    if (!(d.dwFlags & DDSD_LINEARSIZE)) {
        if (after >= (DWORD)d.lPitch) {
            volatile BYTE *row = (BYTE *)at + size;
            LONG i;
            for (i = 0; i < d.lPitch; i++) {
                BYTE old = row[i];
                row[i] = 0x5A;
                row[i] = old;
            }
            put("    the row after the last can be read and written\r\n");
        } else
            put("    only %Xh bytes after the last row can be read\r\n", after);
    }
    IDirectDrawSurface4_Unlock(s, NULL);
}

static const DDPIXELFORMAT
    rgb565 = {sizeof(DDPIXELFORMAT), DDPF_RGB, 0, {16}, {0xF800}, {0x7E0}, {0x1F}, {0}},
    argb4444 = {sizeof(DDPIXELFORMAT), DDPF_RGB | DDPF_ALPHAPIXELS, 0, {16}, {0xF00}, {0xF0}, {0xF}, {0xF000}},
    pal8 = {sizeof(DDPIXELFORMAT), DDPF_RGB | DDPF_PALETTEINDEXED8, 0, {8}, {0}, {0}, {0}, {0}},
    argb8888 = {sizeof(DDPIXELFORMAT), DDPF_RGB | DDPF_ALPHAPIXELS, 0, {32}, {0xFF0000}, {0xFF00}, {0xFF}, {0xFF000000}},
    z16 = {sizeof(DDPIXELFORMAT), DDPF_ZBUFFER, 0, {16}, {0}, {0xFFFF}, {0}, {0}},
    z32 = {sizeof(DDPIXELFORMAT), DDPF_ZBUFFER, 0, {32}, {0}, {0xFFFFFFFF}, {0}, {0}},
    dxt1 = {sizeof(DDPIXELFORMAT), DDPF_FOURCC, 0x31545844, {0}, {0}, {0}, {0}, {0}},
    dxt3 = {sizeof(DDPIXELFORMAT), DDPF_FOURCC, 0x33545844, {0}, {0}, {0}, {0}, {0}};

static const struct {
    const char *name;
    DWORD caps, w, h, levels;
    const DDPIXELFORMAT *format;
    DWORD caps2;
} kinds[] = {
    {"plain off-screen", DDSCAPS_OFFSCREENPLAIN, 64, 64, 0, &rgb565},
    {"texture", DDSCAPS_TEXTURE, 64, 64, 0, &argb4444},
    {"texture", DDSCAPS_TEXTURE, 256, 256, 0, &rgb565},
    {"texture", DDSCAPS_TEXTURE, 8, 8, 0, &rgb565},
    {"texture", DDSCAPS_TEXTURE, 64, 64, 0, &pal8},
    {"texture", DDSCAPS_TEXTURE, 128, 128, 0, &argb8888},
    {"mipmap of 4 levels", DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX, 64, 64, 4, &argb4444},
    {"mipmap of 4 levels", DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX, 64, 64, 4, &argb4444},
    {"mipmap of 9 levels", DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX, 256, 256, 9, &rgb565},
    {"texture that is allocated on load", DDSCAPS_TEXTURE | DDSCAPS_ALLOCONLOAD, 64, 64, 0, &rgb565},
    {"compressed texture", DDSCAPS_TEXTURE, 64, 64, 0, &dxt1},
    {"Z buffer", DDSCAPS_ZBUFFER, 320, 240, 0, &z16},
    {"off-screen render target", DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE, 320, 240, 0, &rgb565},
    {"system memory alone", 0, 64, 64, 0, &rgb565},
    {"system memory alone", 0, 64, 64, 0, 0},
    {"texture", DDSCAPS_TEXTURE, 512, 512, 0, &rgb565},
    {"texture", DDSCAPS_TEXTURE, 1024, 1024, 0, &argb8888},
    {"texture with DDSCAPS2_HINTDYNAMIC", DDSCAPS_TEXTURE, 64, 64, 0, &rgb565, DDSCAPS2_HINTDYNAMIC},
    {"texture and render target", DDSCAPS_TEXTURE | DDSCAPS_3DDEVICE, 64, 64, 0, &rgb565},
    {"compressed texture, DXT3", DDSCAPS_TEXTURE, 64, 64, 0, &dxt3},
    {"compressed mipmap of 4 levels", DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX, 64, 64, 4, &dxt1},
    {"Z buffer of 32 bits", DDSCAPS_ZBUFFER, 320, 240, 0, &z32},
    {"render target alone", DDSCAPS_3DDEVICE, 320, 240, 0, 0},
    {"off-screen with OWNDC", DDSCAPS_OFFSCREENPLAIN | DDSCAPS_OWNDC, 320, 240, 0, 0},
};
#define COUNT (sizeof kinds / sizeof kinds[0])

static void round_of(const char *name)
{
    static IDirectDrawSurface4 *all[COUNT];
    DWORD i;
    put("%s\r\n", name);
    for (i = 0; i < COUNT; i++) {
        DDSURFACEDESC2 d;
        IDirectDrawSurface4 *s = 0, *next;
        HRESULT hr;
        int level = 0;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        d.dwWidth = kinds[i].w;
        d.dwHeight = kinds[i].h;
        if (kinds[i].format) {
            d.dwFlags |= DDSD_PIXELFORMAT;
            d.ddpfPixelFormat = *kinds[i].format;
        }
        if (kinds[i].levels) {
            d.dwFlags |= DDSD_MIPMAPCOUNT;
            d.dwMipMapCount = kinds[i].levels;
        }
        d.ddsCaps.dwCaps = kinds[i].caps | DDSCAPS_SYSTEMMEMORY;
        d.ddsCaps.dwCaps2 = kinds[i].caps2;
        hr = IDirectDraw4_CreateSurface(dd4, &d, &s, NULL);
        put(" %s, %ux%u: CreateSurface %08X\r\n", kinds[i].name, kinds[i].w, kinds[i].h, hr);
        all[i] = 0;
        if (FAILED(hr))
            continue;
        all[i] = s;
        IDirectDrawSurface4_AddRef(s);
        while (s) {
            DDSCAPS2 c;
            look(s, level++);
            zero(&c, sizeof c);
            c.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
            next = 0;
            if (kinds[i].levels)
                IDirectDrawSurface4_GetAttachedSurface(s, &c, &next);
            IDirectDrawSurface4_Release(s);
            s = next;
        }
    }
    for (i = 0; i < COUNT; i++)
        if (all[i])
            IDirectDrawSurface4_Release(all[i]);
}

static HRESULT WINAPI attached(IDirectDrawSurface7 *s, DDSURFACEDESC2 *d, void *count)
{
    /* A flip chain is a ring: the first surface comes again. */
    if (++*(int *)count < 8 && !(d->ddsCaps.dwCaps & DDSCAPS_FRONTBUFFER)) {
        look((IDirectDrawSurface4 *)s, *(int *)count);
        IDirectDrawSurface7_EnumAttachedSurfaces(s, count, attached);
    }
    IDirectDrawSurface7_Release(s);
    return DDENUMRET_OK;
}

static void complex_one(IDirectDraw7 *dd7, const char *name, DWORD caps, DWORD caps2, DWORD size, DWORD back)
{
    DDSURFACEDESC2 d;
    IDirectDrawSurface7 *s = 0;
    HRESULT hr;
    int count = 0;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    if (size) {
        d.dwFlags |= DDSD_WIDTH | DDSD_HEIGHT;
        d.dwWidth = d.dwHeight = size;
    }
    if (back) {
        d.dwFlags |= DDSD_BACKBUFFERCOUNT;
        d.dwBackBufferCount = back;
    }
    if (caps & DDSCAPS_TEXTURE) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat = rgb565;
    }
    d.ddsCaps.dwCaps = caps | DDSCAPS_SYSTEMMEMORY;
    d.ddsCaps.dwCaps2 = caps2;
    hr = IDirectDraw7_CreateSurface(dd7, &d, &s, NULL);
    put(" %s: CreateSurface %08X\r\n", name, hr);
    if (FAILED(hr))
        return;
    look((IDirectDrawSurface4 *)s, 0);
    IDirectDrawSurface7_EnumAttachedSurfaces(s, &count, attached);
    IDirectDrawSurface7_Release(s);
}

/* IDirectDraw 1's surfaces, whose caps have one dword. */
static void first_interface(const char *name, DWORD caps, const DDPIXELFORMAT *f)
{
    static const GUID iid_s4 = {0x0B2B8630, 0xAD35, 0x11D0, {0x8E, 0xA6, 0, 0x60, 0x97, 0x97, 0xEA, 0x5B}};
    DDSURFACEDESC d;
    IDirectDrawSurface *s = 0;
    IDirectDrawSurface4 *s4 = 0;
    HRESULT hr;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.dwWidth = d.dwHeight = 64;
    if (f) {
        d.dwFlags |= DDSD_PIXELFORMAT;
        d.ddpfPixelFormat = *f;
    }
    d.ddsCaps.dwCaps = caps | DDSCAPS_SYSTEMMEMORY;
    hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    put(" IDirectDraw 1, %s: CreateSurface %08X\r\n", name, hr);
    if (FAILED(hr))
        return;
    if (SUCCEEDED(IDirectDrawSurface_QueryInterface(s, &iid_s4, (void **)&s4))) {
        look(s4, 0);
        IDirectDrawSurface4_Release(s4);
    }
    IDirectDrawSurface_Release(s);
}

/* A texture's memory after Release, and its block in the heap's calls. */
static void block_calls(void)
{
    int turn;
    for (turn = 0; turn < 2; turn++) {
        MEMORY_BASIC_INFORMATION m;
        DDSURFACEDESC2 d;
        IDirectDrawSurface4 *s = 0;
        HANDLE heap = GetProcessHeap();
        BYTE *at;
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
        d.dwWidth = d.dwHeight = turn ? 256 : 64;
        d.ddpfPixelFormat = rgb565;
        d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
        if (FAILED(IDirectDraw4_CreateSurface(dd4, &d, &s, NULL)))
            continue;
        IDirectDrawSurface4_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
        at = d.lpSurface;
        IDirectDrawSurface4_Unlock(s, NULL);
        put(" texture %ux%u at %08X\r\n", d.dwWidth, d.dwHeight, at);
        put("  HeapSize of the pixels, of 4 and of 8 bytes in front: %X, %X, %X\r\n",
            HeapSize(heap, 0, at), HeapSize(heap, 0, at - 4), HeapSize(heap, 0, at - 8));
        IDirectDrawSurface4_Release(s);
        VirtualQuery(at, &m, sizeof m);
        put("  after Release: state %X, protection %X, %s\r\n", m.State, m.Protect,
            IsBadReadPtr(at, 128 * 64) ? "can't be read" : "can be read");
        put("  HeapValidate %d\r\n", HeapValidate(heap, 0, 0));
    }
}

/* The version that the file `name` in the system folder has. */
static void file_version(const char *name)
{
    typedef BOOL(WINAPI * Info)(LPCSTR, DWORD, DWORD, void *);
    typedef BOOL(WINAPI * Query)(void *, LPCSTR, void **, UINT *);
    static BYTE memory[4096];
    HMODULE lib = LoadLibraryA("VERSION.DLL");
    Info info = (Info)GetProcAddress(lib, "GetFileVersionInfoA");
    Query query = (Query)GetProcAddress(lib, "VerQueryValueA");
    VS_FIXEDFILEINFO *v;
    UINT n;
    if (info && query && info(name, 0, sizeof memory, memory) && query(memory, "\\", (void **)&v, &n))
        put("%s %u.%u.%u.%u\r\n", name, HIWORD(v->dwFileVersionMS), LOWORD(v->dwFileVersionMS),
            HIWORD(v->dwFileVersionLS), LOWORD(v->dwFileVersionLS));
    else
        put("%s: none\r\n", name);
}

static const GUID iid_dd7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID iid_dd4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    typedef HRESULT(WINAPI * Create)(GUID *, IDirectDraw **, IUnknown *);
    HRESULT hr;
    Create create_dd;
    HMODULE k = GetModuleHandleA("KERNEL32.DLL");
    IDirectDraw7 *dd7 = 0;
    static void *used[32];
    int i;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\DDKINDS.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X, process heap %08X\r\n", GetVersion(), GetProcessHeap());
    file_version("DDRAW.DLL");
    file_version("3DFX32V3.DLL");
    heap_first = (First)GetProcAddress(k, "Heap32First");
    heap_next = (Next)GetProcAddress(k, "Heap32Next");
    create_dd = (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hwnd = CreateWindowExA(0, "STATIC", "DDKINDS", WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, 0, 0, 0, 0);
    hr = create_dd ? create_dd(NULL, &dd, NULL) : E_FAIL;
    put("DirectDrawCreate %08X\r\n", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw_QueryInterface(dd, &iid_dd4, (void **)&dd4);
    put("IDirectDraw4 %08X\r\n", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_NORMAL);
    put("SetCooperativeLevel %08X\r\n", hr);
    round_of("windowed, the heap unused");
    /* As a program that has used its heap: it holds 128 KB. */
    for (i = 0; i < 32; i++)
        used[i] = HeapAlloc(GetProcessHeap(), 0, 4000);
    round_of("windowed");
    for (i = 0; i < 32; i += 2)
        HeapFree(GetProcessHeap(), 0, used[i]);
    round_of("windowed, blocks of 4000 bytes freed");
    hr = IDirectDraw_SetCooperativeLevel(dd, hwnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    put("SetCooperativeLevel %08X\r\n", hr);
    hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    put("SetDisplayMode 640x480x16 %08X\r\n", hr);
    round_of("full screen, 16 bits a pixel");
    put("other interfaces\r\n");
    first_interface("texture", DDSCAPS_TEXTURE, &rgb565);
    first_interface("plain off-screen", DDSCAPS_OFFSCREENPLAIN, 0);
    first_interface("back buffer", DDSCAPS_BACKBUFFER, 0);
    first_interface("system memory alone", 0, 0);
    hr = IDirectDraw_QueryInterface(dd, &iid_dd7, (void **)&dd7);
    put(" IDirectDraw7 %08X\r\n", hr);
    if (SUCCEEDED(hr)) {
        complex_one(dd7, "flip chain", DDSCAPS_OFFSCREENPLAIN | DDSCAPS_FLIP | DDSCAPS_COMPLEX, 0, 64, 2);
        complex_one(dd7, "primary flip chain", DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX, 0, 0, 2);
        complex_one(dd7, "cube map", DDSCAPS_TEXTURE | DDSCAPS_COMPLEX, DDSCAPS2_CUBEMAP | DDSCAPS2_CUBEMAP_ALLFACES, 64, 0);
        IDirectDraw7_Release(dd7);
    }
    put("Release and the heap's calls\r\n");
    block_calls();
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw4_Release(dd4);
    IDirectDraw_Release(dd);
done:
    put("done\r\n");
    CloseHandle(log);
    return 0;
}
