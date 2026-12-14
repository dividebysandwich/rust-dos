/* What DirectDraw's SetCooperativeLevel does with DDSCL_SETFOCUSWINDOW
   and DDSCL_CREATEDEVICEWINDOW, alone and together with other flags,
   on each DirectDraw interface (#4172). Writes DDCOOP.TXT beside the
   program. */
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>

static FILE *out;
static HWND main_wnd;

static const GUID iid_dd1 = {0x6C14DB80, 0xA733, 0x11CE,
                             {0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60}};
static const GUID iid_dd2 = {0xB3A6F3E0, 0x2B43, 0x11CF,
                             {0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56}};
static const GUID iid_dd4 = {0x9C59509A, 0x39BD, 0x11D1,
                             {0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5}};
static const GUID iid_dd7 = {0x15E65EC0, 0x3B9C, 0x11D2,
                             {0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B}};

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

static BOOL CALLBACK log_window(HWND w, LPARAM lp)
{
    char cls[64], title[64];
    RECT r;
    DWORD pid = 0, tid = GetWindowThreadProcessId(w, &pid);
    if (pid != GetCurrentProcessId())
        return TRUE;
    GetClassNameA(w, cls, sizeof cls);
    GetWindowTextA(w, title, sizeof title);
    GetWindowRect(w, &r);
    fprintf(out, "    window %s%s class \"%s\" title \"%s\" rect %ld,%ld-%ld,%ld"
            " style %08lX ex %08lX visible %d owner %s same-thread %d\n",
            w == main_wnd ? "MAIN" : "other",
            w == GetForegroundWindow() ? " (foreground)" : "", cls, title,
            r.left, r.top, r.right, r.bottom,
            (unsigned long)GetWindowLongA(w, GWL_STYLE),
            (unsigned long)GetWindowLongA(w, GWL_EXSTYLE),
            IsWindowVisible(w) != 0,
            GetWindow(w, GW_OWNER) == main_wnd ? "MAIN"
            : GetWindow(w, GW_OWNER) ? "other" : "none",
            tid == GetCurrentThreadId());
    if (w != main_wnd) {
        HMODULE ddraw = GetModuleHandleA("DDRAW.DLL");
        FARPROC def = GetProcAddress(GetModuleHandleA("USER32.DLL"), "DefWindowProcA");
        fprintf(out, "      class style %08lX brush %08lX (black %08lX) extra %ld/%ld"
                " cursor %s icon %s proc %08lX (DefWindowProcA %08lX, DDRAW %08lX)"
                " instance %08lX enabled %d active %d focus %d\n",
                (unsigned long)GetClassLongA(w, GCL_STYLE),
                (unsigned long)GetClassLongA(w, GCL_HBRBACKGROUND),
                (unsigned long)GetStockObject(BLACK_BRUSH),
                (long)GetClassLongA(w, GCL_CBCLSEXTRA), (long)GetClassLongA(w, GCL_CBWNDEXTRA),
                GetClassLongA(w, GCL_HCURSOR) ? "yes" : "none",
                GetClassLongA(w, GCL_HICON) ? "yes" : "none",
                (unsigned long)GetWindowLongA(w, GWL_WNDPROC), (unsigned long)def,
                (unsigned long)ddraw, (unsigned long)GetWindowLongA(w, GWL_HINSTANCE),
                IsWindowEnabled(w) != 0, GetActiveWindow() == w, GetFocus() == w);
    }
    return TRUE;
}

/* Windows 98's first start opens its Welcome window, which can take
   the activation in the middle of a case: close it first. */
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
    fprintf(out, "Welcome window %s\n", w != NULL ? "closed" : "not open");
    if (w != NULL) {
        PostMessageA(w, WM_CLOSE, 0, 0);
        for (i = 0; i < 100 && IsWindow(w); i++)
            Sleep(100);
    }
}

static void pump(void)
{
    MSG msg;
    DWORD end = GetTickCount() + 300;
    while ((LONG)(GetTickCount() - end) < 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static void windows(void)
{
    pump();
    EnumWindows(log_window, 0);
}

/* IDirectDraw's SetCooperativeLevel is at the same place in each
   interface's vtable, so one call does for all. */
static HRESULT coop(IUnknown *dd, HWND w, DWORD flags)
{
    return ((IDirectDraw *)dd)->lpVtbl->SetCooperativeLevel((IDirectDraw *)dd, w, flags);
}

static IUnknown *make(const GUID *iid)
{
    IDirectDraw *dd1;
    IUnknown *dd = NULL;
    HRESULT hr = DirectDrawCreate(NULL, &dd1, NULL);
    if (FAILED(hr)) {
        fprintf(out, "  DirectDrawCreate %08lX\n", (unsigned long)hr);
        return NULL;
    }
    if (!iid)
        return (IUnknown *)dd1;
    hr = dd1->lpVtbl->QueryInterface(dd1, iid, (void **)&dd);
    dd1->lpVtbl->Release(dd1);
    if (FAILED(hr)) {
        fprintf(out, "  QueryInterface %08lX\n", (unsigned long)hr);
        return NULL;
    }
    return dd;
}

#define FOCUS DDSCL_SETFOCUSWINDOW
#define DEVICE DDSCL_SETDEVICEWINDOW
#define CREATE DDSCL_CREATEDEVICEWINDOW
#define EXCL (DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)

/* One case: a new object, an optional first call, then the call. */
static void one(const char *name, const GUID *iid, DWORD first, HWND first_wnd,
                DWORD flags, HWND w, int show)
{
    IUnknown *dd;
    HRESULT hr;
    /* Each case starts with the window as it was made. */
    SetWindowPos(main_wnd, HWND_NOTOPMOST, 0, 0, 320, 240, SWP_SHOWWINDOW);
    SetForegroundWindow(main_wnd);
    pump();
    dd = make(iid);
    if (!dd)
        return;
    fprintf(out, "%s", name);
    if (first) {
        hr = coop(dd, first_wnd, first);
        fprintf(out, " first %03lX(%s)=%08lX", (unsigned long)first,
                first_wnd ? "hwnd" : "NULL", (unsigned long)hr);
    }
    hr = coop(dd, w, flags);
    fprintf(out, " then %03lX(%s)=%08lX\n", (unsigned long)flags, w ? "hwnd" : "NULL",
            (unsigned long)hr);
    if (show) {
        windows();
        if (show == 3) {
            IDirectDraw *d1;
            if (SUCCEEDED(dd->lpVtbl->QueryInterface(dd, &iid_dd1, (void **)&d1))) {
                hr = d1->lpVtbl->SetDisplayMode(d1, 800, 600, 16);
                fprintf(out, "  SetDisplayMode(800,600,16)=%08lX\n", (unsigned long)hr);
                windows();
                hr = d1->lpVtbl->RestoreDisplayMode(d1);
                fprintf(out, "  RestoreDisplayMode=%08lX\n", (unsigned long)hr);
                windows();
                d1->lpVtbl->Release(d1);
            }
        }
        if (show == 4) {
            dd->lpVtbl->Release(dd);
            fprintf(out, "  released in exclusive mode\n");
            windows();
            return;
        }
        if (show == 2) {
            hr = coop(dd, main_wnd, flags);
            fprintf(out, "  again %03lX=%08lX\n", (unsigned long)flags, (unsigned long)hr);
            windows();
            hr = coop(dd, main_wnd, EXCL);
            fprintf(out, "  EXCL(hwnd)=%08lX\n", (unsigned long)hr);
            windows();
        }
        hr = coop(dd, main_wnd, DDSCL_NORMAL);
        fprintf(out, "  NORMAL(hwnd)=%08lX\n", (unsigned long)hr);
        windows();
    }
    dd->lpVtbl->Release(dd);
    if (show) {
        fprintf(out, "  released\n");
        windows();
    }
}

static void cases(const char *ifname, const GUID *iid)
{
    char n[96];
    struct {
        const char *name;
        DWORD first, flags;
        int first_null, null, show;
    } c[] = {
        {"focus+create+excl", 0, FOCUS | CREATE | EXCL, 0, 0, 1},
        {"focus+create+excl twice", 0, FOCUS | CREATE | EXCL, 0, 0, 2},
        {"focus+create+excl mode", 0, FOCUS | CREATE | EXCL, 0, 0, 3},
        {"focus+create+excl release", 0, FOCUS | CREATE | EXCL, 0, 0, 4},
        {"focus+create+excl+nowindowchanges", 0, FOCUS | CREATE | EXCL | DDSCL_NOWINDOWCHANGES, 0, 0, 0},
        {"focus+create+excl+multithreaded", 0, FOCUS | CREATE | EXCL | DDSCL_MULTITHREADED, 0, 0, 0},
        {"focus+create+excl+fpusetup", 0, FOCUS | CREATE | EXCL | DDSCL_FPUSETUP, 0, 0, 0},
        {"focus+create+excl+modex", 0, FOCUS | CREATE | EXCL | DDSCL_ALLOWMODEX, 0, 0, 0},
        {"focus+create+excl+reboot", 0, FOCUS | CREATE | EXCL | DDSCL_ALLOWREBOOT, 0, 0, 0},
        {"focus+create+excl+device", 0, FOCUS | CREATE | EXCL | DEVICE, 0, 0, 0},
        {"focus+create+excl+normal", 0, FOCUS | CREATE | EXCL | DDSCL_NORMAL, 0, 0, 0},
        {"focus+create+fullscreen", 0, FOCUS | CREATE | DDSCL_FULLSCREEN, 0, 0, 0},
        {"focus+create+exclusiveonly", 0, FOCUS | CREATE | DDSCL_EXCLUSIVE, 0, 0, 0},
        {"focus;create+excl+nowindowchanges+NULL", FOCUS, CREATE | EXCL | DDSCL_NOWINDOWCHANGES, 0, 1, 0},
        {"focus;create+normal+NULL", FOCUS, CREATE | DDSCL_NORMAL, 0, 1, 0},
        {"focus+create+excl+NULL", 0, FOCUS | CREATE | EXCL, 0, 1, 0},
        {"focus+excl", 0, FOCUS | EXCL, 0, 0, 0},
        {"focus+create", 0, FOCUS | CREATE, 0, 0, 0},
        {"focus+create+normal", 0, FOCUS | CREATE | DDSCL_NORMAL, 0, 0, 0},
        {"focus+normal", 0, FOCUS | DDSCL_NORMAL, 0, 0, 0},
        {"focus+nowindowchanges", 0, FOCUS | DDSCL_NOWINDOWCHANGES, 0, 0, 0},
        {"focus+multithreaded", 0, FOCUS | DDSCL_MULTITHREADED, 0, 0, 0},
        {"focus+fpusetup", 0, FOCUS | DDSCL_FPUSETUP, 0, 0, 0},
        {"focus+device", 0, FOCUS | DEVICE, 0, 0, 0},
        {"focus+device+excl", 0, FOCUS | DEVICE | EXCL, 0, 0, 0},
        {"create+excl", 0, CREATE | EXCL, 0, 0, 0},
        {"create+excl+NULL", 0, CREATE | EXCL, 0, 1, 0},
        {"create+normal", 0, CREATE | DDSCL_NORMAL, 0, 0, 0},
        {"focus;create+excl", FOCUS, CREATE | EXCL, 0, 0, 1},
        {"focus;create+excl+NULL", FOCUS, CREATE | EXCL, 0, 1, 1},
        {"focus;device+excl", FOCUS, DEVICE | EXCL, 0, 0, 1},
        {"focus;excl", FOCUS, EXCL, 0, 0, 0},
        {"focus;focus+create+excl", FOCUS, FOCUS | CREATE | EXCL, 0, 0, 1},
        {"excl;focus+create+excl", EXCL, FOCUS | CREATE | EXCL, 0, 0, 0},
        {"excl;focus", EXCL, FOCUS, 0, 0, 0},
    };
    int i;
    for (i = 0; i < (int)(sizeof c / sizeof c[0]); i++) {
        sprintf(n, "%s %s:", ifname, c[i].name);
        one(n, iid, c[i].first, c[i].first_null ? NULL : main_wnd, c[i].flags,
            c[i].null ? NULL : main_wnd, c[i].show);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc = {0};
    char path[MAX_PATH], *slash;
    GetModuleFileNameA(NULL, path, sizeof path);
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "DDCOOP.TXT");
    out = fopen(path, "w");
    if (!out)
        return 1;
    fprintf(out, "GetVersion %08lX\n", (unsigned long)GetVersion());
    close_welcome();
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "ddcoop";
    RegisterClassA(&wc);
    main_wnd = CreateWindowExA(0, "ddcoop", "ddcoop", WS_POPUP | WS_VISIBLE, 0, 0, 320, 240,
                               NULL, NULL, inst, NULL);
    SetForegroundWindow(main_wnd);
    windows();
    cases("DD1", NULL);
    cases("DD2", &iid_dd2);
    cases("DD4", &iid_dd4);
    cases("DD7", &iid_dd7);
    fprintf(out, "done\n");
    fclose(out);
    DestroyWindow(main_wnd);
    return 0;
}
