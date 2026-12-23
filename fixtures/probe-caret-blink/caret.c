/* When Windows inverts the caret: how often, in which of a thread's
 * message loops, and what the calls on it do to the blinking. A second
 * thread watches a pixel under the caret and logs each change with its
 * time in milliseconds. Writes C:\PRB\CARET.TXT. */
#include <windows.h>

static const char file[] = "C:\\PRB\\CARET.TXT";

static void put(const char *fmt, ...)
{
    char buf[1000];
    DWORD n;
    HANDLE h;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    lstrcatA(buf, "\r\n");
    h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, buf, lstrlenA(buf), &n, NULL);
    CloseHandle(h);
}

static HWND window;
static volatile LONG watching, count, first;
static volatile DWORD since;
static LONG changes[40];
static UINT seen[16], times[16];
static int kinds;

static DWORD WINAPI watch(LPVOID unused)
{
    int last = -1;
    for (;;) {
        HDC dc;
        int on;
        if (!watching) {
            last = -1;
            Sleep(1);
            continue;
        }
        dc = GetDC(window);
        on = GetPixel(dc, 20, 25) == 0;
        ReleaseDC(window, dc);
        if (last < 0)
            first = on;
        else if (on != last && count < 40)
            changes[count++] = GetTickCount() - since;
        last = on;
        Sleep(1);
    }
}

static void saw(UINT message)
{
    int i;
    for (i = 0; i < kinds && seen[i] != message; ++i)
        ;
    if (i == kinds && kinds < 16) {
        seen[kinds++] = message;
        times[i] = 0;
    }
    if (i < 16)
        ++times[i];
}

/* The 118h that the window procedure got. */
static int reached;

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == 0x118)
        ++reached;
    return DefWindowProcA(w, m, wp, lp);
}

static BOOL over(DWORD length)
{
    return GetTickCount() - since >= length;
}

static void begin(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
    kinds = 0;
    count = 0;
    first = -1;
    CreateCaret(window, NULL, 2, 16);
    SetCaretPos(20, 20);
    ShowCaret(window);
    since = GetTickCount();
    watching = 1;
}

static void where(const char *name)
{
    POINT p;
    BOOL ok = GetCaretPos(&p);
    put("  %s: GetCaretPos %d, %ld,%ld", name, ok, p.x, p.y);
}

/* Where a caret is that another one was before. */
static void places(void)
{
    HWND other = CreateWindowExA(0, "STATIC", "", WS_POPUP | WS_VISIBLE, 200, 200, 50, 50, NULL,
                                 NULL, NULL, NULL);
    put("CreateCaret's place");
    where("no caret, the last one at 20,20");
    CreateCaret(window, NULL, 2, 16);
    where("the first caret");
    SetCaretPos(20, 30);
    CreateCaret(window, NULL, 3, 10);
    where("another one of the window, after SetCaretPos to 20,30");
    DestroyCaret();
    where("DestroyCaret");
    CreateCaret(window, NULL, 2, 16);
    where("a new one of the window");
    SetCaretPos(5, 6);
    CreateCaret(other, NULL, 2, 16);
    where("one of another window, after SetCaretPos to 5,6");
    SetCaretPos(7, 8);
    DestroyCaret();
    CreateCaret(window, NULL, 2, 16);
    where("one of the first window, after SetCaretPos to 7,8 and DestroyCaret");
    DestroyWindow(other);
    DestroyCaret();
}

static void finish(const char *name)
{
    char buf[600];
    int i, n = 0;
    watching = 0;
    Sleep(20);
    DestroyCaret();
    buf[0] = 0;
    for (i = 0; i < count; ++i)
        n += wsprintfA(buf + n, " %ld", changes[i]);
    put("%s: %s at first, changes:%s", name, first == 1 ? "on" : first ? "unseen" : "off", buf);
    n = 0;
    buf[0] = 0;
    for (i = 0; i < kinds; ++i)
        n += wsprintfA(buf + n, " %Xh x%u", seen[i], times[i]);
    if (kinds)
        put("    messages:%s", buf);
}

/* A GetMessage loop of `length` ms, ended by a timer. */
static void loop(DWORD length, BOOL dispatch, UINT low, UINT high)
{
    MSG m;
    UINT timer = SetTimer(NULL, 0, 50, NULL);
    static BOOL told;
    while (!over(length)) {
        GetMessageA(&m, NULL, low, high);
        saw(m.message);
        if (m.message == 0x118 && !told) {
            told = TRUE;
            put("    118h: the caret's window %d, wParam %lX, lParam set %d", m.hwnd == window,
                (long)m.wParam, m.lParam != 0);
            reached = 0;
            put("    DispatchMessage: %ld, window procedure called %d times",
                (long)DispatchMessageA(&m), reached);
            continue;
        }
        if (dispatch || m.message != 0x118)
            DispatchMessageA(&m);
    }
    KillTimer(NULL, timer);
}

static void peek(DWORD length, UINT flags, UINT low, UINT high, HWND of)
{
    MSG m;
    while (!over(length)) {
        while (PeekMessageA(&m, of, low, high, flags)) {
            saw(m.message);
            if (flags == PM_NOREMOVE)
                break;
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
}

static void at(DWORD ms)
{
    peek(ms, PM_REMOVE, 0, 0, NULL);
}

static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    put("fault %08lX", e->ExceptionRecord->ExceptionCode);
    put("done");
    ExitProcess(8);
    return EXCEPTION_EXECUTE_HANDLER;
}

void start(void)
{
    WNDCLASSA c = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "caretprobe"};
    DWORD id, n;
    MSG m;
    int i;
    static const UINT rates[] = {200, 1000, 1, 0, 0xFFFFFFFF};
    SetUnhandledExceptionFilter(fault);
    DeleteFileA(file);
    c.hInstance = GetModuleHandleA(NULL);
    c.hCursor = LoadCursorA(NULL, (LPCSTR)IDC_ARROW);
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    RegisterClassA(&c);
    window = CreateWindowExA(WS_EX_TOPMOST, "caretprobe", "Caret", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        50, 50, 300, 200, NULL, NULL, c.hInstance, NULL);
    SetForegroundWindow(window);
    SetFocus(window);
    UpdateWindow(window);
    CreateThread(NULL, 0, watch, NULL, 0, &id);
    put("version %08lX, GetCaretBlinkTime %u", GetVersion(), GetCaretBlinkTime());

    begin();
    loop(3000, TRUE, 0, 0);
    finish("GetMessage and DispatchMessage");
    begin();
    loop(3000, FALSE, 0, 0);
    finish("GetMessage, 118h not dispatched");
    begin();
    loop(3000, TRUE, WM_TIMER, WM_TIMER);
    finish("GetMessage of WM_TIMER only");
    begin();
    peek(3000, PM_REMOVE, 0, 0, NULL);
    finish("PeekMessage, PM_REMOVE");
    begin();
    peek(3000, PM_NOREMOVE, 0, 0, NULL);
    finish("PeekMessage, PM_NOREMOVE");
    begin();
    peek(3000, PM_REMOVE, WM_KEYFIRST, WM_KEYLAST, NULL);
    finish("PeekMessage of keys only");
    begin();
    peek(3000, PM_REMOVE, 0, 0, window);
    finish("PeekMessage of the window");
    begin();
    Sleep(3000);
    finish("Sleep");
    begin();
    while (!over(3000))
        ;
    finish("a loop without calls");
    begin();
    for (n = 0; !over(3000); ++n) {
        MsgWaitForMultipleObjects(0, NULL, FALSE, 3000 - (GetTickCount() - since), QS_ALLINPUT);
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            saw(m.message);
            DispatchMessageA(&m);
        }
    }
    finish("MsgWaitForMultipleObjects and PeekMessage");
    put("    woken %lu times", n);

    begin();
    at(300);
    SetCaretPos(20, 20);
    at(900);
    SetCaretPos(20, 20);
    at(3000);
    finish("SetCaretPos to the same place at 300 and 900");
    begin();
    at(300);
    SetCaretPos(19, 20);
    at(900);
    SetCaretPos(20, 20);
    at(3000);
    finish("SetCaretPos to another place at 300 and 900");
    begin();
    at(700);
    HideCaret(window);
    at(1000);
    ShowCaret(window);
    at(3000);
    finish("HideCaret at 700, ShowCaret at 1000");
    begin();
    at(300);
    HideCaret(window);
    at(900);
    ShowCaret(window);
    at(3000);
    finish("HideCaret at 300, ShowCaret at 900");
    begin();
    at(300);
    HideCaret(window);
    at(1400);
    ShowCaret(window);
    at(3000);
    finish("HideCaret at 300, ShowCaret at 1400");
    begin();
    at(700);
    HideCaret(window);
    at(800);
    SetCaretPos(19, 20);
    at(900);
    ShowCaret(window);
    at(3000);
    finish("HideCaret at 700, SetCaretPos to another place at 800, ShowCaret at 900");
    begin();
    at(700);
    CreateCaret(window, NULL, 2, 16);
    at(800);
    ShowCaret(window);
    at(3000);
    finish("CreateCaret at 700, ShowCaret at 800");
    begin();
    at(300);
    HideCaret(window);
    ShowCaret(window);
    at(3000);
    finish("HideCaret and ShowCaret at 300");
    begin();
    at(700);
    InvalidateRect(window, NULL, TRUE);
    UpdateWindow(window);
    at(3000);
    finish("the window painted at 700");
    begin();
    at(300);
    InvalidateRect(window, NULL, TRUE);
    UpdateWindow(window);
    at(3000);
    finish("the window painted at 300");
    begin();
    at(700);
    EnableWindow(window, FALSE);
    at(3000);
    finish("the window disabled at 700");
    EnableWindow(window, TRUE);
    SetFocus(window);
    begin();
    at(300);
    EnableWindow(window, FALSE);
    at(3000);
    finish("the window disabled at 300");
    EnableWindow(window, TRUE);
    SetFocus(window);
    begin();
    at(700);
    SetFocus(NULL);
    at(3000);
    finish("the focus taken away at 700");
    SetFocus(window);
    begin();
    at(300);
    SetFocus(NULL);
    at(3000);
    finish("the focus taken away at 300");
    SetFocus(window);
    begin();
    at(700);
    for (n = 0; PeekMessageA(&m, NULL, 0, 0, PM_REMOVE); ++n)
        ;
    m.hwnd = window;
    m.message = 0x118;
    m.wParam = 0xFFFF;
    m.lParam = 0;
    reached = 0;
    DispatchMessageA(&m);
    i = reached;
    at(3000);
    finish("118h of our own dispatched at 700, wParam FFFF, lParam 0");
    put("    window procedure called %d times", i);
    begin();
    at(300);
    DestroyCaret();
    at(3000);
    finish("DestroyCaret at 300");

    places();
    for (i = 0; i < 5; ++i) {
        SetLastError(1234);
        n = SetCaretBlinkTime(rates[i]);
        put("SetCaretBlinkTime %u: %lu, error %lu, GetCaretBlinkTime %u", rates[i], n,
            GetLastError(), GetCaretBlinkTime());
        begin();
        at(2500);
        finish("  a new caret");
    }
    SetCaretBlinkTime(530);
    begin();
    at(700);
    SetCaretBlinkTime(200);
    at(3000);
    finish("SetCaretBlinkTime 200 at 700");
    SetCaretBlinkTime(530);
    begin();
    at(300);
    SetCaretBlinkTime(200);
    at(3000);
    finish("SetCaretBlinkTime 200 at 300");
    for (i = 0; i < 4; ++i) {
        static const UINT large[] = {0xFFFE, 0xFFFF, 0x10000, 100000};
        n = SetCaretBlinkTime(large[i]);
        put("SetCaretBlinkTime %u: %lu, GetCaretBlinkTime %u", large[i], n, GetCaretBlinkTime());
    }
    SetCaretBlinkTime(530);
    put("GetCaretBlinkTime %u", GetCaretBlinkTime());
    put("done");
    ExitProcess(0);
}
