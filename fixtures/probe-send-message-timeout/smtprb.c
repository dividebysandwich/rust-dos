/* SMTPRB.EXE: what SendMessageTimeoutA returns on Windows 98 SE, and
   what it leaves in its result and in GetLastError, for a window of the
   caller's own thread and of another thread, with and without a place
   for the result, for a window procedure that returns 0 and one that
   returns 42, and when the send times out (Wine's msg.c
   test_SendMessageTimeout). SendMessageA to the other thread's window,
   which shares the reply's path, is logged too. Writes
   C:\SMTPRB\SMTPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

#define WM_RET0 (WM_USER + 0)
#define WM_RET42 (WM_USER + 1)
#define WM_SLOW (WM_USER + 2)

static HANDLE log;
static HINSTANCE inst;
static HWND mine;
static HWND theirs;
static HANDLE made, quit;
static volatile LONG handled;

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

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_RET0 || m == WM_RET42 || m == WM_SLOW) {
        InterlockedIncrement((LONG *)&handled);
        if (m == WM_SLOW)
            Sleep(500);
        return m == WM_RET42 ? 42 : 0;
    }
    return DefWindowProcA(h, m, wp, lp);
}

/* The other thread: a window, and a message loop until `quit`. */
static DWORD WINAPI other(void *arg)
{
    MSG m;
    (void)arg;
    theirs = CreateWindowExA(0, "SmtPrb", "Theirs", WS_OVERLAPPED, 0, 0, 50, 50, 0, 0, inst, 0);
    SetEvent(made);
    for (;;) {
        DWORD r = MsgWaitForMultipleObjects(1, &quit, FALSE, INFINITE, QS_ALLINPUT);
        if (r == WAIT_OBJECT_0)
            break;
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
    }
    DestroyWindow(theirs);
    return 0;
}

/* A thread with a window that takes no message: it ends 500 ms after
   it made the window, with whatever was sent to it still queued. */
static HWND deaf_window;
static HANDLE deaf_made;
static DWORD WINAPI deaf(void *arg)
{
    (void)arg;
    deaf_window = CreateWindowExA(0, "SmtPrb", "Deaf", WS_OVERLAPPED, 0, 0, 50, 50, 0, 0,
                                  inst, 0);
    SetEvent(deaf_made);
    Sleep(500);
    return 0;
}

static HANDLE start_deaf(void)
{
    DWORD id;
    HANDLE t;
    ResetEvent(deaf_made);
    t = CreateThread(0, 0, deaf, 0, 0, &id);
    WaitForSingleObject(deaf_made, INFINITE);
    return t;
}

static void smt(const char *what, HWND h, UINT msg, UINT flags, UINT timeout, int with_out)
{
    DWORD result = 0xDEADBEEF;
    LRESULT r;
    handled = 0;
    SetLastError(0xDEADBEEF);
    r = SendMessageTimeoutA(h, msg, 0, 0, flags, timeout, with_out ? &result : 0);
    put("%s: returns %d error %X result %X handled %d\r\n", what, (int)r,
        (unsigned)GetLastError(), (unsigned)result, (int)handled);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HANDLE t;
    DWORD id;
    LRESULT r;

    log = CreateFileA("C:\\SMTPRB\\SMTPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "SmtPrb";
    RegisterClassA(&wc);
    mine = CreateWindowExA(0, "SmtPrb", "Mine", WS_OVERLAPPED, 0, 0, 50, 50, 0, 0, inst, 0);
    made = CreateEventA(0, TRUE, FALSE, 0);
    quit = CreateEventA(0, TRUE, FALSE, 0);
    t = CreateThread(0, 0, other, 0, 0, &id);
    WaitForSingleObject(made, INFINITE);

    smt("own thread, returns 0, with result", mine, WM_RET0, SMTO_NORMAL, 1000, 1);
    smt("own thread, returns 0, no result", mine, WM_RET0, SMTO_NORMAL, 1000, 0);
    smt("own thread, returns 42, with result", mine, WM_RET42, SMTO_NORMAL, 1000, 1);
    smt("own thread, returns 42, no result", mine, WM_RET42, SMTO_NORMAL, 1000, 0);
    smt("own thread, timeout 0", mine, WM_RET42, SMTO_NORMAL, 0, 1);

    smt("other thread, returns 0, with result", theirs, WM_RET0, SMTO_NORMAL, 1000, 1);
    smt("other thread, returns 0, no result", theirs, WM_RET0, SMTO_NORMAL, 1000, 0);
    smt("other thread, returns 42, with result", theirs, WM_RET42, SMTO_NORMAL, 1000, 1);
    smt("other thread, returns 42, no result", theirs, WM_RET42, SMTO_NORMAL, 1000, 0);
    smt("other thread, SMTO_BLOCK, returns 42", theirs, WM_RET42, SMTO_BLOCK, 1000, 1);
    smt("other thread, SMTO_ABORTIFHUNG, returns 42", theirs, WM_RET42, SMTO_ABORTIFHUNG,
        1000, 1);
    smt("other thread, timeout 0", theirs, WM_RET42, SMTO_NORMAL, 0, 1);
    Sleep(200);
    smt("other thread, timeout 0x7FFFFFFF", theirs, WM_RET42, SMTO_NORMAL, 0x7FFFFFFF, 1);
    smt("other thread, timeout 0x80000000", theirs, WM_RET42, SMTO_NORMAL, 0x80000000, 1);
    smt("other thread, 500 ms handler, timeout 100", theirs, WM_SLOW, SMTO_NORMAL, 100, 1);
    Sleep(700);
    put("  handled after the wait %d\r\n", (int)handled);

    handled = 0;
    r = SendMessageA(theirs, WM_RET42, 0, 0);
    put("SendMessageA other thread, returns 42: %d handled %d\r\n", (int)r, (int)handled);

    {
        HWND gone = CreateWindowExA(0, "SmtPrb", "Gone", WS_OVERLAPPED, 0, 0, 50, 50, 0, 0,
                                    inst, 0);
        DestroyWindow(gone);
        smt("destroyed window", gone, WM_RET42, SMTO_NORMAL, 1000, 1);
    }

    /* The receiver ends without taking the message. */
    deaf_made = CreateEventA(0, TRUE, FALSE, 0);
    {
        HANDLE d = start_deaf();
        smt("thread ends unanswered, with result", deaf_window, WM_RET42, SMTO_NORMAL, 3000,
            1);
        WaitForSingleObject(d, INFINITE);
        d = start_deaf();
        smt("thread ends unanswered, no result", deaf_window, WM_RET42, SMTO_NORMAL, 3000, 0);
        WaitForSingleObject(d, INFINITE);
        d = start_deaf();
        handled = 0;
        SetLastError(0xDEADBEEF);
        r = SendMessageA(deaf_window, WM_RET42, 0, 0);
        put("SendMessageA, thread ends unanswered: %d error %X handled %d\r\n", (int)r,
            (unsigned)GetLastError(), (int)handled);
        WaitForSingleObject(d, INFINITE);
    }

    SetEvent(quit);
    WaitForSingleObject(t, INFINITE);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
