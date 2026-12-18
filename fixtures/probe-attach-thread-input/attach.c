/* What AttachThreadInput returns, and what it shares between two threads
   of one process: the focus, the active window and SetFocus across them.
   The second thread makes a window and runs its messages. The log is
   C:\ATI\ATI.TXT; its last line is "done". */
#include <windows.h>

static HANDLE out;
static HANDLE ready;
static HWND w1, w2;
static DWORD t1, t2;

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

/* The window's name, for the log: 1, 2, 0 or its handle. */
static const char *name(HWND w)
{
    static char buf[4][16];
    static int i;
    i = (i + 1) & 3;
    if (w == w1)
        return "w1";
    if (w == w2)
        return "w2";
    if (w == NULL)
        return "0";
    wsprintfA(buf[i], "%08lX", (DWORD)w);
    return buf[i];
}

static void attach(const char *what, DWORD a, DWORD b, BOOL on)
{
    char line[160];
    BOOL r;
    SetLastError(0);
    r = AttachThreadInput(a, b, on);
    wsprintfA(line, "AttachThreadInput(%s, %d) = %d, error %lu\r\n", what, on,
              r, GetLastError());
    put(line);
}

static void state(const char *when)
{
    char line[160];
    wsprintfA(line, "%s: GetFocus %s, GetActiveWindow %s, foreground %s\r\n",
              when, name(GetFocus()), name(GetActiveWindow()),
              name(GetForegroundWindow()));
    put(line);
}

static void focus(HWND w)
{
    char line[160];
    HWND r;
    SetLastError(0);
    r = SetFocus(w);
    wsprintfA(line, "SetFocus(%s) = %s, error %lu\r\n", name(w), name(r),
              GetLastError());
    put(line);
}

static void active(HWND w)
{
    char line[160];
    HWND r;
    SetLastError(0);
    r = SetActiveWindow(w);
    wsprintfA(line, "SetActiveWindow(%s) = %s, error %lu\r\n", name(w),
              name(r), GetLastError());
    put(line);
}

static DWORD WINAPI second(LPVOID unused)
{
    MSG m;
    w2 = CreateWindowExA(0, "ATI", "two", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                         300, 40, 200, 150, NULL, NULL, NULL, NULL);
    SetEvent(ready);
    while (GetMessageA(&m, NULL, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
    return 0;
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

void start(void)
{
    WNDCLASSA c = {0};
    HANDLE h;
    char line[160];

    out = CreateFileA("C:\\ATI\\ATI.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    c.lpfnWndProc = DefWindowProcA;
    c.lpszClassName = "ATI";
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&c);
    w1 = CreateWindowExA(0, "ATI", "one", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                         20, 40, 200, 150, NULL, NULL, NULL, NULL);
    SetForegroundWindow(w1);
    SetFocus(w1);
    pump();
    t1 = GetCurrentThreadId();
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    h = CreateThread(NULL, 0, second, NULL, 0, &t2);
    WaitForSingleObject(ready, 5000);
    Sleep(500);
    pump();
    wsprintfA(line, "GetWindowThreadProcessId(w2) is the second thread: %d\r\n",
              GetWindowThreadProcessId(w2, NULL) == t2);
    put(line);

    state("before");
    focus(w2);
    attach("self, self", t1, t1, TRUE);
    attach("self, 0x12345678", t1, 0x12345678, TRUE);
    attach("0x12345678, self", 0x12345678, t1, TRUE);
    attach("self, second", t1, t2, FALSE);
    attach("self, second", t1, t2, TRUE);
    state("attached");
    focus(w2);
    state("after SetFocus(w2)");
    active(w1);
    state("after SetActiveWindow(w1)");
    attach("self, second", t1, t2, TRUE);
    attach("self, second", t1, t2, FALSE);
    state("detached");
    attach("self, second", t1, t2, FALSE);
    attach("second, self", t2, t1, TRUE);
    state("second attached to self");
    attach("second, self", t2, t1, FALSE);
    state("detached again");
    /* The main thread has the foreground now; it attaches to the
       second, whose window isn't active. */
    attach("self, second", t1, t2, TRUE);
    state("attached from the foreground");
    attach("self, second", t1, t2, FALSE);
    state("detached from the foreground");

    PostThreadMessageA(t2, WM_QUIT, 0, 0);
    WaitForSingleObject(h, 5000);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
