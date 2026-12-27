/* XMSG.EXE: what a window procedure gets when another process sends it
 * a system message that carries a pointer (issue 3671). Writes
 * C:\PRB\XMSG.TXT.
 *
 * Run with no arguments, it is process A: it makes a window, starts
 * itself again as process B with the window's handle, and handles the
 * window's messages until B ends. Its window procedure logs, for each
 * message B causes that has a pointer in lParam, whether the pointer is
 * readable in A and what it points to. It changes WM_WINDOWPOSCHANGING's
 * cx to 123 and fills WM_GETTEXT's buffer, to see whether B gets those
 * back. B calls SetWindowTextA, SetWindowPos (a size), SendMessageA
 * with WM_GETTEXT and BringWindowToTop on A's window, and logs what it
 * gets, to C:\PRB\XMSGB.TXT, which A copies into its own log.
 */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;
static int in_b;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(out, line, n, &n, 0);
}

static const char *name_of(UINT msg)
{
    switch (msg) {
    case WM_WINDOWPOSCHANGING: return "WM_WINDOWPOSCHANGING";
    case WM_WINDOWPOSCHANGED: return "WM_WINDOWPOSCHANGED";
    case WM_GETMINMAXINFO: return "WM_GETMINMAXINFO";
    case WM_NCCALCSIZE: return "WM_NCCALCSIZE";
    case WM_SETTEXT: return "WM_SETTEXT";
    case WM_GETTEXT: return "WM_GETTEXT";
    case WM_STYLECHANGING: return "WM_STYLECHANGING";
    case WM_STYLECHANGED: return "WM_STYLECHANGED";
    }
    return 0;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    const char *name = name_of(msg);
    if (name && InSendMessage()) {
        int readable = !IsBadReadPtr((void *)lp, 4);
        put("A: %s from B: lParam %s\r\n", name,
            readable ? "readable" : "not readable");
        if (readable && msg == WM_WINDOWPOSCHANGING) {
            WINDOWPOS *p = (WINDOWPOS *)lp;
            put("A: WINDOWPOS hwnd is the window %d, cx %d cy %d flags %X\r\n",
                p->hwnd == hwnd, p->cx, p->cy, p->flags);
            if (!(p->flags & SWP_NOSIZE))
                p->cx = 123;
        }
        if (readable && msg == WM_SETTEXT)
            put("A: WM_SETTEXT text \"%s\"\r\n", (char *)lp);
        if (readable && msg == WM_NCCALCSIZE && wp) {
            NCCALCSIZE_PARAMS *p = (NCCALCSIZE_PARAMS *)lp;
            put("A: NCCALCSIZE_PARAMS lppos readable %d\r\n",
                !IsBadReadPtr(p->lppos, sizeof(WINDOWPOS)));
        }
        if (msg == WM_GETTEXT && !IsBadWritePtr((void *)lp, wp)) {
            lstrcpynA((char *)lp, "text from A", wp);
            return lstrlenA((char *)lp);
        }
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static void run_b(HWND w)
{
    RECT r;
    char text[64];
    LRESULT n;

    put("B: SetWindowTextA %d\r\n", SetWindowTextA(w, "set by B"));
    put("B: SetWindowPos %d\r\n",
        SetWindowPos(w, 0, 0, 0, 200, 150,
                     SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    GetWindowRect(w, &r);
    put("B: width after SetWindowPos %d\r\n", r.right - r.left);
    lstrcpyA(text, "unchanged");
    n = SendMessageA(w, WM_GETTEXT, sizeof text, (LPARAM)text);
    put("B: WM_GETTEXT gave %d \"%s\"\r\n", (int)n, text);
    put("B: BringWindowToTop %d\r\n", BringWindowToTop(w));
    put("B: done\r\n");
}

static DWORD parse(const char *s)
{
    DWORD v = 0;
    while (*s >= '0' && *s <= '9')
        v = v * 10 + (*s++ - '0');
    return v;
}

void start(void)
{
    char *cmd = GetCommandLineA();
    char *arg;
    WNDCLASSA wc;
    HWND w;
    char line[300], exe[MAX_PATH];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    MSG m;
    DWORD n;
    HANDLE b;
    char buf[2048];

    /* The arguments: after the program's name, quoted or not. */
    arg = cmd;
    if (*arg == '"') {
        arg++;
        while (*arg && *arg != '"')
            arg++;
        if (*arg)
            arg++;
    } else {
        while (*arg && *arg != ' ')
            arg++;
    }
    while (*arg == ' ')
        arg++;
    in_b = *arg == 'B';
    out = CreateFileA(in_b ? "C:\\PRB\\XMSGB.TXT" : "C:\\PRB\\XMSG.TXT",
                      GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (in_b) {
        run_b((HWND)parse(arg + 2));
        CloseHandle(out);
        ExitProcess(0);
    }

    put("version %08X\r\n", GetVersion());
    wc.style = 0;
    wc.lpfnWndProc = proc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = GetModuleHandleA(0);
    wc.hIcon = 0;
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszMenuName = 0;
    wc.lpszClassName = "XmsgA";
    RegisterClassA(&wc);
    w = CreateWindowA("XmsgA", "XMSG A", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                      10, 10, 100, 100, 0, 0, wc.hInstance, 0);

    GetModuleFileNameA(0, exe, sizeof exe);
    wsprintfA(line, "\"%s\" B %u", exe, (DWORD)w);
    for (n = 0; n < sizeof si; n++)
        ((char *)&si)[n] = 0;
    si.cb = sizeof si;
    if (!CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        put("A: CreateProcessA failed %u\r\n", GetLastError());
    } else {
        for (;;) {
            DWORD r = MsgWaitForMultipleObjects(1, &pi.hProcess, FALSE,
                                                20000, QS_ALLINPUT);
            if (r != WAIT_OBJECT_0 + 1)
                break;
            while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessageA(&m);
        }
        GetWindowTextA(w, line, sizeof line);
        put("A: title now \"%s\"\r\n", line);
        b = CreateFileA("C:\\PRB\\XMSGB.TXT", GENERIC_READ, 0, 0,
                        OPEN_EXISTING, 0, 0);
        if (b != INVALID_HANDLE_VALUE) {
            ReadFile(b, buf, sizeof buf, &n, 0);
            WriteFile(out, buf, n, &n, 0);
            CloseHandle(b);
        }
    }
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
