/* What DirectDraw does with the focus window and the device window that
   DDSCL_CREATEDEVICEWINDOW makes (#4172): which window's procedure it
   replaces, what the device window answers to WM_MOUSEACTIVATE, what
   happens to both windows and to the primary surface when another
   program takes the activation and when the program's window is active
   again, and the device window after SetDisplayMode with
   DDSCL_NOWINDOWCHANGES. Writes DDDEV.TXT beside the program. */
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>
#include <string.h>

typedef HRESULT(WINAPI *CREATE)(GUID *, LPDIRECTDRAW *, IUnknown *);

static FILE *out;
static HWND win, dev;
static CREATE create;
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
    case WM_MOUSEACTIVATE: return "WM_MOUSEACTIVATE";
    }
    return NULL;
}

/* The program's window: logs the messages it gets. */
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *n = name(m);
    if (n != NULL)
        say("  %d %s w %08lX l %08lX iconic %d\n", ++seq, n, (long)w, (long)l,
            IsIconic(h) ? 1 : 0);
    if (m == WM_PAINT) {
        ValidateRect(h, NULL);
        return 0;
    }
    if (m == WM_ERASEBKGND)
        return 1;
    return DefWindowProcA(h, m, w, l);
}

/* Windows 98's first start opens its Welcome window, which can take
   the activation in the middle of a step: close it first. */
static void close_welcome(void)
{
    HWND w;
    int i;
    for (i = 0; i < 100; i++) {
        w = FindWindowA("WL98CLASS", NULL);
        if (w != NULL)
            break;
        Sleep(100);
    }
    say("Welcome window %s\n", w != NULL ? "closed" : "not open");
    if (w != NULL) {
        PostMessageA(w, WM_CLOSE, 0, 0);
        for (i = 0; i < 100 && IsWindow(w); i++)
            Sleep(100);
    }
}

static void pump(DWORD ms)
{
    MSG msg;
    DWORD end = GetTickCount() + ms;
    do {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    } while ((long)(end - GetTickCount()) > 0);
}

static void one(const char *what, HWND w)
{
    RECT r;
    HMODULE ddraw = GetModuleHandleA("DDRAW.DLL");
    MEMORY_BASIC_INFORMATION mi;
    DWORD p;
    if (w == NULL || !IsWindow(w)) {
        say("  %s: none\n", what);
        return;
    }
    p = (DWORD)GetWindowLongA(w, GWL_WNDPROC);
    memset(&mi, 0, sizeof mi);
    VirtualQuery((void *)p, &mi, sizeof mi);
    GetWindowRect(w, &r);
    say("  %s: foreground %d active %d focus %d iconic %d visible %d rect %ld,%ld-%ld,%ld"
        " topmost %d proc %s (window's %08lX, class's %08lX)\n",
        what, GetForegroundWindow() == w, GetActiveWindow() == w, GetFocus() == w,
        IsIconic(w) ? 1 : 0, IsWindowVisible(w) ? 1 : 0, r.left, r.top, r.right, r.bottom,
        (GetWindowLongA(w, GWL_EXSTYLE) & WS_EX_TOPMOST) ? 1 : 0,
        (HMODULE)mi.AllocationBase == ddraw ? "in DDRAW"
        : p == (DWORD)GetClassLongA(w, GCL_WNDPROC) ? "the class's" : "other",
        (unsigned long)p, (unsigned long)GetClassLongA(w, GCL_WNDPROC));
}

/* Every top-level window of the process, shown or not, with its class. */
static BOOL CALLBACK list_one(HWND w, LPARAM l)
{
    char cls[64] = "";
    DWORD pid = 0;
    GetWindowThreadProcessId(w, &pid);
    if (pid == GetCurrentProcessId()) {
        GetClassNameA(w, cls, sizeof cls);
        say("  window %08lX class \"%s\" visible %d\n", (long)w, cls, IsWindowVisible(w) ? 1 : 0);
    }
    return TRUE;
}

static void state(const char *step)
{
    HWND fg = GetForegroundWindow();
    char cls[64] = "";
    if (fg)
        GetClassNameA(fg, cls, sizeof cls);
    say("%s: foreground class \"%s\"\n", step, cls);
    one("program's window", win);
    one("device window", dev);
}

static HWND notepad(void)
{
    HWND fg = GetForegroundWindow();
    char cls[64] = "";
    if (fg)
        GetClassNameA(fg, cls, sizeof cls);
    return strcmp(cls, "Notepad") == 0 ? fg : NULL;
}

static void put_back(void)
{
    ShowWindow(win, SW_RESTORE);
    SetWindowPos(win, HWND_NOTOPMOST, 0, 0, 320, 240, SWP_SHOWWINDOW);
    SetForegroundWindow(win);
    pump(500);
}

/* 291h on the program's window, a mode and a primary surface, then a
   switch to Notepad and back. */
static void switch_away(void)
{
    LPDIRECTDRAW dd;
    LPDIRECTDRAWSURFACE pri = NULL;
    DDSURFACEDESC d;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HRESULT hr;
    HWND np;
    LRESULT r;
    int i;
    say("== 291h, then another program takes the activation\n");
    put_back();
    if (create(NULL, &dd, NULL) != DD_OK) {
        say("no DirectDraw\n");
        return;
    }
    say("SetCooperativeLevel 291h:\n");
    hr = IDirectDraw_SetCooperativeLevel(dd, win, 0x291);
    say("SetCooperativeLevel %08lX\n", (long)hr);
    dev = FindWindowA("DirectDrawDeviceWnd", NULL);
    say("program's window %08lX, device window %08lX\n", (long)win, (long)dev);
    EnumWindows(list_one, 0);
    pump(300);
    state("after 291h");
    say("SendMessage device window WM_MOUSEACTIVATE (HTCLIENT, WM_LBUTTONDOWN):\n");
    r = SendMessageA(dev, WM_MOUSEACTIVATE, (WPARAM)dev, MAKELPARAM(HTCLIENT, WM_LBUTTONDOWN));
    say("WM_MOUSEACTIVATE %ld\n", (long)r);
    pump(300);
    state("after WM_MOUSEACTIVATE");
    say("SetDisplayMode 800x600x16:\n");
    hr = IDirectDraw_SetDisplayMode(dd, 800, 600, 16);
    say("SetDisplayMode %08lX\n", (long)hr);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    hr = IDirectDraw_CreateSurface(dd, &d, &pri, NULL);
    say("primary %08lX\n", (long)hr);
    pump(500);
    state("after SetDisplayMode");

    say("CreateProcess NOTEPAD:\n");
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, "C:\\WINDOWS\\NOTEPAD.EXE", NULL, NULL, FALSE, 0, NULL, NULL,
                        &si, &pi)) {
        say("no Notepad\n");
        return;
    }
    WaitForInputIdle(pi.hProcess, 10000);
    for (i = 0; i < 50 && notepad() == NULL; i++)
        pump(100);
    pump(2000);
    state("Notepad in front");
    if (pri != NULL)
        say("Restore, Notepad in front: %08lX\n", (long)IDirectDrawSurface_Restore(pri));

    say("close Notepad:\n");
    np = notepad();
    if (np != NULL)
        PostMessageA(np, WM_CLOSE, 0, 0);
    WaitForSingleObject(pi.hProcess, 10000);
    pump(2000);
    state("Notepad closed");
    if (pri != NULL)
        say("Restore, Notepad closed: %08lX\n", (long)IDirectDrawSurface_Restore(pri));

    say("SetForegroundWindow the program's window:\n");
    say("SetForegroundWindow %d\n", SetForegroundWindow(win) ? 1 : 0);
    pump(2000);
    state("program's window in front");
    if (pri != NULL)
        say("Restore, program's window in front: %08lX\n",
            (long)IDirectDrawSurface_Restore(pri));

    if (IsIconic(win)) {
        say("ShowWindow SW_RESTORE the program's window:\n");
        ShowWindow(win, SW_RESTORE);
        pump(2000);
        state("program's window restored");
        if (pri != NULL)
            say("Restore, program's window restored: %08lX\n",
                (long)IDirectDrawSurface_Restore(pri));
    }

    if (pri != NULL)
        IDirectDrawSurface_Release(pri);
    say("SetCooperativeLevel DDSCL_NORMAL:\n");
    hr = IDirectDraw_SetCooperativeLevel(dd, win, DDSCL_NORMAL);
    say("SetCooperativeLevel %08lX\n", (long)hr);
    IDirectDraw_RestoreDisplayMode(dd);
    IDirectDraw_Release(dd);
    dev = NULL;
    pump(500);
    state("released");
}

/* 295h (291h with DDSCL_NOWINDOWCHANGES), then SetDisplayMode and
   RestoreDisplayMode. */
static void no_window_changes(void)
{
    LPDIRECTDRAW dd;
    HRESULT hr;
    say("== 295h, then SetDisplayMode\n");
    put_back();
    if (create(NULL, &dd, NULL) != DD_OK) {
        say("no DirectDraw\n");
        return;
    }
    hr = IDirectDraw_SetCooperativeLevel(dd, win, 0x295);
    say("SetCooperativeLevel 295h %08lX\n", (long)hr);
    dev = FindWindowA("DirectDrawDeviceWnd", NULL);
    pump(300);
    state("after 295h");
    hr = IDirectDraw_SetDisplayMode(dd, 800, 600, 16);
    say("SetDisplayMode 800x600x16 %08lX\n", (long)hr);
    pump(500);
    state("after SetDisplayMode");
    hr = IDirectDraw_RestoreDisplayMode(dd);
    say("RestoreDisplayMode %08lX\n", (long)hr);
    pump(500);
    state("after RestoreDisplayMode");
    IDirectDraw_Release(dd);
    dev = NULL;
    pump(500);
    state("released");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc;
    char path[MAX_PATH], *slash;
    GetModuleFileNameA(NULL, path, sizeof path);
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "DDDEV.TXT");
    out = fopen(path, "w");
    if (out == NULL)
        return 1;
    say("version %08lX\n", (long)GetVersion());
    close_welcome();
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursorA(NULL, IDC_ARROW);
    wc.lpszClassName = "DDDEV";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "DDDEV", "DirectDraw device window", WS_POPUP | WS_VISIBLE, 0, 0,
                          320, 240, NULL, NULL, inst, NULL);
    pump(500);
    create = (CREATE)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    if (create == NULL) {
        say("no DirectDraw\n");
        return 1;
    }
    switch_away();
    no_window_changes();
    DestroyWindow(win);
    say("done\n");
    fclose(out);
    return 0;
}
