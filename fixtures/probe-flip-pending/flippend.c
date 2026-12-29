/* What waits for a flip that is still to show (#5021). See README.md.
 * Log: C:\PRB\FLIPPEND.TXT, ends with "done". */
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define INITGUID
#define DIRECT3D_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

#define W 800
#define H 600
#define ROUNDS 24
#define GAME (DDFLIP_NOVSYNC | DDFLIP_DONOTWAIT)

int _fltused;

static HANDLE out;
static IDirectDraw7 *dd;
static IDirectDrawSurface7 *front, *back, *last, *target, *plain, *texture, *depth, *memory;
static IDirect3D7 *d3d;
static IDirect3DDevice7 *dev;
static HWND wnd;
static LARGE_INTEGER freq;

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

static void zero(void *p, DWORD n)
{
    volatile BYTE *b = p;
    while (n--)
        *b++ = 0;
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProcA(w, m, a, b);
}

static void pump(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(5);
    } while (GetTickCount() - start < ms);
}

/* Microseconds. The counter's high part changes once an hour, which one
 * run doesn't reach, and a difference is right across it. */
static DWORD now(void)
{
    LARGE_INTEGER t;
    DWORD q, r;
    QueryPerformanceCounter(&t);
    /* 1193182 or a clock that goes up to some MHz: ticks times 1000 by
     * the ticks of a millisecond, with a base to keep them small. */
    {
        static DWORD base;
        if (!base)
            base = t.LowPart;
        q = t.LowPart - base;
    }
    r = freq.LowPart / 1000;
    return q / r * 1000 + q % r * 1000 / r;
}

static HRESULT flip(DWORD flags)
{
    return IDirectDrawSurface7_Flip(front, target, flags);
}

static HRESULT lock_of(IDirectDrawSurface7 *on, DWORD flags)
{
    DDSURFACEDESC2 d;
    HRESULT r;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    r = IDirectDrawSurface7_Lock(on, NULL, &d, flags, NULL);
    if (!r) {
        *(volatile WORD *)d.lpSurface = 0;
        IDirectDrawSurface7_Unlock(on, NULL);
    }
    return r;
}

static HRESULT lock(DWORD flags)
{
    return lock_of(back, flags);
}

static HRESULT blt(DWORD flags)
{
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    return IDirectDrawSurface7_Blt(back, NULL, NULL, NULL, DDBLT_COLORFILL | flags, &fx);
}

static HRESULT bltfast(DWORD flags)
{
    return IDirectDrawSurface7_BltFast(back, 0, 0, plain, NULL, DDBLTFAST_NOCOLORKEY | flags);
}

/* 64x64 pixels from one surface to another, or filled if `from` is NULL. */
static HRESULT blt_of(IDirectDrawSurface7 *to, IDirectDrawSurface7 *from, DWORD flags)
{
    DDBLTFX fx;
    RECT r = { 0, 0, 64, 64 };
    zero(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    return IDirectDrawSurface7_Blt(to, &r, from, from ? &r : NULL,
                                   (from ? 0 : DDBLT_COLORFILL) | flags, &fx);
}

/* GetDC has no flags. */
static HRESULT getdc(IDirectDrawSurface7 *on)
{
    HDC dc;
    HRESULT r = IDirectDrawSurface7_GetDC(on, &dc);
    if (!r) {
        SetPixel(dc, 0, 0, 0);
        IDirectDrawSurface7_ReleaseDC(on, dc);
    }
    return r;
}

/* A black quad over the screen, as the game's loading screen draws it. */
static HRESULT quad(void)
{
    static D3DTLVERTEX v[4];
    int i;
    for (i = 0; i < 4; i++) {
        v[i].sx = i & 1 ? (float)W : 0.0f;
        v[i].sy = i & 2 ? (float)H : 0.0f;
        v[i].sz = 0.0f;
        v[i].rhw = 1.0f;
        v[i].color = 0xFF000000;
    }
    return IDirect3DDevice7_DrawPrimitive(dev, D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, 0);
}

static HRESULT scene(void)
{
    HRESULT r, e;
    if (!dev)
        return 1;
    r = IDirect3DDevice7_BeginScene(dev);
    if (r)
        return r;
    r = quad();
    e = IDirect3DDevice7_EndScene(dev);
    return r ? r : e;
}

enum { NOTHING, CAN_FLIP, FLIP_DONE, LOCK_NOW, LOCK_WAIT, LOCK_PLAIN, BLT_NOW, BLT_WAIT,
       BLT_PLAIN, FAST_NOW, FAST_WAIT, FAST_PLAIN, GET_DC,
       FRONT_NOW, FRONT_LOCK, OTHER_NOW, OTHER_LOCK, OTHER_DC,
       TEXTURE_NOW, TEXTURE_LOCK, MEMORY_NOW, MEMORY_LOCK, MEMORY_DC, CLEAR, SCENE, OPS, LAST_NOW,
       FRONT_DC, TEXTURE_DC, DEPTH_NOW, DEPTH_LOCK, TO_GDI, FROM_NOW, FROM_WAIT,
       FILL_FRONT, FILL_OTHER, FILL_MEMORY, FROM_FRONT, FROM_MEMORY, FAST_FROM, FAST_FRONT,
       FAST_MEMORY, OLD_BLT_MEMORY, OLD_FAST_MEMORY,
       CAN_BLT, BLT_DONE, OTHER_CAN_BLT, RETRACE, RETRACE_END, FLIP_WAIT, FLIP_AGAIN, CLEAR_DEPTH,
       BEGIN_SCENE, DRAW, END_SCENE };
static const char *const op_name[] = {
    "nothing", "GetFlipStatus(CANFLIP)", "GetFlipStatus(ISFLIPDONE)", "Lock(DONOTWAIT)",
    "Lock(WAIT)", "Lock(0)", "Blt(DONOTWAIT)", "Blt(WAIT)", "Blt(0)",
    "BltFast(DONOTWAIT)", "BltFast(WAIT)", "BltFast(0)", "GetDC",
    "Lock(DONOTWAIT) of the front", "Lock(0) of the front", "Lock(DONOTWAIT) outside the chain",
    "Lock(0) outside the chain", "GetDC outside the chain",
    "Lock(DONOTWAIT) of a texture", "Lock(0) of a texture", "Lock(DONOTWAIT) in system memory",
    "Lock(0) in system memory", "GetDC in system memory", "Clear", "scene", "",
    "Lock(DONOTWAIT) of the last back buffer", "GetDC of the front", "GetDC of a texture",
    "Lock(DONOTWAIT) of a Z buffer", "Lock(0) of a Z buffer", "FlipToGDISurface",
    "Blt(DONOTWAIT) from the back buffer to a plain surface",
    "Blt(WAIT) from the back buffer to a plain surface",
    "Blt(DONOTWAIT), a fill of the front", "Blt(DONOTWAIT), a fill of a plain surface",
    "Blt(DONOTWAIT), a fill in system memory", "Blt(DONOTWAIT) from the front to a plain surface",
    "Blt(DONOTWAIT) from system memory to the back buffer",
    "BltFast(DONOTWAIT) from the back buffer to a plain surface",
    "BltFast(DONOTWAIT) from a plain surface to the front",
    "BltFast(DONOTWAIT) from system memory to the back buffer",
    "IDirectDrawSurface Blt(0) from system memory to the back buffer",
    "IDirectDrawSurface BltFast(0) from system memory to the back buffer",
    "GetBltStatus(CANBLT)", "GetBltStatus(ISBLTDONE)", "GetBltStatus(CANBLT) of a plain surface",
    "WaitForVerticalBlank(BLOCKBEGIN)", "WaitForVerticalBlank(BLOCKEND)", "Flip(01)", "Flip(20)",
    "Clear of the Z buffer only",
    "BeginScene", "DrawPrimitive", "EndScene" };

static HRESULT op(int which)
{
    switch (which) {
    case CAN_FLIP: return IDirectDrawSurface7_GetFlipStatus(front, DDGFS_CANFLIP);
    case FLIP_DONE: return IDirectDrawSurface7_GetFlipStatus(front, DDGFS_ISFLIPDONE);
    case LOCK_NOW: return lock(DDLOCK_DONOTWAIT);
    case LOCK_WAIT: return lock(DDLOCK_WAIT);
    case LOCK_PLAIN: return lock(0);
    case BLT_NOW: return blt(DDBLT_DONOTWAIT);
    case BLT_WAIT: return blt(DDBLT_WAIT);
    case BLT_PLAIN: return blt(0);
    case FAST_NOW: return bltfast(DDBLTFAST_DONOTWAIT);
    case FAST_WAIT: return bltfast(DDBLTFAST_WAIT);
    case FAST_PLAIN: return bltfast(0);
    case GET_DC: return getdc(back);
    case FRONT_NOW: return lock_of(front, DDLOCK_DONOTWAIT);
    case FRONT_LOCK: return lock_of(front, 0);
    case OTHER_NOW: return lock_of(plain, DDLOCK_DONOTWAIT);
    case OTHER_LOCK: return lock_of(plain, 0);
    case OTHER_DC: return getdc(plain);
    case TEXTURE_NOW: return lock_of(texture, DDLOCK_DONOTWAIT);
    case TEXTURE_LOCK: return lock_of(texture, 0);
    case MEMORY_NOW: return lock_of(memory, DDLOCK_DONOTWAIT);
    case MEMORY_LOCK: return lock_of(memory, 0);
    case MEMORY_DC: return getdc(memory);
    case CLEAR:
        return dev ? IDirect3DDevice7_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0, 1.0f, 0) : 1;
    case SCENE: return scene();
    case LAST_NOW: return lock_of(last, DDLOCK_DONOTWAIT);
    case FRONT_DC: return getdc(front);
    case TEXTURE_DC: return getdc(texture);
    case DEPTH_NOW: return lock_of(depth, DDLOCK_DONOTWAIT);
    case DEPTH_LOCK: return lock_of(depth, 0);
    case TO_GDI: return IDirectDraw7_FlipToGDISurface(dd);
    case FROM_NOW: return blt_of(plain, back, DDBLT_DONOTWAIT);
    case FROM_WAIT: return blt_of(plain, back, DDBLT_WAIT);
    case FILL_FRONT: return blt_of(front, NULL, DDBLT_DONOTWAIT);
    case FILL_OTHER: return blt_of(plain, NULL, DDBLT_DONOTWAIT);
    case FILL_MEMORY: return blt_of(memory, NULL, DDBLT_DONOTWAIT);
    case FROM_FRONT: return blt_of(plain, front, DDBLT_DONOTWAIT);
    case FROM_MEMORY: return blt_of(back, memory, DDBLT_DONOTWAIT);
    case FAST_FROM: {
        RECT r = { 0, 0, 64, 64 };
        return IDirectDrawSurface7_BltFast(plain, 0, 0, back, &r, DDBLTFAST_DONOTWAIT);
    }
    case FAST_FRONT:
        return IDirectDrawSurface7_BltFast(front, 0, 0, plain, NULL, DDBLTFAST_DONOTWAIT);
    case FAST_MEMORY:
        return IDirectDrawSurface7_BltFast(back, 0, 0, memory, NULL, DDBLTFAST_DONOTWAIT);
    case OLD_BLT_MEMORY:
    case OLD_FAST_MEMORY: {
        RECT to = { 0, 0, 64, 64 };
        IDirectDrawSurface *b, *m;
        HRESULT r = IDirectDrawSurface7_QueryInterface(back, &IID_IDirectDrawSurface, (void **)&b);
        if (r)
            return r;
        IDirectDrawSurface7_QueryInterface(memory, &IID_IDirectDrawSurface, (void **)&m);
        r = which == OLD_BLT_MEMORY ? IDirectDrawSurface_Blt(b, &to, m, NULL, 0, NULL)
                                    : IDirectDrawSurface_BltFast(b, 0, 0, m, NULL, 0);
        IDirectDrawSurface_Release(m);
        IDirectDrawSurface_Release(b);
        return r;
    }
    case CAN_BLT: return IDirectDrawSurface7_GetBltStatus(back, DDGBS_CANBLT);
    case BLT_DONE: return IDirectDrawSurface7_GetBltStatus(back, DDGBS_ISBLTDONE);
    case OTHER_CAN_BLT: return IDirectDrawSurface7_GetBltStatus(plain, DDGBS_CANBLT);
    case RETRACE: return IDirectDraw7_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
    case RETRACE_END: return IDirectDraw7_WaitForVerticalBlank(dd, DDWAITVB_BLOCKEND, NULL);
    case FLIP_WAIT: return flip(DDFLIP_WAIT);
    case FLIP_AGAIN: return flip(DDFLIP_DONOTWAIT);
    case CLEAR_DEPTH:
        return IDirect3DDevice7_Clear(dev, 0, NULL, D3DCLEAR_ZBUFFER, 0, 1.0f, 0);
    case BEGIN_SCENE: return IDirect3DDevice7_BeginScene(dev);
    case DRAW: return quad();
    case END_SCENE: return IDirect3DDevice7_EndScene(dev);
    }
    return 0;
}

struct sum {
    HRESULT code[3];
    DWORD count[3], least, most, total, n;
};

static void add(struct sum *s, HRESULT r, DWORD us)
{
    int i;
    for (i = 0; i < 2 && s->count[i] && s->code[i] != r; i++)
        ;
    s->code[i] = r;
    s->count[i]++;
    if (!s->n || us < s->least)
        s->least = us;
    if (us > s->most)
        s->most = us;
    s->total += us;
    s->n++;
}

static void show(const char *what, struct sum *s)
{
    char codes[128];
    int i;
    codes[0] = 0;
    for (i = 0; i < 3 && s->count[i]; i++)
        wsprintfA(codes + lstrlenA(codes), " %08lX x%lu", s->code[i], s->count[i]);
    say("    %s:%s, %lu to %lu us, mean %lu", what, codes, s->least, s->most, s->total / s->n);
}

/* Flip at the retrace, `which`, and flip again with `flags`, ROUNDS
 * times, each a little later in the frame and with no flip pending. */
static void pair(int which, DWORD flags)
{
    struct sum a, o, b;
    DWORD t0, t1, t2, t3;
    HRESULT ra, ro, rb;
    int i;
    zero(&a, sizeof a);
    zero(&o, sizeof o);
    zero(&b, sizeof b);
    say("  %s, then Flip(%02lX)", op_name[which], flags);
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        t0 = now();
        while (now() - t0 < (DWORD)i * 700)
            ;
        t0 = now();
        ra = flip(DDFLIP_DONOTWAIT);
        t1 = now();
        ro = op(which);
        t2 = now();
        rb = flip(flags);
        t3 = now();
        add(&a, ra, t1 - t0);
        add(&o, ro, t2 - t1);
        add(&b, rb, t3 - t2);
    }
    show("first Flip(20)", &a);
    if (which != NOTHING)
        show(op_name[which], &o);
    show("second Flip", &b);
}

/* The first IDirectDrawSurface, where a call waits only when asked to. */
static void oldest(void)
{
    static const char *const names[] = { "Lock(0)", "Lock(WAIT)", "Blt(0)", "Blt(WAIT)",
        "BltFast(0)", "BltFast(WAIT)", "GetDC", "Flip(0)", "Flip(WAIT)" };
    IDirectDrawSurface *f, *b, *p;
    DDSURFACEDESC d;
    DDBLTFX fx;
    struct sum s;
    HRESULT r;
    HDC dc;
    DWORD t;
    int i, k;
    if (IDirectDrawSurface7_QueryInterface(front, &IID_IDirectDrawSurface, (void **)&f)
        || IDirectDrawSurface7_QueryInterface(back, &IID_IDirectDrawSurface, (void **)&b)
        || IDirectDrawSurface7_QueryInterface(plain, &IID_IDirectDrawSurface, (void **)&p)) {
        say("no IDirectDrawSurface");
        return;
    }
    say("IDirectDrawSurface, after Flip(0):");
    for (k = 0; k < 9; k++) {
        zero(&s, sizeof s);
        for (i = 0; i < ROUNDS; i++) {
            pump(60);
            IDirectDrawSurface_Flip(f, NULL, 0);
            t = now();
            switch (k) {
            case 0:
            case 1:
                zero(&d, sizeof d);
                d.dwSize = sizeof d;
                r = IDirectDrawSurface_Lock(b, NULL, &d, k ? DDLOCK_WAIT : 0, NULL);
                if (!r)
                    IDirectDrawSurface_Unlock(b, NULL);
                break;
            case 2:
            case 3:
                zero(&fx, sizeof fx);
                fx.dwSize = sizeof fx;
                r = IDirectDrawSurface_Blt(b, NULL, NULL, NULL,
                                           DDBLT_COLORFILL | (k == 3 ? DDBLT_WAIT : 0), &fx);
                break;
            case 4:
            case 5:
                r = IDirectDrawSurface_BltFast(b, 0, 0, p, NULL, k == 5 ? DDBLTFAST_WAIT : 0);
                break;
            case 6:
                r = IDirectDrawSurface_GetDC(b, &dc);
                if (!r)
                    IDirectDrawSurface_ReleaseDC(b, dc);
                break;
            default:
                r = IDirectDrawSurface_Flip(f, NULL, k == 8 ? DDFLIP_WAIT : 0);
            }
            add(&s, r, now() - t);
        }
        show(names[k], &s);
    }
}

/* The game's order: frames that flip without the retrace, then its
 * loading screen, which draws and flips at the retrace twice. */
static void game(int frames)
{
    struct sum f, s1, a, s2, b;
    DWORD t[5];
    HRESULT r[4];
    int i, k, refused = 0;
    zero(&f, sizeof f);
    zero(&s1, sizeof s1);
    zero(&a, sizeof a);
    zero(&s2, sizeof s2);
    zero(&b, sizeof b);
    say("the game's order after %d frames", frames);
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        for (k = 0; k < frames; k++) {
            HRESULT q;
            t[0] = now();
            scene();
            q = flip(GAME);
            add(&f, q, now() - t[0]);
        }
        t[0] = now();
        r[0] = scene();
        t[1] = now();
        r[1] = flip(DDFLIP_DONOTWAIT);
        t[2] = now();
        r[2] = scene();
        t[3] = now();
        r[3] = flip(DDFLIP_DONOTWAIT);
        t[4] = now();
        add(&s1, r[0], t[1] - t[0]);
        add(&a, r[1], t[2] - t[1]);
        add(&s2, r[2], t[3] - t[2]);
        add(&b, r[3], t[4] - t[3]);
        refused += (r[1] != 0) + (r[3] != 0);
    }
    say("    %d of the loading screen's %d flips refused", refused, 2 * ROUNDS);
    if (frames)
        show("scene and Flip(28)", &f);
    show("scene", &s1);
    show("Flip(20)", &a);
    show("scene", &s2);
    show("Flip(20)", &b);
}

/* A fault ends the log with where it was, instead of leaving it open. */
static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    MEMORY_BASIC_INFORMATION m;
    char name[MAX_PATH];
    void *at = e->ExceptionRecord->ExceptionAddress;
    name[0] = 0;
    if (VirtualQuery(at, &m, sizeof m))
        GetModuleFileNameA(m.AllocationBase, name, sizeof name);
    say("fault %08lX at %08lX, in %s", e->ExceptionRecord->ExceptionCode, (DWORD)at, name);
    say("eax %08lX ecx %08lX edx %08lX, address %08lX", e->ContextRecord->Eax,
        e->ContextRecord->Ecx, e->ContextRecord->Edx, e->ExceptionRecord->ExceptionInformation[1]);
    say("done");
    CloseHandle(out);
    ExitProcess(1);
    return EXCEPTION_EXECUTE_HANDLER;
}

/* Whether the command line has `word`: "rgb" takes the software device,
 * "sync" runs only `sync`, and "more" only `more`. WIN.INI's run= line
 * passes no arguments, so the program's own name counts: SYNC.EXE. */
static BOOL wants(const char *word)
{
    const char *c = GetCommandLineA();
    int i;
    for (; *c; c++) {
        for (i = 0; word[i] && (c[i] | 0x20) == word[i]; i++)
            ;
        if (!word[i])
            return TRUE;
    }
    return FALSE;
}

/* BURST flips in a row, from none pending: the time of each, and what
 * GetFlipStatus says after it. With `draws`, a scene before each. */
#define BURST 12
static void burst(DWORD flags, BOOL draws)
{
    struct sum f[BURST], g[BURST];
    DWORD t;
    HRESULT r;
    int i, k;
    zero(f, sizeof f);
    zero(g, sizeof g);
    say("  %d times%s Flip(%02lX):", BURST, draws ? " a scene and" : "", flags);
    for (i = 0; i < ROUNDS; i++) {
        pump(250);
        t = now();
        while (now() - t < (DWORD)i * 700)
            ;
        for (k = 0; k < BURST; k++) {
            if (draws)
                scene();
            t = now();
            r = flip(flags);
            add(&f[k], r, now() - t);
            t = now();
            r = IDirectDrawSurface7_GetFlipStatus(front, DDGFS_ISFLIPDONE);
            add(&g[k], r, now() - t);
        }
    }
    for (k = 0; k < BURST; k++) {
        char n[24];
        wsprintfA(n, "flip %d", k + 1);
        show(n, &f[k]);
        if (g[k].count[1] || g[k].code[0])
            show("  ISFLIPDONE", &g[k]);
    }
}

/* `n` flips, then a call that waits for what is still to show. */
static void drain(int n, DWORD flags, int which)
{
    struct sum s;
    DWORD t;
    HRESULT r;
    int i, k;
    zero(&s, sizeof s);
    for (i = 0; i < ROUNDS; i++) {
        pump(250);
        for (k = 0; k < n; k++)
            flip(flags);
        t = now();
        r = op(which);
        add(&s, r, now() - t);
    }
    say("  after %d Flip(%02lX):", n, flags);
    show(op_name[which], &s);
}

static HRESULT CALLBACK found(char *what, char *name, D3DDEVICEDESC7 *d, void *any)
{
    say("Direct3D device: %s", name);
    return D3DENUMRET_OK;
}

/* The time of 60 flips at the retrace, each tried until it goes. A flip
 * that isn't made within a second ends it. */
static void refresh(void)
{
    DWORD t = now(), last = t, tries = 0;
    HRESULT r = 0;
    int i;
    say("  60 flips, each tried until it is made:");
    for (i = 0; i < 60; i++) {
        last = now();
        while ((r = flip(DDFLIP_DONOTWAIT)) != 0 && now() - last < 1000000)
            tries++;
        if (r)
            break;
    }
    say("    %d made in %lu us, %lu refused, the last answer %08lX", i, now() - t, tries, r);
}

/* Where `make_chain` puts the chain: 0, or DDSCAPS_SYSTEMMEMORY. */
static DWORD chain_memory;
/* Whether `make_chain` logs only failures. */
static BOOL quiet;

static BOOL make_chain(DWORD backs)
{
    DDSURFACEDESC2 d;
    DDSCAPS2 caps;
    HRESULT r;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps =
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX
        | (chain_memory ? chain_memory : DDSCAPS_3DDEVICE);
    d.dwBackBufferCount = backs;
    r = IDirectDraw7_CreateSurface(dd, &d, &front, NULL);
    if (r || !quiet)
        say("CreateSurface with %lu back buffers = %08lX", backs, r);
    if (r)
        return FALSE;
    zero(&caps, sizeof caps);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    r = IDirectDrawSurface7_GetAttachedSurface(front, &caps, &back);
    if (r)
        say("GetAttachedSurface = %08lX", r);
    return !r;
}

static void drop_chain(void)
{
    IDirectDrawSurface7_Release(back);
    IDirectDrawSurface7_Release(front);
}

/* With two back buffers, which of them a pending flip holds: one that
 * names no buffer, then one that names the last. */
static void held(void)
{
    DDSCAPS2 caps;
    HRESULT r;
    zero(&caps, sizeof caps);
    caps.dwCaps = DDSCAPS_FLIP;
    r = IDirectDrawSurface7_GetAttachedSurface(back, &caps, &last);
    say("GetAttachedSurface of the last back buffer = %08lX", r);
    if (r)
        return;
    pair(LAST_NOW, DDFLIP_DONOTWAIT);
    say("  flips that name the last back buffer");
    target = last;
    pair(LOCK_NOW, DDFLIP_DONOTWAIT);
    pair(LAST_NOW, DDFLIP_DONOTWAIT);
    pair(FRONT_NOW, DDFLIP_DONOTWAIT);
    target = NULL;
    IDirectDrawSurface7_Release(last);
}

/* What the queue does, for a chain of two or three buffers. */
static void queue(void)
{
    int i;
    burst(DDFLIP_DONOTWAIT, FALSE);
    burst(0, FALSE);
    burst(GAME, FALSE);
    for (i = 0; i <= 8; i++)
        drain(i, DDFLIP_DONOTWAIT, LOCK_PLAIN);
    drain(4, GAME, LOCK_PLAIN);
    for (i = FRONT_NOW; i <= MEMORY_DC; i++)
        drain(2, DDFLIP_DONOTWAIT, i);
    drain(2, DDFLIP_DONOTWAIT, LOCK_NOW);
    drain(2, DDFLIP_DONOTWAIT, GET_DC);
}

/* A flip, WaitForVerticalBlank until a retrace begins or ends, then
 * `which` and a second flip: whether the first has shown by then. */
static void synced(DWORD until, int which)
{
    struct sum w, o, b;
    DWORD t0, t1, t2, t3;
    HRESULT rw, ro, rb;
    int i;
    zero(&w, sizeof w);
    zero(&o, sizeof o);
    zero(&b, sizeof b);
    say("  Flip(20), WaitForVerticalBlank(%s), %s, Flip(20)",
        until == DDWAITVB_BLOCKBEGIN ? "BLOCKBEGIN" : "BLOCKEND", op_name[which]);
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        t0 = now();
        while (now() - t0 < (DWORD)i * 700)
            ;
        flip(DDFLIP_DONOTWAIT);
        t0 = now();
        rw = IDirectDraw7_WaitForVerticalBlank(dd, until, NULL);
        t1 = now();
        ro = op(which);
        t2 = now();
        rb = flip(DDFLIP_DONOTWAIT);
        t3 = now();
        add(&w, rw, t1 - t0);
        add(&o, ro, t2 - t1);
        add(&b, rb, t3 - t2);
    }
    show("WaitForVerticalBlank", &w);
    if (which != NOTHING)
        show(op_name[which], &o);
    show("second Flip", &b);
}

/* A second thread locks the back buffer after a flip and waits for it.
 * The first one sleeps meanwhile and has the higher priority, so it can
 * run while the Lock waits, and flips again. */
static HANDLE go, gone;
static volatile LONG calling, returned;
static HRESULT other_result;
static DWORD other_time;

static DWORD WINAPI other(void *any)
{
    while (!WaitForSingleObject(go, INFINITE)) {
        DWORD t = now();
        calling = 1;
        other_result = lock(DDLOCK_WAIT);
        other_time = now() - t;
        returned = 1;
        SetEvent(gone);
    }
    return 0;
}

static void threads(DWORD flags)
{
    struct sum o, w, b;
    DWORD t, id;
    HANDLE thread;
    HRESULT r;
    BOOL waits;
    int i;
    zero(&o, sizeof o);
    zero(&w, sizeof w);
    zero(&b, sizeof b);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    gone = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, other, NULL, 0, &id);
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    say("  Flip(20), Lock(WAIT) in a second thread, Flip(%02lX) in the first", flags);
    for (i = 0; i < 4 * ROUNDS; i++) {
        pump(60);
        t = now();
        while (now() - t < (DWORD)i * 175)
            ;
        calling = returned = 0;
        flip(DDFLIP_DONOTWAIT);
        SetEvent(go);
        while (!calling)
            Sleep(1);
        waits = !returned;
        t = now();
        r = flip(flags);
        t = now() - t;
        WaitForSingleObject(gone, INFINITE);
        add(&o, other_result, other_time);
        add(waits ? &w : &b, r, t);
    }
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
    TerminateThread(thread, 0);
    CloseHandle(thread);
    CloseHandle(go);
    CloseHandle(gone);
    show("Lock(WAIT) in the second thread", &o);
    if (w.n)
        show("second Flip while the Lock waits", &w);
    if (b.n)
        show("second Flip after the Lock", &b);
}

static void sync(void)
{
    static const int calls[] = { NOTHING, FLIP_DONE, LOCK_NOW, LOCK_WAIT, BLT_NOW };
    int i;
    say("after a wait for the retrace");
    for (i = 0; i < 5; i++)
        synced(DDWAITVB_BLOCKBEGIN, calls[i]);
    for (i = 0; i < 5; i++)
        synced(DDWAITVB_BLOCKEND, calls[i]);
    say("two threads");
    threads(DDFLIP_DONOTWAIT);
    threads(DDFLIP_WAIT);
}

/* A flip made as a retrace begins, then `which`: whether it shows in that
 * retrace or waits for the next one. */
static void blanking(int which)
{
    struct sum f, o;
    DWORD t0, t1, t2;
    HRESULT rf, ro;
    int i;
    zero(&f, sizeof f);
    zero(&o, sizeof o);
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        IDirectDraw7_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
        t0 = now();
        rf = flip(DDFLIP_DONOTWAIT);
        t1 = now();
        ro = op(which);
        t2 = now();
        add(&f, rf, t1 - t0);
        add(&o, ro, t2 - t1);
    }
    say("  WaitForVerticalBlank(BLOCKBEGIN), Flip(20), %s", op_name[which]);
    show("Flip(20)", &f);
    show(op_name[which], &o);
}

/* A flip at the retrace and one without it, then `which`. */
static void mixed(int which)
{
    struct sum o;
    DWORD t;
    HRESULT r;
    int i;
    zero(&o, sizeof o);
    for (i = 0; i < ROUNDS; i++) {
        pump(60);
        flip(DDFLIP_DONOTWAIT);
        flip(GAME);
        t = now();
        r = op(which);
        add(&o, r, now() - t);
    }
    say("  Flip(20), Flip(28), %s", op_name[which]);
    show(op_name[which], &o);
}

/* Lock through the older interfaces after a flip. */
static void older(void)
{
    static const GUID *const ids[] = { &IID_IDirectDrawSurface, &IID_IDirectDrawSurface2,
                                       &IID_IDirectDrawSurface3, &IID_IDirectDrawSurface4 };
    static const char *const names[] = { "the back buffer", "the front", "a plain surface",
                                         "a texture", "a Z buffer" };
    IDirectDrawSurface7 *const on[] = { back, front, plain, texture, depth };
    IDirectDrawSurface4 *s;
    DDSURFACEDESC2 d;
    struct sum o;
    HRESULT r;
    DWORD t;
    int i, k, n, wait;
    for (k = 0; k < 4; k++)
        for (n = 0; n < 5; n++) {
            if (!on[n] || IDirectDrawSurface7_QueryInterface(on[n], ids[k], (void **)&s))
                continue;
            for (wait = 0; wait < 2; wait++) {
                zero(&o, sizeof o);
                for (i = 0; i < 8; i++) {
                    pump(60);
                    flip(DDFLIP_DONOTWAIT);
                    zero(&d, sizeof d);
                    d.dwSize = k == 3 ? sizeof(DDSURFACEDESC2) : sizeof(DDSURFACEDESC);
                    t = now();
                    r = IDirectDrawSurface4_Lock(s, NULL, &d, wait ? DDLOCK_WAIT : 0, NULL);
                    t = now() - t;
                    if (!r)
                        IDirectDrawSurface4_Unlock(s, NULL);
                    add(&o, r, t);
                }
                say("  interface %d, Lock(%s) of %s", k + 1, wait ? "WAIT" : "0", names[n]);
                show("Lock", &o);
            }
            IDirectDrawSurface4_Release(s);
        }
}

/* The fields of a DDSURFACEDESC2 that Lock changes, from A5 bytes. */
static void fields(const char *what, BOOL pending, RECT *rect, DWORD flags)
{
    DDSURFACEDESC2 d;
    DWORD *w = (DWORD *)&d;
    HRESULT r;
    int i;
    pump(60);
    if (pending)
        flip(DDFLIP_DONOTWAIT);
    for (i = 0; i < sizeof d / 4; i++)
        w[i] = 0xA5A5A5A5;
    d.dwSize = sizeof d;
    r = IDirectDrawSurface7_Lock(back, rect, &d, flags, NULL);
    if (!r)
        IDirectDrawSurface7_Unlock(back, rect);
    say("  %s = %08lX, lpSurface %s", what, r,
        (DWORD)d.lpSurface == 0xA5A5A5A5 ? "as it was" : d.lpSurface ? "set" : "0");
    for (i = 1; i < sizeof d / 4; i++)
        if (w[i] != 0xA5A5A5A5 && &w[i] != (DWORD *)&d.lpSurface)
            say("    +%02X = %08lX", i * 4, w[i]);
}

/* As `other`, but it keeps the buffer for some milliseconds. */
static DWORD locked_at, unlock_at;
static DWORD WINAPI keeper(void *any)
{
    DDSURFACEDESC2 d;
    while (!WaitForSingleObject(go, INFINITE)) {
        zero(&d, sizeof d);
        d.dwSize = sizeof d;
        calling = 1;
        other_result = IDirectDrawSurface7_Lock(back, NULL, &d, DDLOCK_WAIT, NULL);
        locked_at = now();
        returned = 1;
        Sleep(30);
        unlock_at = now();
        if (!other_result)
            IDirectDrawSurface7_Unlock(back, NULL);
        SetEvent(gone);
    }
    return 0;
}

/* A flip while the second thread's Lock waits. That thread then keeps the
 * buffer for 30 ms, two frames and more. */
static void keeps(DWORD flags)
{
    struct sum before, during, after;
    DWORD t, end, id;
    HANDLE thread;
    HRESULT r;
    BOOL waits;
    int i;
    zero(&before, sizeof before);
    zero(&during, sizeof during);
    zero(&after, sizeof after);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    gone = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, keeper, NULL, 0, &id);
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    for (i = 0; i < 2 * ROUNDS; i++) {
        pump(60);
        t = now();
        while (now() - t < (DWORD)i * 350)
            ;
        calling = returned = 0;
        flip(DDFLIP_DONOTWAIT);
        SetEvent(go);
        while (!calling)
            Sleep(1);
        waits = !returned;
        t = now();
        r = flip(flags);
        end = now();
        WaitForSingleObject(gone, INFINITE);
        if (!waits)
            continue;
        if ((LONG)(end - locked_at) < 0)
            add(&before, r, end - t);
        else if ((LONG)(end - unlock_at) < 0)
            add(&during, r, end - t);
        else
            add(&after, r, end - t);
    }
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
    TerminateThread(thread, 0);
    CloseHandle(thread);
    CloseHandle(go);
    CloseHandle(gone);
    say("  Flip(%02lX) while a Lock waits that then keeps the buffer for 30 ms", flags);
    if (before.n)
        show("returned before Lock did", &before);
    if (during.n)
        show("returned while the buffer was locked", &during);
    if (after.n)
        show("returned after Unlock", &after);
}

/* A mode change with a flip pending, a new chain, and what it holds. */
static void change(int which)
{
    struct sum m, o, b;
    DWORD t;
    HRESULT r;
    int i;
    zero(&m, sizeof m);
    zero(&o, sizeof o);
    zero(&b, sizeof b);
    for (i = 0; i < 6; i++) {
        pump(250);
        flip(DDFLIP_DONOTWAIT);
        t = now();
        r = IDirectDraw7_SetDisplayMode(dd, i & 1 ? W : 640, i & 1 ? H : 480, 16, 0, 0);
        add(&m, r, now() - t);
        drop_chain();
        if (!make_chain(1))
            return;
        t = now();
        r = op(which);
        add(&o, r, now() - t);
        t = now();
        r = flip(DDFLIP_DONOTWAIT);
        add(&b, r, now() - t);
    }
    say("  Flip(20), SetDisplayMode, a new chain, %s, Flip(20)", op_name[which]);
    show("SetDisplayMode", &m);
    show(op_name[which], &o);
    show("Flip(20)", &b);
}

static void more(void)
{
    static const int calls[] = { LOCK_NOW, LOCK_WAIT, GET_DC, OTHER_NOW };
    static const int one[] = { FRONT_NOW, FRONT_DC, OTHER_NOW, OTHER_LOCK, OTHER_DC, TEXTURE_NOW,
                               TEXTURE_LOCK, TEXTURE_DC, DEPTH_NOW, DEPTH_LOCK };
    RECT bad = { 0, 0, 10000, 10000 };
    DDSURFACEDESC2 d;
    HRESULT r;
    int i, n;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
    d.ddpfPixelFormat.dwZBufferBitDepth = 16;
    d.ddpfPixelFormat.dwZBitMask = 0xFFFF;
    r = IDirectDraw7_CreateSurface(dd, &d, &depth, NULL);
    say("a Z buffer = %08lX", r);
    if (r)
        depth = NULL;
    say("one flip");
    for (i = 0; i < 10; i++)
        if (one[i] < DEPTH_NOW || depth)
            drain(1, DDFLIP_DONOTWAIT, one[i]);
    say("GetDC after a wait for the retrace");
    synced(DDWAITVB_BLOCKBEGIN, GET_DC);
    synced(DDWAITVB_BLOCKEND, GET_DC);
    say("a flip made in the retrace");
    for (i = 0; i < 3; i++)
        blanking(calls[i]);
    say("flips without the retrace");
    for (n = 1; n <= 4; n += 3)
        for (i = 0; i < 4; i++)
            drain(n, GAME, calls[i]);
    for (i = 0; i < 4; i++)
        mixed(calls[i]);
    say("GetFlipStatus(CANFLIP)");
    for (n = 1; n <= 6; n++)
        drain(n, DDFLIP_DONOTWAIT, CAN_FLIP);
    say("the older interfaces");
    older();
    say("what Lock leaves in the DDSURFACEDESC2");
    fields("Lock(DONOTWAIT) with a flip to show", TRUE, NULL, DDLOCK_DONOTWAIT);
    fields("Lock(DONOTWAIT) with none", FALSE, NULL, DDLOCK_DONOTWAIT);
    fields("Lock of a bad rectangle", FALSE, &bad, DDLOCK_DONOTWAIT);
    fields("Lock(DONOTWAIT) of a bad rectangle with a flip to show", TRUE, &bad,
           DDLOCK_DONOTWAIT);
    say("two threads");
    keeps(DDFLIP_DONOTWAIT);
    keeps(DDFLIP_WAIT);
    say("FlipToGDISurface");
    pair(TO_GDI, DDFLIP_DONOTWAIT);
    drain(1, DDFLIP_DONOTWAIT, TO_GDI);
    for (i = 0; i < 2; i++) {
        struct sum s;
        DWORD t;
        zero(&s, sizeof s);
        for (n = 0; n < ROUNDS; n++) {
            pump(60);
            flip(DDFLIP_DONOTWAIT);
            IDirectDraw7_FlipToGDISurface(dd);
            t = now();
            r = op(i ? FLIP_DONE : LOCK_NOW);
            add(&s, r, now() - t);
        }
        say("  Flip(20), FlipToGDISurface, %s", op_name[i ? FLIP_DONE : LOCK_NOW]);
        show(op_name[i ? FLIP_DONE : LOCK_NOW], &s);
    }
    say("a mode change");
    change(LOCK_NOW);
    change(FLIP_DONE);
}

static BOOL make_device(void)
{
    D3DVIEWPORT7 view;
    HRESULT r = IDirectDraw7_QueryInterface(dd, &IID_IDirect3D7, (void **)&d3d);
    say("QueryInterface(IDirect3D7) = %08lX", r);
    if (r)
        return FALSE;
    IDirect3D7_EnumDevices(d3d, found, NULL);
    r = E_FAIL;
    if (!wants("rgb")) {
        r = IDirect3D7_CreateDevice(d3d, &IID_IDirect3DHALDevice, back, &dev);
        say("CreateDevice(HAL) = %08lX", r);
    }
    if (r) {
        r = IDirect3D7_CreateDevice(d3d, &IID_IDirect3DRGBDevice, back, &dev);
        say("CreateDevice(RGB) = %08lX", r);
    }
    if (r) {
        dev = NULL;
        return FALSE;
    }
    zero(&view, sizeof view);
    view.dwWidth = W;
    view.dwHeight = H;
    view.dvMaxZ = 1.0f;
    r = IDirect3DDevice7_SetViewport(dev, &view);
    say("SetViewport = %08lX", r);
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_LIGHTING, 0);
    IDirect3DDevice7_SetRenderState(dev, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    say("render states set");
    pump(500);
    r = scene();
    say("a scene = %08lX", r);
    return TRUE;
}

/* `flips` flips, then `n` calls: the time of each. */
static void steps(int flips, const int *calls, int n)
{
    struct sum s[4];
    DWORD t;
    HRESULT r;
    int i, k;
    zero(s, sizeof s);
    for (i = 0; i < ROUNDS; i++) {
        pump(60 + i);
        if (flips)
            flip(DDFLIP_DONOTWAIT);
        for (k = 0; k < n; k++) {
            t = now();
            r = op(calls[k]);
            add(&s[k], r, now() - t);
        }
    }
    say("  after %d Flip(20), %d calls", flips, n);
    for (k = 0; k < n; k++)
        show(op_name[calls[k]], &s[k]);
}

/* Part 11: blits that take the held buffer or another surface, what
 * GetBltStatus says of them, which buffer is held after FlipToGDISurface,
 * a flip that waits made in the retrace, which calls before the retrace
 * let the flip be done as it ends, a chain in system memory, and which
 * call of a scene waits. */
static void draws(void)
{
    static const int in_scene[] = { BEGIN_SCENE, DRAW, DRAW, END_SCENE };
    static const int after_clear[] = { CLEAR, CLEAR };
    static const int gdi[] = { TO_GDI, FRONT_NOW, LOCK_NOW };
    static const int in_retrace[] = { RETRACE, FLIP_WAIT, LOCK_WAIT, RETRACE };
    static const int asks[] = { NOTHING, FLIP_DONE, CAN_FLIP, LOCK_NOW, BLT_NOW, CAN_BLT,
                                FRONT_NOW, OTHER_NOW, FILL_FRONT, FILL_OTHER };
    static const int from_frame[] = { RETRACE_END, FLIP_AGAIN, LOCK_WAIT, RETRACE_END };
    static const int from_frame_blt[] = { RETRACE_END, FLIP_AGAIN, BLT_WAIT, RETRACE_END };
    static const int from_frame_flip[] = { RETRACE_END, FLIP_AGAIN, FLIP_WAIT, RETRACE_END };
    static const int whole_frame[] = { RETRACE_END, FLIP_AGAIN, RETRACE, RETRACE_END };
    static const int copied[] = { FLIP_DONE, FRONT_NOW, LOCK_NOW };
    static const int copied_blts[] = { FILL_FRONT, BLT_NOW };
    int i;
    say("blits after a flip");
    for (i = FROM_NOW; i <= OTHER_CAN_BLT; i++)
        drain(1, DDFLIP_DONOTWAIT, i);
    say("FlipToGDISurface");
    steps(1, gdi, 3);
    say("a flip that waits, made in the retrace");
    steps(0, in_retrace, 4);
    say("a call before the retrace, and one after it");
    for (i = 0; i < sizeof asks / sizeof *asks; i++) {
        int calls[3] = { 0, RETRACE_END, LOCK_NOW };
        calls[0] = asks[i];
        steps(1, calls, 3);
    }
    say("a call before the retrace, and one in it");
    for (i = 0; i < sizeof asks / sizeof *asks; i++) {
        int calls[4] = { 0, RETRACE, LOCK_NOW, FLIP_AGAIN };
        calls[0] = asks[i];
        steps(1, calls, 4);
    }
    say("a call that waits from the start of a frame, and what is left of the retrace");
    steps(0, from_frame, 4);
    steps(0, from_frame_blt, 4);
    steps(0, from_frame_flip, 4);
    steps(0, whole_frame, 4);
    say("a chain in system memory");
    drop_chain();
    chain_memory = DDSCAPS_SYSTEMMEMORY;
    if (make_chain(1)) {
        steps(1, copied, 3);
        steps(1, copied_blts, 2);
        drain(1, DDFLIP_DONOTWAIT, FRONT_LOCK);
        pair(NOTHING, DDFLIP_DONOTWAIT);
        drop_chain();
    }
    chain_memory = 0;
    if (!make_chain(1))
        return;
    if (!make_device())
        return;
    say("a scene");
    for (i = 0; i < 2; i++) {
        steps(i, in_scene, 4);
        steps(i, after_clear, 2);
    }
}

/* A flip, then one call over and over, `gap` microseconds of work between
 * two, until it goes through: how long after the flip it does. */
static void polled(int which, DWORD gap)
{
    struct sum s;
    DWORD t, w, refused = 0;
    HRESULT r;
    int i;
    zero(&s, sizeof s);
    for (i = 0; i < ROUNDS; i++) {
        pump(250);
        t = now();
        while (now() - t < (DWORD)i * 700)
            ;
        flip(DDFLIP_DONOTWAIT);
        t = now();
        while ((r = op(which)) == DDERR_WASSTILLDRAWING && now() - t < 1000000) {
            refused++;
            for (w = now(); now() - w < gap;)
                ;
        }
        add(&s, r, now() - t);
    }
    say("  Flip(20), then until it goes through, %lu us between two, %lu refused", gap, refused);
    show(op_name[which], &s);
}

/* A flip, the chain released and a new one made, then one call. */
static void renewed(int which)
{
    struct sum m, s;
    DWORD t;
    HRESULT r;
    int i;
    zero(&m, sizeof m);
    zero(&s, sizeof s);
    quiet = TRUE;
    for (i = 0; i < ROUNDS; i++) {
        pump(60 + i);
        flip(DDFLIP_DONOTWAIT);
        t = now();
        drop_chain();
        if (!make_chain(1))
            return;
        add(&m, 0, now() - t);
        t = now();
        r = op(which);
        add(&s, r, now() - t);
    }
    quiet = FALSE;
    say("  Flip(20), a new chain");
    show("the release and the new chain", &m);
    show(op_name[which], &s);
}

/* Part 12: a program that only polls, a chain made right after a flip,
 * and `Clear` of the Z buffer only. */
static void rest(void)
{
    static const int twice[] = { CLEAR_DEPTH, CLEAR };
    DDSURFACEDESC2 d;
    HRESULT r;
    say("a call over and over");
    polled(LOCK_NOW, 0);
    polled(LOCK_NOW, 100);
    polled(BLT_NOW, 0);
    polled(FLIP_DONE, 0);
    polled(FLIP_AGAIN, 0);
    say("a chain made after a flip");
    renewed(LOCK_NOW);
    renewed(FLIP_AGAIN);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.ddsCaps.dwCaps =
        DDSCAPS_ZBUFFER | (wants("rgb") ? DDSCAPS_SYSTEMMEMORY : DDSCAPS_VIDEOMEMORY);
    d.dwWidth = W;
    d.dwHeight = H;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
    d.ddpfPixelFormat.dwZBufferBitDepth = 16;
    d.ddpfPixelFormat.dwZBitMask = 0xFFFF;
    r = IDirectDraw7_CreateSurface(dd, &d, &depth, NULL);
    say("a Z buffer = %08lX", r);
    if (r)
        return;
    r = IDirectDrawSurface7_AddAttachedSurface(back, depth);
    say("AddAttachedSurface = %08lX", r);
    if (r || !make_device())
        return;
    steps(0, twice, 2);
    steps(1, twice, 2);
}

static void run(void)
{
    WNDCLASSA c;
    DDSURFACEDESC2 d;
    DDDEVICEIDENTIFIER2 id;
    HRESULT r;
    OSVERSIONINFOA v;
    DWORD hz = 0;
    int i;

    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu platform %lu", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, v.dwPlatformId);
    QueryPerformanceFrequency(&freq);
    say("counter %lu Hz", freq.LowPart);

    zero(&c, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = "flippend";
    c.hbrBackground = GetStockObject(BLACK_BRUSH);
    RegisterClassA(&c);
    wnd = CreateWindowExA(WS_EX_TOPMOST, "flippend", "flippend", WS_POPUP, 0, 0, 640, 480,
                          NULL, NULL, c.hInstance, NULL);
    ShowWindow(wnd, SW_SHOWNORMAL);
    UpdateWindow(wnd);
    pump(500);

    r = DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL);
    say("DirectDrawCreateEx = %08lX", r);
    if (r)
        return;
    zero(&id, sizeof id);
    if (!IDirectDraw7_GetDeviceIdentifier(dd, &id, 0))
        say("card %s, driver %s %u.%u.%u.%u", id.szDescription, id.szDriver,
            HIWORD(id.liDriverVersion.HighPart), LOWORD(id.liDriverVersion.HighPart),
            HIWORD(id.liDriverVersion.LowPart), LOWORD(id.liDriverVersion.LowPart));
    r = IDirectDraw7_SetCooperativeLevel(dd, wnd, 0x813);
    say("SetCooperativeLevel(813) = %08lX", r);
    r = IDirectDraw7_SetDisplayMode(dd, W, H, 16, 0, 0);
    say("SetDisplayMode(800, 600, 16) = %08lX", r);
    if (r)
        return;
    IDirectDraw7_GetMonitorFrequency(dd, &hz);
    say("GetMonitorFrequency: %lu", hz);
    if (!make_chain(1))
        return;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    r = IDirectDraw7_CreateSurface(dd, &d, &plain, NULL);
    say("a plain surface = %08lX", r);
    if (r)
        return;
    d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY;
    r = IDirectDraw7_CreateSurface(dd, &d, &texture, NULL);
    say("a texture = %08lX", r);
    if (r) {
        say("the plain surface stands in for it");
        texture = plain;
    }
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    r = IDirectDraw7_CreateSurface(dd, &d, &memory, NULL);
    say("a surface in system memory = %08lX", r);
    if (r)
        return;
    pump(500);

    if (wants("sync")) {
        sync();
        say("done");
        return;
    }
    if (wants("more")) {
        more();
        say("done");
        return;
    }
    if (wants("draw")) {
        draws();
        say("done");
        return;
    }
    if (wants("rest")) {
        rest();
        say("done");
        return;
    }
    /* First without a 3D device, as a 2D game has it. */
    say("no 3D device");
    refresh();
    for (i = NOTHING; i < CLEAR; i++)
        pair(i, DDFLIP_DONOTWAIT);
    say("how many flips go through");
    queue();
    drop_chain();
    if (make_chain(2)) {
        for (i = LOCK_NOW; i < CLEAR; i++)
            pair(i, DDFLIP_DONOTWAIT);
        queue();
        held();
        drop_chain();
    }
    if (!make_chain(1))
        return;
    pair(NOTHING, GAME);
    pair(NOTHING, 0);
    pair(NOTHING, DDFLIP_WAIT);
    oldest();
    if (make_device()) {
        say("with the 3D device");
        refresh();
        for (i = NOTHING; i < OPS; i++)
            pair(i, DDFLIP_DONOTWAIT);
        pair(SCENE, GAME);
        burst(DDFLIP_DONOTWAIT, TRUE);
        burst(GAME, TRUE);
        game(0);
        game(1);
        game(7);
        pair(SCENE, 0);
    }
    say("done");
}

void start(void)
{
    out = CreateFileA("C:\\PRB\\FLIPPEND.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    SetUnhandledExceptionFilter(fault);
    run();
    CloseHandle(out);
    ExitProcess(0);
}
