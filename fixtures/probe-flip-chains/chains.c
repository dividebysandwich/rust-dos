/* Which surfaces a flip still to show holds, for a chain made with and
 * without DDSCAPS_3DDEVICE (#5214). See README.md.
 * Log: C:\PRB\CHAINS.TXT, ends with "done". */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <stdarg.h>

#define ROUNDS 24

static HANDLE out;
static IDirectDraw7 *dd7; /* or through DirectX 7's interfaces */
static IDirectDrawSurface7 *front7, *back7;
static IDirectDrawSurface7 *last, *plain, *texture, *memory;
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

static HRESULT lock(IDirectDrawSurface7 *on, DWORD flags)
{
    DDSURFACEDESC2 d;
    HRESULT r;
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    r = IDirectDrawSurface7_Lock(on, NULL, &d, flags, NULL);
    if (!r) {
        *(volatile BYTE *)d.lpSurface = 0;
        IDirectDrawSurface7_Unlock(on, NULL);
    }
    return r;
}

enum { BACK, BACK_NOW, LAST, FRONT, PLAIN, PLAIN_NOW, TEXTURE, TEXTURE_NOW, MEMORY,
       BACK_DC, LAST_DC, PLAIN_DC, TEXTURE_DC, BLT, BLT_NOW, FAST, FAST_NOW, BLT_LAST, BLT_FRONT,
       CAN_FLIP, STATUS, AGAIN, AGAIN_NOW, OPS };
static const char *const name[] = { "Lock(WAIT) of the first back buffer",
    "Lock(DONOTWAIT) of the first back buffer", "Lock(WAIT) of the last back buffer",
    "Lock(WAIT) of the front buffer", "Lock(WAIT) of a plain surface",
    "Lock(DONOTWAIT) of a plain surface", "Lock(WAIT) of a texture", "Lock(DONOTWAIT) of a texture",
    "Lock(WAIT) in system memory", "GetDC of the first back buffer", "GetDC of the last back buffer",
    "GetDC of a plain surface", "GetDC of a texture", "Blt(WAIT) to the first back buffer",
    "Blt(DONOTWAIT) to the first back buffer", "BltFast(WAIT) to the first back buffer",
    "BltFast(DONOTWAIT) to the first back buffer", "Blt(DONOTWAIT) to the last back buffer",
    "Blt(DONOTWAIT) to the front buffer", "GetFlipStatus(CANFLIP)", "GetFlipStatus(ISFLIPDONE)",
    "Flip(0)", "Flip(20)" };

static HRESULT dc_of(IDirectDrawSurface7 *on)
{
    HDC dc;
    HRESULT r = IDirectDrawSurface7_GetDC(on, &dc);
    if (!r)
        IDirectDrawSurface7_ReleaseDC(on, dc);
    return r;
}

static HRESULT fill(IDirectDrawSurface7 *on, DWORD flags)
{
    DDBLTFX fx;
    ZeroMemory(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    return IDirectDrawSurface7_Blt(on, NULL, NULL, NULL, DDBLT_COLORFILL | flags, &fx);
}

static HRESULT op(int which)
{
    switch (which) {
    case BACK: return lock(back7, DDLOCK_WAIT);
    case BACK_NOW: return lock(back7, DDLOCK_DONOTWAIT);
    case LAST: return lock(last, DDLOCK_WAIT);
    case FRONT: return lock(front7, DDLOCK_WAIT);
    case PLAIN: return lock(plain, DDLOCK_WAIT);
    case PLAIN_NOW: return lock(plain, DDLOCK_DONOTWAIT);
    case TEXTURE: return lock(texture, DDLOCK_WAIT);
    case TEXTURE_NOW: return lock(texture, DDLOCK_DONOTWAIT);
    case MEMORY: return lock(memory, DDLOCK_WAIT);
    case BACK_DC: return dc_of(back7);
    case LAST_DC: return dc_of(last);
    case PLAIN_DC: return dc_of(plain);
    case TEXTURE_DC: return dc_of(texture);
    case BLT: return fill(back7, DDBLT_WAIT);
    case BLT_NOW: return fill(back7, DDBLT_DONOTWAIT);
    case FAST: return IDirectDrawSurface7_BltFast(back7, 0, 0, plain, NULL, DDBLTFAST_WAIT);
    case FAST_NOW: return IDirectDrawSurface7_BltFast(back7, 0, 0, plain, NULL, DDBLTFAST_DONOTWAIT);
    case BLT_LAST: return fill(last, DDBLT_DONOTWAIT);
    case BLT_FRONT: return fill(front7, DDBLT_DONOTWAIT);
    case CAN_FLIP: return IDirectDrawSurface7_GetFlipStatus(front7, DDGFS_CANFLIP);
    case STATUS: return IDirectDrawSurface7_GetFlipStatus(front7, DDGFS_ISFLIPDONE);
    case AGAIN: return IDirectDrawSurface7_Flip(front7, NULL, 0);
    default: return IDirectDrawSurface7_Flip(front7, NULL, DDFLIP_DONOTWAIT);
    }
}

/* After `flips` flips, how long `which` takes, from ROUNDS places in the
 * frame. */
static void after(int flips, DWORD flags, BOOL in_retrace, int which)
{
    struct sum s = { 0 }, f = { 0 };
    unsigned __int64 t;
    HRESULT r, wrong = 0;
    int i, k, bad = 0, refused = 0;
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        IDirectDraw7_WaitForVerticalBlank(dd7, DDWAITVB_BLOCKBEGIN, NULL);
        t = clocks();
        while (us(t, clocks()) < (in_retrace ? 20 : refresh / 10 + refresh * i / 30))
            ;
        for (k = 0; k < flips; k++) {
            t = clocks();
            refused += IDirectDrawSurface7_Flip(front7, NULL, flags) != 0;
            add(&f, us(t, clocks()));
        }
        t = clocks();
        r = op(which);
        add(&s, us(t, clocks()));
        if (r) {
            bad++;
            wrong = r;
        }
    }
    say("  %d Flip(%X)%s (%u..%u us, %d refused), %s: %u..%u us, mean %u; failed %d (%08X)", flips,
        flags, in_retrace ? " as a retrace begins" : "", f.min, f.max, refused, name[which], s.min, s.max, mean(&s), bad, wrong);
}

/* The chains: made with their back buffers, or a primary surface with a
 * back buffer attached to it, both made through IDirectDraw, since
 * IDirectDraw7 refuses to attach one. */
struct kind {
    DWORD backs, front, attached;
    const char *text;
};

static const struct kind made[] = {
    { 1, 0, 0, "1 back buffer" },
    { 1, DDSCAPS_3DDEVICE, 0, "1 back buffer, DDSCAPS_3DDEVICE" },
    { 2, 0, 0, "2 back buffers" },
    { 2, DDSCAPS_3DDEVICE, 0, "2 back buffers, DDSCAPS_3DDEVICE" },
};

static const struct kind others[] = {
    { 1, DDSCAPS_SYSTEMMEMORY, 0, "1 back buffer, DDSCAPS_SYSTEMMEMORY" },
    { 2, DDSCAPS_SYSTEMMEMORY, 0, "2 back buffers, DDSCAPS_SYSTEMMEMORY" },
    { 0, 0, DDSCAPS_BACKBUFFER | DDSCAPS_VIDEOMEMORY, "a DDSCAPS_BACKBUFFER one attached" },
    { 0, 0, DDSCAPS_BACKBUFFER | DDSCAPS_VIDEOMEMORY | DDSCAPS_3DDEVICE,
      "the same with DDSCAPS_3DDEVICE" },
    { 0, DDSCAPS_3DDEVICE, DDSCAPS_BACKBUFFER | DDSCAPS_VIDEOMEMORY | DDSCAPS_3DDEVICE,
      "the same, to a DDSCAPS_3DDEVICE primary surface" },
    { 0, 0, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY, "a plain surface attached" },
    { 0, 0, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY | DDSCAPS_3DDEVICE,
      "a plain surface with DDSCAPS_3DDEVICE attached" },
};

#define PLAIN_BACK (DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY)
#define BARE_BACK (DDSCAPS_BACKBUFFER | DDSCAPS_VIDEOMEMORY)

/* What an earlier chain does to a later one. */
static const struct kind order[] = {
    { 0, 0, PLAIN_BACK, "a plain surface attached" },
    { 0, 0, PLAIN_BACK | DDSCAPS_3DDEVICE, "a plain surface with DDSCAPS_3DDEVICE attached" },
    { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" },
    { 0, DDSCAPS_3DDEVICE, 0, "a DDSCAPS_3DDEVICE primary surface alone" },
    { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" },
    { 0, 0, PLAIN_BACK, "a plain surface attached" },
    { 1, 0, 0, "1 back buffer" },
    { 0, 0, PLAIN_BACK, "a plain surface attached" },
    { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" },
    { 1, DDSCAPS_3DDEVICE, 0, "1 back buffer, DDSCAPS_3DDEVICE" },
    { 0, 0, PLAIN_BACK, "a plain surface attached" },
    { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" },
    { 0, 0, BARE_BACK | DDSCAPS_3DDEVICE, "the same with DDSCAPS_3DDEVICE" },
    { 0, 0, 0, "a primary surface alone" },
    { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" },
};

static HRESULT attach(const struct kind *kind)
{
    IDirectDraw *dd = NULL;
    IDirectDrawSurface *f = NULL, *b = NULL;
    DDSURFACEDESC d;
    HRESULT r = IDirectDraw7_QueryInterface(dd7, &IID_IDirectDraw, (void **)&dd);
    if (r)
        return r;
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | kind->front;
    r = IDirectDraw_CreateSurface(dd, &d, &f, NULL);
    if (!r && !kind->attached) {
        say("-- %s", kind->text);
        IDirectDrawSurface_Release(f);
        IDirectDraw_Release(dd);
        return S_FALSE;
    }
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = kind->attached;
    d.dwWidth = 800;
    d.dwHeight = 600;
    if (!r)
        r = IDirectDraw_CreateSurface(dd, &d, &b, NULL);
    if (r)
        say("  CreateSurface: %08X", r);
    if (!r && (r = IDirectDrawSurface_AddAttachedSurface(f, b)) != 0)
        say("  AddAttachedSurface: %08X", r);
    if (!r)
        r = IDirectDrawSurface_QueryInterface(f, &IID_IDirectDrawSurface7, (void **)&front7);
    if (!r)
        r = IDirectDrawSurface_QueryInterface(b, &IID_IDirectDrawSurface7, (void **)&back7);
    if (b)
        IDirectDrawSurface_Release(b);
    if (f)
        IDirectDrawSurface_Release(f);
    IDirectDraw_Release(dd);
    return r;
}

static BOOL chain(const struct kind *kind)
{
    DDSURFACEDESC2 d;
    DDSCAPS2 c;
    HRESULT r;
    front7 = back7 = last = NULL;
    ZeroMemory(&d, sizeof d);
    ZeroMemory(&c, sizeof c);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | kind->front;
    if (kind->backs) {
        d.dwFlags |= DDSD_BACKBUFFERCOUNT;
        d.ddsCaps.dwCaps |= DDSCAPS_FLIP | DDSCAPS_COMPLEX;
        d.dwBackBufferCount = kind->backs;
    }
    r = kind->backs ? IDirectDraw7_CreateSurface(dd7, &d, &front7, NULL) : attach(kind);
    c.dwCaps = DDSCAPS_BACKBUFFER;
    if (!r && kind->backs)
        r = IDirectDrawSurface7_GetAttachedSurface(front7, &c, &back7);
    c.dwCaps = DDSCAPS_FLIP;
    if (!r && kind->backs > 1)
        r = IDirectDrawSurface7_GetAttachedSurface(back7, &c, &last);
    if (r == S_FALSE)
        return FALSE;
    say("-- %s: %08X", kind->text, r);
    if (!r) {
        IDirectDrawSurface7_GetCaps(front7, &c);
        say("  caps %08X", c.dwCaps);
        IDirectDrawSurface7_GetCaps(back7, &c);
        say("  caps of the back buffer %08X", c.dwCaps);
    }
    return !r;
}

static IDirectDrawSurface7 *beside(DWORD caps)
{
    IDirectDrawSurface7 *s = NULL;
    DDSURFACEDESC2 d;
    HRESULT r;
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = caps;
    d.dwWidth = d.dwHeight = 64;
    r = IDirectDraw7_CreateSurface(dd7, &d, &s, NULL);
    if (r)
        say("a surface beside the chain, caps %X: %08X", caps, r);
    return s;
}

/* What the other parts leave out, as REST.EXE: a flip, for some a second
 * one with its own flags and target, and a call that doesn't wait. */
static IDirectDrawSurface7 *render, *depth, *texture16;

static IDirectDrawSurface7 *formatted(DWORD caps, DWORD kind)
{
    IDirectDrawSurface7 *s = NULL;
    DDSURFACEDESC2 d;
    HRESULT r;
    ZeroMemory(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.ddsCaps.dwCaps = caps | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = kind;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = kind == DDPF_RGB ? 0xF800 : 0;
    d.ddpfPixelFormat.dwGBitMask = kind == DDPF_RGB ? 0x7E0 : 0xFFFF;
    d.ddpfPixelFormat.dwBBitMask = kind == DDPF_RGB ? 0x1F : 0;
    r = IDirectDraw7_CreateSurface(dd7, &d, &s, NULL);
    if (r)
        say("a surface of its own format, caps %X: %08X", caps, r);
    return s;
}

enum { R_BACK, R_BACK_NOW, R_LAST_NOW, R_FRONT_NOW, R_PLAIN_NOW, R_BACK_DC, R_BLT_NOW, R_STATUS,
       R_RENDER, R_DEPTH, R_TEXTURE, R_FLIP_20, R_FLIP_28, R_FLIP_8 };
static const char *const rest_name[] = { "Lock(WAIT) of the first back buffer",
    "Lock(DONOTWAIT) of the first back buffer", "Lock(DONOTWAIT) of the last back buffer",
    "Lock(DONOTWAIT) of the front buffer", "Lock(DONOTWAIT) of a plain surface",
    "GetDC of the first back buffer", "Blt(DONOTWAIT) to the first back buffer",
    "GetFlipStatus(ISFLIPDONE)", "Lock(DONOTWAIT) of a surface with DDSCAPS_3DDEVICE",
    "Lock(DONOTWAIT) of a Z buffer", "Lock(WAIT) of a 16-bit texture", "Flip(20)", "Flip(28)",
    "Flip(8)" };

static HRESULT rest_op(int which)
{
    switch (which) {
    case R_BACK: return lock(back7, DDLOCK_WAIT);
    case R_BACK_NOW: return lock(back7, DDLOCK_DONOTWAIT);
    case R_LAST_NOW: return lock(last, DDLOCK_DONOTWAIT);
    case R_FRONT_NOW: return lock(front7, DDLOCK_DONOTWAIT);
    case R_PLAIN_NOW: return lock(plain, DDLOCK_DONOTWAIT);
    case R_BACK_DC: return dc_of(back7);
    case R_BLT_NOW: return fill(back7, DDBLT_DONOTWAIT);
    case R_STATUS: return IDirectDrawSurface7_GetFlipStatus(front7, DDGFS_ISFLIPDONE);
    case R_RENDER: return lock(render, DDLOCK_DONOTWAIT);
    case R_DEPTH: return lock(depth, DDLOCK_DONOTWAIT);
    case R_TEXTURE: return lock(texture16, DDLOCK_WAIT);
    case R_FLIP_20: return IDirectDrawSurface7_Flip(front7, NULL, DDFLIP_DONOTWAIT);
    case R_FLIP_28: return IDirectDrawSurface7_Flip(front7, NULL, DDFLIP_DONOTWAIT | DDFLIP_NOVSYNC);
    default: return IDirectDrawSurface7_Flip(front7, NULL, DDFLIP_NOVSYNC);
    }
}

struct step {
    int first_last;  /* the first flip names the last back buffer */
    DWORD second;    /* the second flip's flags, 0 for none */
    int second_last;
    int which;
};

static const struct step steps[] = {
    { 0, 0, 0, R_RENDER }, { 0, 0, 0, R_DEPTH }, { 0, 0, 0, R_TEXTURE },
    { 0, 0, 0, R_FLIP_28 }, { 0, 0, 0, R_FLIP_8 },
    { 0, 0x20, 0, R_BACK }, { 0, 0x20, 0, R_BACK_NOW }, { 0, 0x20, 0, R_LAST_NOW },
    { 0, 0x20, 0, R_FRONT_NOW }, { 0, 0x20, 0, R_PLAIN_NOW }, { 0, 0x20, 0, R_BACK_DC },
    { 0, 0x20, 0, R_BLT_NOW }, { 0, 0x20, 0, R_STATUS }, { 0, 0x20, 0, R_RENDER },
    { 0, 0x28, 0, R_BACK_NOW }, { 0, 0x28, 0, R_LAST_NOW },
    { 0, 0x20, 1, R_BACK_NOW }, { 0, 0x20, 1, R_LAST_NOW },
    { 1, 0, 0, R_BACK_NOW }, { 1, 0, 0, R_LAST_NOW }, { 1, 0, 0, R_FRONT_NOW },
    { 1, 0, 0, R_FLIP_20 }, { 1, 0x20, 0, R_BACK_NOW },
};

static void rest(const struct step *step)
{
    struct sum s = { 0 };
    unsigned __int64 t;
    HRESULT r, wrong = 0;
    int i, bad = 0, first = 0, second = 0;
    if (!last && (step->first_last || step->second_last || step->which == R_LAST_NOW))
        return;
    if ((step->which == R_RENDER && !render) || (step->which == R_DEPTH && !depth)
        || (step->which == R_TEXTURE && !texture16))
        return;
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        IDirectDraw7_WaitForVerticalBlank(dd7, DDWAITVB_BLOCKBEGIN, NULL);
        t = clocks();
        while (us(t, clocks()) < refresh / 10 + refresh * i / 30)
            ;
        first += IDirectDrawSurface7_Flip(front7, step->first_last ? last : NULL, DDFLIP_DONOTWAIT) != 0;
        if (step->second)
            second += IDirectDrawSurface7_Flip(front7, step->second_last ? last : NULL, step->second) != 0;
        t = clocks();
        r = rest_op(step->which);
        add(&s, us(t, clocks()));
        if (r) {
            bad++;
            wrong = r;
        }
    }
    if (step->second)
        say("  Flip(20%s) (%d refused), Flip(%X%s) (%d refused), %s: %u..%u us, mean %u; failed %d (%08X)",
            step->first_last ? ", the last" : "", first, step->second, step->second_last ? ", the last" : "",
            second, rest_name[step->which], s.min, s.max, mean(&s), bad, wrong);
    else
        say("  Flip(20%s) (%d refused), %s: %u..%u us, mean %u; failed %d (%08X)",
            step->first_last ? ", the last" : "", first, rest_name[step->which], s.min, s.max, mean(&s),
            bad, wrong);
}

/* Whether the queue that a released primary surface left on goes off with
 * the mode. */
static void queue_and_mode(void)
{
    static const struct kind alone = { 0, DDSCAPS_3DDEVICE, 0, "a DDSCAPS_3DDEVICE primary surface alone" };
    static const struct kind attached = { 0, 0, BARE_BACK, "a DDSCAPS_BACKBUFFER one attached" };
    static const struct step status = { 0, 0, 0, R_STATUS };
    int i;
    for (i = 0; i < 3; i++) {
        if (i == 1) {
            say("-- 8 bits and 16 again: %08X",
                IDirectDraw7_SetDisplayMode(dd7, 800, 600, 8, 0, 0)
                    | IDirectDraw7_SetDisplayMode(dd7, 800, 600, 16, 0, 0));
            pump(1000);
        }
        if (i == 0)
            chain(&alone);
        if (!chain(&attached))
            continue;
        rest(&status);
        pump(100);
        IDirectDrawSurface7_Release(back7);
        IDirectDrawSurface7_Release(front7);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int cmd)
{
    WNDCLASSA c;
    unsigned __int64 t;
    HWND wnd;
    HRESULT r;
    DDDEVICEIDENTIFIER2 id;
    int bits, n, k, i;
    char self[MAX_PATH];
    BOOL more, sequence, others_too;
    (void)prev; (void)args; (void)cmd;
    out = CreateFileA("C:\\PRB\\CHAINS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    /* The run= line of WIN.INI passes no arguments. */
    GetModuleFileNameA(NULL, self, sizeof self);
    CharUpperA(self);
    more = lstrlenA(self) > 8 && !lstrcmpA(self + lstrlenA(self) - 8, "MORE.EXE");
    sequence = lstrlenA(self) > 9 && !lstrcmpA(self + lstrlenA(self) - 9, "ORDER.EXE");
    others_too = lstrlenA(self) > 8 && !lstrcmpA(self + lstrlenA(self) - 8, "REST.EXE");
    ZeroMemory(&c, sizeof c);
    c.lpfnWndProc = DefWindowProcA;
    c.hInstance = inst;
    c.lpszClassName = "chains";
    RegisterClassA(&c);
    wnd = CreateWindowExA(0, "chains", "chains", WS_POPUP | WS_VISIBLE, 0, 0, 800, 600, NULL, NULL, inst, NULL);
    pump(500);
    calibrate();
    for (n = 0; n < (sequence ? 1 : more ? 2 : 3); n++) {
        bits = n == 0 ? 16 : n == 1 ? 8 : 32;
        r = DirectDrawCreateEx(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL);
        if (!r)
            r = IDirectDraw7_SetCooperativeLevel(dd7, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
        if (!r)
            r = IDirectDraw7_SetDisplayMode(dd7, 800, 600, bits, 0, 0);
        pump(2000);
        if (r) {
            say("%d bits: %08X", bits, r);
            continue;
        }
        ZeroMemory(&id, sizeof id);
        if (bits == 16 && !IDirectDraw7_GetDeviceIdentifier(dd7, &id, 0))
            say("card %s, driver %s %u.%u.%u.%u", id.szDescription, id.szDriver,
                HIWORD(id.liDriverVersion.HighPart), LOWORD(id.liDriverVersion.HighPart),
                HIWORD(id.liDriverVersion.LowPart), LOWORD(id.liDriverVersion.LowPart));
        for (i = 0; i < 10; i++)
            IDirectDraw7_WaitForVerticalBlank(dd7, DDWAITVB_BLOCKBEGIN, NULL);
        t = clocks();
        for (i = 0; i < 100; i++)
            IDirectDraw7_WaitForVerticalBlank(dd7, DDWAITVB_BLOCKBEGIN, NULL);
        refresh = us(t, clocks()) / 100;
        say("== 800x600, %d bits: a refresh is %u us", bits, refresh);
        plain = beside(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY);
        texture = bits != 8 ? beside(DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY) : NULL;
        memory = beside(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY);
        if (others_too) {
            /* A change of the mode loses the surfaces. */
            if (bits == 16)
                queue_and_mode();
            IDirectDraw7_RestoreAllSurfaces(dd7);
            render = beside(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY | DDSCAPS_3DDEVICE);
            depth = formatted(DDSCAPS_ZBUFFER, DDPF_ZBUFFER);
            texture16 = formatted(DDSCAPS_TEXTURE, DDPF_RGB);
        }
        for (k = 0; k < (sequence ? 15 : more ? 7 : 4); k++) {
            if (!chain(sequence ? &order[k] : more ? &others[k] : &made[k])) {
                if (back7)
                    IDirectDrawSurface7_Release(back7);
                if (front7)
                    IDirectDrawSurface7_Release(front7);
                continue;
            }
            if (others_too) {
                for (i = 0; i < (int)(sizeof steps / sizeof *steps); i++)
                    rest(&steps[i]);
                pump(100);
                if (last)
                    IDirectDrawSurface7_Release(last);
                IDirectDrawSurface7_Release(back7);
                IDirectDrawSurface7_Release(front7);
                continue;
            }
            if (sequence) {
                after(1, DDFLIP_DONOTWAIT, FALSE, STATUS);
                after(1, DDFLIP_DONOTWAIT, FALSE, PLAIN_NOW);
                after(1, DDFLIP_DONOTWAIT, FALSE, AGAIN_NOW);
                pump(100);
                IDirectDrawSurface7_Release(back7);
                IDirectDrawSurface7_Release(front7);
                continue;
            }
            for (i = 0; i < OPS; i++)
                if ((last || (i != LAST && i != LAST_DC && i != BLT_LAST))
                    && (texture || (i != TEXTURE && i != TEXTURE_NOW && i != TEXTURE_DC)))
                    after(1, DDFLIP_DONOTWAIT, FALSE, i);
            after(2, DDFLIP_DONOTWAIT, FALSE, BACK);
            after(2, 0, FALSE, BACK);
            after(3, DDFLIP_DONOTWAIT, FALSE, AGAIN);
            after(1, DDFLIP_DONOTWAIT, TRUE, last ? LAST : BACK);
            after(1, DDFLIP_DONOTWAIT, TRUE, AGAIN);
            after(1, DDFLIP_NOVSYNC, FALSE, last ? LAST : BACK);
            after(1, DDFLIP_NOVSYNC, FALSE, AGAIN_NOW);
            pump(100);
            if (last)
                IDirectDrawSurface7_Release(last);
            IDirectDrawSurface7_Release(back7);
            IDirectDrawSurface7_Release(front7);
        }
        if (plain)
            IDirectDrawSurface7_Release(plain);
        if (texture)
            IDirectDrawSurface7_Release(texture);
        if (memory)
            IDirectDrawSurface7_Release(memory);
        if (render)
            IDirectDrawSurface7_Release(render);
        if (depth)
            IDirectDrawSurface7_Release(depth);
        if (texture16)
            IDirectDrawSurface7_Release(texture16);
        render = depth = texture16 = NULL;
        IDirectDraw7_RestoreDisplayMode(dd7);
        IDirectDraw7_Release(dd7);
        pump(500);
    }
    say("done");
    CloseHandle(out);
    return 0;
}
