/* HELPBUSY.EXE: does the help viewer's window show, paint and stay whole
   while the program that called WinHelp always has something to paint? The
   window is invalidated before each look at the queue, as Hard Truck: Road
   to Victory's menu does. Logs when the viewer's window is there and shows,
   and which messages the loop took for the program's window and for
   others. Writes C:\HELPBUSY.TXT. */
#include <windows.h>

static HANDLE out;
static HWND win;

static void put(const char *fmt, ...)
{
    char line[300];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    wvsprintfA(line, fmt, a);
    va_end(a);
    WriteFile(out, line, lstrlenA(line), &n, 0);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

/* The loop for `ms`: `busy` leaves the window something to paint always. */
static void loop(const char *name, DWORD ms, int busy)
{
    DWORD start = GetTickCount(), made = 0, shown = 0, t;
    int paints = 0, timers = 0, others = 0, rest = 0, empty = 0;
    MSG m;
    HWND v;
    while ((t = GetTickCount() - start) < ms) {
        v = FindWindowA("MS_WINHELP", 0);
        if (v && !made) made = t + 1;
        if (v && !shown && IsWindowVisible(v)) shown = t + 1;
        if (busy) InvalidateRect(win, 0, FALSE);
        if (!PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            empty++;
            Sleep(5);
            continue;
        }
        if (m.hwnd != win) others++;
        else if (m.message == WM_PAINT) paints++;
        else if (m.message == WM_TIMER) timers++;
        else rest++;
        DispatchMessageA(&m);
    }
    put("%s: viewer made after %ld ms, shown after %ld ms\r\n", name, (long)made - 1,
        (long)shown - 1);
    put("  own WM_PAINT %d, own WM_TIMER %d, other own %d, for other windows %d, empty %d\r\n",
        paints, timers, rest, others, empty);
}

/* The visible windows of other programs, but for the shell's. */
static BOOL CALLBACK each(HWND h, LPARAM l)
{
    char name[60], title[80];
    DWORD process = 0;
    GetWindowThreadProcessId(h, &process);
    if (process == GetCurrentProcessId() || !IsWindowVisible(h)) return TRUE;
    GetClassNameA(h, name, sizeof name);
    if (!lstrcmpA(name, "Progman") || !lstrcmpA(name, "Shell_TrayWnd")) return TRUE;
    GetWindowTextA(h, title, sizeof title);
    put("  shown: %s \"%s\"%s\r\n", name, title, GetForegroundWindow() == h ? ", in front" : "");
    return TRUE;
}

/* The help opened by a caller that is busy or not, looked at after some
   seconds, and again once the caller rests. */
static void session(const char *name, int busy)
{
    put("%s: WinHelp %d\r\n", name, WinHelpA(win, "C:\\ANY.HLP", HELP_CONTENTS, 0));
    loop("  first", 15000, busy);
    EnumWindows(each, 0);
    loop("  then idle", 5000, 0);
    EnumWindows(each, 0);
    WinHelpA(win, 0, HELP_QUIT, 0);
    loop("  after HELP_QUIT, idle", 3000, 0);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA c;
    out = CreateFileA("C:\\HELPBUSY.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    ZeroMemory(&c, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = inst;
    c.lpszClassName = "helpbusy";
    c.hbrBackground = GetStockObject(BLACK_BRUSH);
    RegisterClassA(&c);
    win = CreateWindowExA(0, "helpbusy", "busy", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, inst,
                          0);
    SetTimer(win, 1, 50, 0);
    loop("before, idle", 1000, 0);
    session("caller idle", 0);
    session("caller busy", 1);
    session("caller busy again", 1);
    put("done\r\n");
    CloseHandle(out);
    return 0;
}
