/* What DirectDraw's exclusive full-screen mode does when another
   program's window becomes the active one, and when the program's
   window is active again. Takes exclusive mode on a full-screen popup
   window, sets 800x600 at 16 bits, makes a primary surface with a back
   buffer, an off-screen surface in video memory and one in system
   memory, then starts Notepad and waits for it to be the foreground
   window, closes it, and makes its own window the foreground one again.
   It logs the messages its window gets, with the screen's size when
   each comes, and at each step the window's state, the display mode,
   and what the surfaces' IsLost, Lock, Flip, Blt and Restore return.
   Writes C:\DDACT.TXT and quits. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <ddraw.h>

typedef HRESULT (WINAPI *CREATE)(GUID *, LPDIRECTDRAW *, IUnknown *);

static FILE *out;
static HWND win, own, own2;
static LPDIRECTDRAW dd;
static LPDIRECTDRAWSURFACE pri, back, vid, sys;
static int seq;

static void say(const char *fmt, ...)
{
    va_list a;
    va_start(a, fmt);
    vfprintf(out, fmt, a);
    va_end(a);
    fflush(out);
}

static const char *name(UINT m)
{
    switch (m) {
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_SIZE: return "WM_SIZE";
    case WM_MOVE: return "WM_MOVE";
    case WM_SHOWWINDOW: return "WM_SHOWWINDOW";
    case WM_WINDOWPOSCHANGING: return "WM_WINDOWPOSCHANGING";
    case WM_WINDOWPOSCHANGED: return "WM_WINDOWPOSCHANGED";
    case WM_DISPLAYCHANGE: return "WM_DISPLAYCHANGE";
    case WM_SYSCOMMAND: return "WM_SYSCOMMAND";
    case WM_QUERYOPEN: return "WM_QUERYOPEN";
    case WM_PAINT: return "WM_PAINT";
    case WM_ERASEBKGND: return "WM_ERASEBKGND";
    case WM_NCPAINT: return "WM_NCPAINT";
    case WM_GETMINMAXINFO: return "WM_GETMINMAXINFO";
    case WM_NCCALCSIZE: return "WM_NCCALCSIZE";
    case WM_PALETTECHANGED: return "WM_PALETTECHANGED";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    }
    return NULL;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *n = name(m);
    int cx = GetSystemMetrics(SM_CXSCREEN), cy = GetSystemMetrics(SM_CYSCREEN);
    if (n == NULL)
        say("  %d msg %04X w %08lX l %08lX screen %dx%d\n", ++seq, m, (long)w, (long)l, cx, cy);
    else if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED) {
        WINDOWPOS *p = (WINDOWPOS *)l;
        say("  %d %s after %08lX %d,%d %dx%d flags %04X screen %dx%d\n", ++seq, n,
            (long)p->hwndInsertAfter, p->x, p->y, p->cx, p->cy, p->flags, cx, cy);
    } else
        say("  %d %s w %08lX l %08lX screen %dx%d iconic %d\n", ++seq, n, (long)w, (long)l, cx,
            cy, IsIconic(h) ? 1 : 0);
    if (m == WM_PAINT) {
        ValidateRect(h, NULL);
        return 0;
    }
    if (m == WM_ERASEBKGND)
        return 1;
    return DefWindowProc(h, m, w, l);
}

/* The owned popup: its show and position messages only. */
static LRESULT CALLBACK own_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *who = h == own ? "owned" : "owned by owned";
    if (m == WM_SHOWWINDOW)
        say("  %d %s WM_SHOWWINDOW w %08lX l %08lX visible %d\n", ++seq, who, (long)w,
            (long)l, IsWindowVisible(h) ? 1 : 0);
    else if (m == WM_WINDOWPOSCHANGED) {
        WINDOWPOS *p = (WINDOWPOS *)l;
        say("  %d %s WM_WINDOWPOSCHANGED flags %04X\n", ++seq, who, p->flags);
    }
    if (m == WM_PAINT) {
        ValidateRect(h, NULL);
        return 0;
    }
    if (m == WM_ERASEBKGND)
        return 1;
    return DefWindowProc(h, m, w, l);
}

static void pump(DWORD ms)
{
    MSG msg;
    DWORD end = GetTickCount() + ms;
    do {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessage(&msg);
        }
        Sleep(10);
    } while ((long)(end - GetTickCount()) > 0);
}

static void state(const char *step)
{
    RECT r;
    DDSURFACEDESC d;
    HDC dc;
    HWND fg = GetForegroundWindow();
    char cls[64] = "";
    LPDIRECTDRAWSURFACE s[4];
    const char *sn[4] = {"primary", "back", "video", "system"};
    int i;
    if (fg)
        GetClassName(fg, cls, sizeof cls);
    GetWindowRect(win, &r);
    say("%s:\n", step);
    say("  window: foreground %d (%s) active %d iconic %d visible %d rect %d,%d %dx%d"
        " topmost %d\n", fg == win, cls, GetActiveWindow() == win, IsIconic(win) ? 1 : 0,
        IsWindowVisible(win) ? 1 : 0, r.left, r.top, r.right - r.left, r.bottom - r.top,
        (GetWindowLong(win, GWL_EXSTYLE) & WS_EX_TOPMOST) ? 1 : 0);
    say("  owned popup: visible %d, the popup it owns: visible %d\n",
        IsWindowVisible(own) ? 1 : 0, IsWindowVisible(own2) ? 1 : 0);
    dc = GetDC(NULL);
    say("  screen: %dx%d, %d bits\n", GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN), GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(NULL, dc);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    if (IDirectDraw_GetDisplayMode(dd, &d) == DD_OK)
        say("  GetDisplayMode: %ldx%ld, %ld bits\n", d.dwWidth, d.dwHeight,
            d.ddpfPixelFormat.dwRGBBitCount);
    s[0] = pri;
    s[1] = back;
    s[2] = vid;
    s[3] = sys;
    for (i = 0; i < 4; i++) {
        HRESULT lost, lock;
        if (s[i] == NULL)
            continue;
        lost = IDirectDrawSurface_IsLost(s[i]);
        memset(&d, 0, sizeof d);
        d.dwSize = sizeof d;
        lock = IDirectDrawSurface_Lock(s[i], NULL, &d, DDLOCK_WAIT, NULL);
        if (lock == DD_OK)
            IDirectDrawSurface_Unlock(s[i], NULL);
        say("  %s: IsLost %08lX Lock %08lX\n", sn[i], (long)lost, (long)lock);
    }
}

static void draw(const char *step)
{
    DDBLTFX fx;
    HRESULT fill, flip, blt;
    if (pri == NULL)
        return;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x1F;
    fill = IDirectDrawSurface_Blt(back, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    blt = IDirectDrawSurface_Blt(back, NULL, sys, NULL, DDBLT_WAIT, NULL);
    flip = IDirectDrawSurface_Flip(pri, NULL, DDFLIP_WAIT);
    say("%s: fill %08lX blt %08lX flip %08lX\n", step, (long)fill, (long)blt, (long)flip);
}

static void restore(const char *step)
{
    say("%s: primary %08lX video %08lX system %08lX\n", step,
        pri == NULL ? 0L : (long)IDirectDrawSurface_Restore(pri), (long)IDirectDrawSurface_Restore(vid),
        (long)IDirectDrawSurface_Restore(sys));
}

static HWND notepad(void)
{
    HWND fg = GetForegroundWindow();
    char cls[64] = "";
    if (fg)
        GetClassName(fg, cls, sizeof cls);
    return strcmp(cls, "Notepad") == 0 ? fg : NULL;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HMODULE lib;
    CREATE create;
    DDSURFACEDESC d;
    DDSCAPS caps;
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    HRESULT hr;
    HWND np;
    int i;
    /* What the program does besides, by a letter after its name:
       DDACTN.EXE sets the level with DDSCL_NOWINDOWCHANGES, DDACTM.EXE calls
       RestoreDisplayMode while Notepad is in front, and DDACTP.EXE releases
       the primary surface then. */
    char path[MAX_PATH];
    char what;
    GetModuleFileName(NULL, path, sizeof path);
    what = strrchr(path, '\\')[6] | 0x20;
    out = fopen("C:\\DDACT.TXT", "w");
    if (out == NULL)
        return 1;
    say("version %08lX\n", (long)GetVersion());
    if (what >= 'a')
        say("with: %c\n", what);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "DDACT";
    RegisterClass(&wc);
    win = CreateWindowEx(0, "DDACT", "DirectDraw activation", WS_POPUP | WS_VISIBLE, 0, 0,
                         GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), NULL,
                         NULL, inst, NULL);
    /* A full-screen popup that the window owns, as Outpost 2's is. */
    wc.lpfnWndProc = own_proc;
    wc.lpszClassName = "DDOWN";
    RegisterClass(&wc);
    own = CreateWindowEx(0, "DDOWN", "owned", WS_POPUP | WS_VISIBLE, 0, 0,
                         GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), win,
                         NULL, inst, NULL);
    /* A popup that the owned popup owns, as Outpost 2's main menu is. */
    own2 = CreateWindowEx(0, "DDOWN", "owned by owned", WS_POPUP | WS_VISIBLE, 400, 20, 200,
                          300, own, NULL, inst, NULL);
    pump(500);
    lib = LoadLibrary("DDRAW.DLL");
    create = (CREATE)GetProcAddress(lib, "DirectDrawCreate");
    if (create == NULL || create(NULL, &dd, NULL) != DD_OK) {
        say("no DirectDraw\n");
        return 1;
    }
    say("SetCooperativeLevel:\n");
    hr = IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN |
                                         (what == 'n' ? DDSCL_NOWINDOWCHANGES : 0));
    say("SetCooperativeLevel %08lX\n", (long)hr);
    say("SetDisplayMode:\n");
    hr = IDirectDraw_SetDisplayMode(dd, 800, 600, 16);
    say("SetDisplayMode %08lX\n", (long)hr);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    hr = IDirectDraw_CreateSurface(dd, &d, &pri, NULL);
    say("primary %08lX\n", (long)hr);
    memset(&caps, 0, sizeof caps);
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    hr = IDirectDrawSurface_GetAttachedSurface(pri, &caps, &back);
    say("back %08lX\n", (long)hr);
    for (i = 0; i < 2; i++) {
        memset(&d, 0, sizeof d);
        d.dwSize = sizeof d;
        d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        d.dwWidth = 800;
        d.dwHeight = 600;
        d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN |
                           (i == 0 ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
        hr = IDirectDraw_CreateSurface(dd, &d, i == 0 ? &vid : &sys, NULL);
        say("%s %08lX\n", i == 0 ? "video" : "system", (long)hr);
    }
    state("after SetDisplayMode");
    pump(1000);
    draw("draw, active");
    state("active");

    say("CreateProcess NOTEPAD:\n");
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcess(NULL, "C:\\WINDOWS\\NOTEPAD.EXE", NULL, NULL, FALSE, 0, NULL, NULL, &si,
                       &pi)) {
        say("no Notepad\n");
        return 1;
    }
    WaitForInputIdle(pi.hProcess, 10000);
    for (i = 0; i < 50 && notepad() == NULL; i++)
        pump(100);
    pump(2000);
    state("Notepad started");
    draw("draw, Notepad in front");
    restore("Restore, Notepad in front");
    pump(500);
    state("after Restore, Notepad in front");
    if (what == 'm') {
        hr = IDirectDraw_RestoreDisplayMode(dd);
        say("RestoreDisplayMode, Notepad in front %08lX\n", (long)hr);
    }
    if (what == 'p') {
        IDirectDrawSurface_Release(back);
        IDirectDrawSurface_Release(pri);
        pri = back = NULL;
        say("primary released, Notepad in front\n");
    }

    say("close Notepad:\n");
    np = notepad();
    if (np != NULL)
        PostMessage(np, WM_CLOSE, 0, 0);
    WaitForSingleObject(pi.hProcess, 10000);
    pump(2000);
    state("Notepad closed");

    say("ShowWindow SW_RESTORE and SetForegroundWindow:\n");
    ShowWindow(win, SW_RESTORE);
    i = SetForegroundWindow(win);
    say("SetForegroundWindow %d\n", i);
    pump(2000);
    state("back in front");
    draw("draw, back in front");
    restore("Restore, back in front");
    pump(500);
    state("after Restore, back in front");
    draw("draw, after Restore");
    say("wait 15 s for a look at the screen\n");
    pump(15000);
    state("after the wait");

    say("SetCooperativeLevel DDSCL_NORMAL:\n");
    hr = IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_NORMAL);
    say("SetCooperativeLevel %08lX\n", (long)hr);
    state("normal");
    IDirectDrawSurface_Release(sys);
    IDirectDrawSurface_Release(vid);
    if (pri != NULL)
        IDirectDrawSurface_Release(pri);
    IDirectDraw_Release(dd);
    DestroyWindow(win);
    say("done\n");
    fclose(out);
    return 0;
}
