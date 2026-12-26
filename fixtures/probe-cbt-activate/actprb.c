/* ACTPRB.EXE: when Windows 98 SE calls a WH_CBT hook with HCBT_ACTIVATE,
   what its CBTACTIVATESTRUCT holds, where the call comes among the
   activation's messages, and what a hook that returns nonzero stops.
   Logs, for three windows A, B and C of this thread, the hook's calls
   (HCBT_ACTIVATE with the window, fMouse and hWndActive; HCBT_SETFOCUS)
   and the activation and focus messages each window gets, then the
   call's result and the active, foreground and focus windows. Writes
   C:\ACTPRB\ACTPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;
static HWND wa, wb, wc;
static int logging;
/* Nonzero makes the hook refuse HCBT_ACTIVATE. */
static int refuse;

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

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static const char *tag(HWND h)
{
    if (!h)
        return "none";
    if (h == wa)
        return "A";
    if (h == wb)
        return "B";
    if (h == wc)
        return "C";
    return "other";
}

static const char *name(UINT m)
{
    switch (m) {
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    case WM_SHOWWINDOW: return "WM_SHOWWINDOW";
    case WM_WINDOWPOSCHANGING: return "WM_WINDOWPOSCHANGING";
    case WM_WINDOWPOSCHANGED: return "WM_WINDOWPOSCHANGED";
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    const char *n = name(m);
    if (logging && n) {
        if (m == WM_WINDOWPOSCHANGING || m == WM_WINDOWPOSCHANGED)
            put("  %s %s flags %04X\r\n", tag(h), n, ((WINDOWPOS *)lp)->flags);
        else if (m == WM_ACTIVATE || m == WM_NCACTIVATE || m == WM_SETFOCUS ||
                 m == WM_KILLFOCUS)
            put("  %s %s %X %s\r\n", tag(h), n, (unsigned)LOWORD(wp), tag((HWND)lp));
        else
            put("  %s %s %X\r\n", tag(h), n, (unsigned)wp);
    }
    return DefWindowProcA(h, m, wp, lp);
}

static LRESULT CALLBACK cbt(int code, WPARAM wp, LPARAM lp)
{
    if (logging && code == HCBT_ACTIVATE) {
        CBTACTIVATESTRUCT *s = (CBTACTIVATESTRUCT *)lp;
        put("  CBT HCBT_ACTIVATE %s fMouse %d hWndActive %s%s\r\n", tag((HWND)wp),
            s ? s->fMouse : -1, s ? tag(s->hWndActive) : "-",
            refuse ? ", refused" : "");
        if (refuse)
            return 1;
    } else if (logging && code == HCBT_SETFOCUS) {
        put("  CBT HCBT_SETFOCUS %s from %s\r\n", tag((HWND)wp), tag((HWND)lp));
    }
    return CallNextHookEx(0, code, wp, lp);
}

static void where(void)
{
    put("  active %s foreground %s focus %s\r\n", tag(GetActiveWindow()),
        tag(GetForegroundWindow()), tag(GetFocus()));
}

static HWND make(int x, DWORD style)
{
    return CreateWindowExA(0, "ActPrb", "actprb", style, x, 40, 160, 120, 0, 0, inst, 0);
}

/* Logs what happens from here until the queue is empty. */
static void begin(const char *what)
{
    put("%s:\r\n", what);
    logging = 1;
}

static void end(int result)
{
    pump();
    logging = 0;
    put("  returned %X\r\n", result);
    where();
}

void start(void)
{
    WNDCLASSA wcl = {0};

    log = CreateFileA("C:\\ACTPRB\\ACTPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X\r\n", GetVersion());
    wcl.lpfnWndProc = proc;
    wcl.hInstance = inst;
    wcl.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wcl.lpszClassName = "ActPrb";
    RegisterClassA(&wcl);
    SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());

    /* The desktop takes the foreground for a while after Windows starts
       the program from WIN.INI: wait until it has. */
    Sleep(8000);
    pump();

    wa = make(10, WS_OVERLAPPEDWINDOW);
    wb = make(200, WS_OVERLAPPEDWINDOW);
    wc = make(390, WS_OVERLAPPEDWINDOW);

    /* 1: the first window shown, with nothing active in the thread. */
    begin("1 ShowWindow(A, SW_SHOW)");
    end(ShowWindow(wa, SW_SHOW));

    /* 2: another window shown over the active one. */
    begin("2 ShowWindow(B, SW_SHOWNORMAL)");
    end(ShowWindow(wb, SW_SHOWNORMAL));

    /* 3: SetActiveWindow of the other shown window. */
    begin("3 SetActiveWindow(A)");
    end((int)(INT_PTR)SetActiveWindow(wa) == (int)(INT_PTR)wb ? 0xB : 0);

    /* 4: SetActiveWindow of the active window. */
    begin("4 SetActiveWindow(A) again");
    end(SetActiveWindow(wa) == wa ? 0xA : 0);

    /* 5: the hook refuses SetActiveWindow(B). */
    refuse = 1;
    begin("5 SetActiveWindow(B), refused");
    {
        HWND r = SetActiveWindow(wb);
        end(r == wa ? 0xA : r == wb ? 0xB : r ? 0xFF : 0);
    }

    /* 6: the hook refuses the activation of ShowWindow(C, SW_SHOW). */
    begin("6 ShowWindow(C, SW_SHOW), refused");
    end(ShowWindow(wc, SW_SHOW));
    put("  C visible %d\r\n", IsWindowVisible(wc));

    /* 7: the hook refuses SetFocus(B). */
    begin("7 SetFocus(B), refused");
    {
        HWND r = SetFocus(wb);
        end(r == wa ? 0xA : r == wb ? 0xB : r == wc ? 0xC : r ? 0xFF : 0);
    }

    /* 8: the hook refuses SetForegroundWindow(B). */
    begin("8 SetForegroundWindow(B), refused");
    end(SetForegroundWindow(wb));
    refuse = 0;

    /* 9: SetFocus to an inactive window activates it. */
    begin("9 SetFocus(B)");
    {
        HWND r = SetFocus(wb);
        end(r == wa ? 0xA : r == wb ? 0xB : r == wc ? 0xC : r ? 0xFF : 0);
    }

    /* 10: SetForegroundWindow of another window of the thread. */
    begin("10 SetForegroundWindow(C)");
    end(SetForegroundWindow(wc));

    /* 11: SetActiveWindow(NULL). */
    begin("11 SetActiveWindow(NULL)");
    {
        HWND r = SetActiveWindow(0);
        end(r == wa ? 0xA : r == wb ? 0xB : r == wc ? 0xC : r ? 0xFF : 0);
    }

    /* 12: SetActiveWindow(A) with no window active. */
    begin("12 SetActiveWindow(A) from none");
    {
        HWND r = SetActiveWindow(wa);
        end(r == wa ? 0xA : r == wb ? 0xB : r == wc ? 0xC : r ? 0xFF : 0);
    }

    /* 13: the active window destroyed: another is activated. */
    begin("13 DestroyWindow(A)");
    end(DestroyWindow(wa));
    wa = 0;

    /* 14: the active window hidden, the hook refusing the next one. */
    SetActiveWindow(wb);
    pump();
    refuse = 1;
    begin("14 ShowWindow(B, SW_HIDE), refused");
    end(ShowWindow(wb, SW_HIDE));
    refuse = 0;

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
