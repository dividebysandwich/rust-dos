/* Which calls of a second thread wait while the first has a DirectDraw
 * surface locked, or has its DC. The first thread takes the hold, sleeps
 * for 200 ms and lets go. The second starts its call about 50 ms into the
 * hold, so a call that waits takes about 150 ms. Writes
 * C:\PRB\SYSLOCK.TXT, each line with the file closed after it. */
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <mmsystem.h>
#include <ddraw.h>
#include <stdio.h>
#include <string.h>

static IDirectDraw *dd;
static IDirectDraw7 *dd7;
static IDirectDrawSurface *front, *back, *video, *sys, *sys2;
static IDirectDrawSurface7 *video7;
static HWND window;
static HDC memory;
static LARGE_INTEGER hz;
static HANDLE go, ended;
static volatile int op, stop;
static volatile HRESULT got;
static volatile long took;

static void say(const char *text)
{
    FILE *f = fopen("C:\\PRB\\SYSLOCK.TXT", "a");
    fprintf(f, "%s\n", text);
    fclose(f);
}

enum { O_NOTHING, O_LOCK_FRONT, O_LOCK_BACK, O_LOCK_VIDEO, O_LOCK_VIDEO_NOSYS,
       O_LOCK_SYS, O_GETDC_VIDEO, O_GETDC_SYS, O_FILL_VIDEO, O_FILL_SYS,
       O_FLIP, O_FLIPSTATUS, O_ISLOST, O_GETDESC, O_CREATE, O_VBLANK,
       O_SCANLINE, O_GETDC_WINDOW, O_PATBLT_MEMORY, O_PEEK, O_SENDSELF,
       O_KEYSTATE, O_CURSORPOS, O_SETCURSORPOS, O_POST, O_CREATEWINDOW,
       O_TIMEGETTIME, O_FILE, O_HEAP, O_MIDI, OPS };
static const char *const names[OPS] = {
    "nothing", "Lock front", "Lock back", "Lock video",
    "Lock video NOSYSLOCK", "Lock system memory", "GetDC video",
    "GetDC system memory", "Blt fill video", "Blt fill system memory",
    "Flip", "GetFlipStatus", "IsLost", "GetSurfaceDesc", "CreateSurface",
    "GetVerticalBlankStatus", "GetScanLine", "USER GetDC", "PatBlt memory DC",
    "PeekMessage", "SendMessage own window", "GetAsyncKeyState",
    "GetCursorPos", "SetCursorPos", "PostMessage", "CreateWindow",
    "timeGetTime", "CreateFile", "HeapAlloc", "midiOutGetNumDevs"};

static HRESULT lock(IDirectDrawSurface *s, DWORD flags)
{
    DDSURFACEDESC d;
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, flags, NULL);
    if (hr == DD_OK)
        IDirectDrawSurface_Unlock(s, NULL);
    return hr;
}

static HRESULT dc(IDirectDrawSurface *s)
{
    HDC h;
    HRESULT hr = IDirectDrawSurface_GetDC(s, &h);
    if (hr == DD_OK)
        IDirectDrawSurface_ReleaseDC(s, h);
    return hr;
}

static HRESULT fill(IDirectDrawSurface *s)
{
    DDBLTFX fx;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    return IDirectDrawSurface_Blt(s, NULL, NULL, NULL,
                                  DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

static HRESULT make(DWORD caps, IDirectDrawSurface **s)
{
    DDSURFACEDESC d;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | caps;
    d.dwWidth = d.dwHeight = 64;
    return IDirectDraw_CreateSurface(dd, &d, s, NULL);
}

static HRESULT run(int o)
{
    IDirectDrawSurface *s;
    DDSURFACEDESC d;
    HRESULT hr;
    MSG m;
    POINT p;
    BOOL b;
    HDC h;
    HWND w;
    HANDLE f;
    void *a;

    switch (o) {
    case O_LOCK_FRONT: return lock(front, DDLOCK_WAIT);
    case O_LOCK_BACK: return lock(back, DDLOCK_WAIT);
    case O_LOCK_VIDEO: return lock(video, DDLOCK_WAIT);
    case O_LOCK_VIDEO_NOSYS: return lock(video, DDLOCK_WAIT | DDLOCK_NOSYSLOCK);
    case O_LOCK_SYS: return lock(sys, DDLOCK_WAIT);
    case O_GETDC_VIDEO: return dc(video);
    case O_GETDC_SYS: return dc(sys);
    case O_FILL_VIDEO: return fill(video);
    case O_FILL_SYS: return fill(sys);
    case O_FLIP: return IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
    case O_FLIPSTATUS: return IDirectDrawSurface_GetFlipStatus(front, DDGFS_ISFLIPDONE);
    case O_ISLOST: return IDirectDrawSurface_IsLost(video);
    case O_GETDESC:
        memset(&d, 0, sizeof d);
        d.dwSize = sizeof d;
        return IDirectDrawSurface_GetSurfaceDesc(video, &d);
    case O_CREATE:
        hr = make(DDSCAPS_SYSTEMMEMORY, &s);
        if (hr == DD_OK)
            IDirectDrawSurface_Release(s);
        return hr;
    case O_VBLANK: return IDirectDraw_GetVerticalBlankStatus(dd, &b);
    case O_SCANLINE: IDirectDraw_GetScanLine(dd, (DWORD *)&b); return 0;
    case O_GETDC_WINDOW: h = GetDC(window); ReleaseDC(window, h); return 0;
    case O_PATBLT_MEMORY: PatBlt(memory, 0, 0, 8, 8, BLACKNESS); return 0;
    case O_PEEK: PeekMessageA(&m, NULL, 0, 0, PM_NOREMOVE); return 0;
    case O_SENDSELF: return 0;
    case O_KEYSTATE: GetAsyncKeyState(VK_LEFT); return 0;
    case O_CURSORPOS: GetCursorPos(&p); return 0;
    case O_SETCURSORPOS: SetCursorPos(100, 100); return 0;
    case O_POST: PostMessageA(window, WM_USER, 0, 0); return 0;
    case O_CREATEWINDOW:
        w = CreateWindowA("STATIC", "", WS_POPUP, 0, 0, 8, 8, NULL, NULL,
                          GetModuleHandleA(NULL), NULL);
        DestroyWindow(w);
        return 0;
    case O_TIMEGETTIME: timeGetTime(); return 0;
    case O_FILE:
        f = CreateFileA("C:\\PRB\\SYSLOCK.EXE", GENERIC_READ, FILE_SHARE_READ,
                        NULL, OPEN_EXISTING, 0, NULL);
        CloseHandle(f);
        return 0;
    case O_HEAP:
        a = HeapAlloc(GetProcessHeap(), 0, 100);
        HeapFree(GetProcessHeap(), 0, a);
        return 0;
    case O_MIDI: midiOutGetNumDevs(); return 0;
    }
    return 0;
}

static DWORD WINAPI second(LPVOID unused)
{
    LARGE_INTEGER a, b;
    for (;;) {
        WaitForSingleObject(go, INFINITE);
        if (stop)
            return 0;
        Sleep(50);
        QueryPerformanceCounter(&a);
        got = run(op);
        QueryPerformanceCounter(&b);
        took = (long)((b.QuadPart - a.QuadPart) * 1000 / hz.QuadPart);
        SetEvent(ended);
    }
}

enum { H_NOTHING, H_LOCK_BACK, H_LOCK_FRONT, H_LOCK_VIDEO, H_LOCK_VIDEO_NOSYS,
       H_LOCK_VIDEO7, H_LOCK_VIDEO7_NOSYS, H_LOCK_SYS, H_GETDC_VIDEO,
       H_GETDC_SYS, HOLDS };
static const char *const holds[HOLDS] = {
    "nothing held", "back buffer locked", "front buffer locked",
    "video surface locked", "video surface locked NOSYSLOCK",
    "video surface locked through IDirectDrawSurface7",
    "the same with NOSYSLOCK", "system memory surface locked",
    "video surface's DC", "system memory surface's DC"};

static HRESULT hold(int h, HDC *hdc, BOOL on)
{
    static IDirectDrawSurface *s;
    DDSURFACEDESC d;
    DDSURFACEDESC2 d2;
    DWORD flags = DDLOCK_WAIT;

    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    memset(&d2, 0, sizeof d2);
    d2.dwSize = sizeof d2;
    switch (h) {
    case H_NOTHING: return 0;
    case H_LOCK_BACK: s = back; break;
    case H_LOCK_FRONT: s = front; break;
    case H_LOCK_VIDEO_NOSYS: flags |= DDLOCK_NOSYSLOCK; /* fall through */
    case H_LOCK_VIDEO: s = video; break;
    case H_LOCK_SYS: s = sys2; break;
    case H_LOCK_VIDEO7_NOSYS: flags |= DDLOCK_NOSYSLOCK; /* fall through */
    case H_LOCK_VIDEO7:
        if (!video7)
            return E_NOINTERFACE;
        return on ? IDirectDrawSurface7_Lock(video7, NULL, &d2, flags, NULL)
                  : IDirectDrawSurface7_Unlock(video7, NULL);
    case H_GETDC_VIDEO:
    case H_GETDC_SYS:
        s = h == H_GETDC_VIDEO ? video : sys2;
        return on ? IDirectDrawSurface_GetDC(s, hdc)
                  : IDirectDrawSurface_ReleaseDC(s, *hdc);
    }
    return on ? IDirectDrawSurface_Lock(s, NULL, &d, flags, NULL)
              : IDirectDrawSurface_Unlock(s, NULL);
}

static void round_of(const char *mode)
{
    char line[1600];
    int h, o;

    sprintf(line, "== %s", mode);
    say(line);
    for (h = 0; h < HOLDS; h++) {
        int waits = 0, n;
        HDC hdc = NULL;
        n = sprintf(line, "%s:", holds[h]);
        for (o = 0; o < OPS; o++) {
            HRESULT hr, off;
            op = o;
            ResetEvent(ended);
            hr = hold(h, &hdc, TRUE);
            if (hr != DD_OK) {
                n += sprintf(line + n, " hold %08lX", (long)hr);
                break;
            }
            SetEvent(go);
            Sleep(200);
            off = hold(h, &hdc, FALSE);
            if (off != DD_OK)
                n += sprintf(line + n, " [release %08lX]", (long)off);
            if (WaitForSingleObject(ended, 3000) != WAIT_OBJECT_0) {
                sprintf(line + n, " %s never ends", names[o]);
                say(line);
                return;
            }
            if (took >= 60 || got != DD_OK) {
                n += sprintf(line + n, "%s %s", waits++ ? "," : "", names[o]);
                if (took >= 60)
                    n += sprintf(line + n, " waits %ld ms", took);
                if (got != DD_OK)
                    n += sprintf(line + n, " gives %08lX", (long)got);
            }
        }
        if (!waits)
            sprintf(line + n, " none waits");
        say(line);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HRESULT(WINAPI *create7)(GUID *, void **, REFIID, IUnknown *);
    DDSURFACEDESC d;
    DDSCAPS caps;
    DWORD id;
    HANDLE t;
    char line[80];

    QueryPerformanceFrequency(&hz);
    window = CreateWindowA("STATIC", "syslock", WS_POPUP | WS_VISIBLE, 0, 0,
                           640, 480, NULL, NULL, inst, NULL);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateBitmap(8, 8, 1, 1, NULL));
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    ended = CreateEventA(NULL, FALSE, FALSE, NULL);
    DirectDrawCreate(NULL, &dd, NULL);
    create7 = (void *)GetProcAddress(GetModuleHandleA("DDRAW.DLL"),
                                     "DirectDrawCreateEx");
    sprintf(line, "DirectDrawCreateEx %s", create7 ? "there" : "not there");
    say(line);
    t = CreateThread(NULL, 0, second, NULL, 0, &id);

    /* Windowed: `front` is the primary surface, `back` a plain one. */
    IDirectDraw_SetCooperativeLevel(dd, window, DDSCL_NORMAL);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    make(DDSCAPS_VIDEOMEMORY, &back);
    make(DDSCAPS_VIDEOMEMORY, &video);
    make(DDSCAPS_SYSTEMMEMORY, &sys);
    make(DDSCAPS_SYSTEMMEMORY, &sys2);
    IDirectDrawSurface_QueryInterface(video, &IID_IDirectDrawSurface7,
                                      (void **)&video7);
    round_of("windowed");
    if (video7)
        IDirectDrawSurface7_Release(video7);
    video7 = NULL;
    IDirectDrawSurface_Release(sys2);
    IDirectDrawSurface_Release(sys);
    IDirectDrawSurface_Release(video);
    IDirectDrawSurface_Release(back);
    IDirectDrawSurface_Release(front);

    IDirectDraw_SetCooperativeLevel(dd, window,
                                    DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    IDirectDrawSurface_GetAttachedSurface(front, &caps, &back);
    make(DDSCAPS_VIDEOMEMORY, &video);
    make(DDSCAPS_SYSTEMMEMORY, &sys);
    make(DDSCAPS_SYSTEMMEMORY, &sys2);
    IDirectDrawSurface_QueryInterface(video, &IID_IDirectDrawSurface7,
                                      (void **)&video7);
    round_of("exclusive, 640x480x16");
    IDirectDraw_RestoreDisplayMode(dd);
    stop = 1;
    SetEvent(go);
    WaitForSingleObject(t, 1000);
    say("done");
    return 0;
}
