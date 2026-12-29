/* The main thread activates a window of its own while a second thread's
 * window is in front and that thread looks for no messages. In the first
 * cases a hidden popup of the second thread that the main window owns
 * still joins the threads' input queues; in the others it is gone. The
 * second thread looks for messages again after 6 s, or never in the last
 * case, so the log shows whether the call waited for it. */
#include <stdarg.h>
#include <stdio.h>
#include <windows.h>

static HWND mainw, cover, mid, own, theirs, late;
static volatile LONG stopped, resume, ended;
static int hides, keeps, visible;
static volatile DWORD called;
static CRITICAL_SECTION busy;

static void put(const char *text, ...)
{
    char line[300];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, text);
    vsprintf(line, text, a);
    va_end(a);
    strcat(line, "\r\n");
    EnterCriticalSection(&busy);
    f = CreateFileA("C:\\PRB\\TIED.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, strlen(line), &n, 0);
    CloseHandle(f);
    LeaveCriticalSection(&busy);
}

static const char *who(HWND w)
{
    return !w ? "none" : w == mainw ? "main" : w == cover ? "cover" : w == mid ? "mid"
         : w == own ? "own" : w == theirs ? "theirs" : w == late ? "late" : "other";
}

static HWND make(DWORD style, int x, HWND owner)
{
    return CreateWindowExA(0, "STATIC", 0, WS_POPUP | style, x, 0, 10, 10, owner, 0, 0, 0);
}

static void pump(DWORD ms)
{
    MSG m;
    DWORD from = GetTickCount();
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    } while (GetTickCount() - from < ms);
}

static DWORD WINAPI second(void *unused)
{
    Sleep(100);
    mid = make(0, 80, mainw);
    own = make(hides ? WS_VISIBLE : 0, 20, mid);
    SetActiveWindow(own);
    put("  own activated: front %s, active %s", who(GetForegroundWindow()), who(GetActiveWindow()));
    if (hides)
        ShowWindow(own, SW_HIDE);
    else
        DestroyWindow(own);
    Sleep(200);
    put("  own %s: front %s", hides ? "hidden" : "destroyed", who(GetForegroundWindow()));
    if (!keeps)
        DestroyWindow(mid);
    theirs = make(WS_VISIBLE, 40, 0);
    put("  theirs made: front %s, active %s", who(GetForegroundWindow()), who(GetActiveWindow()));
    if (keeps == 2) {
        DestroyWindow(mid);
        put("  mid destroyed: front %s, active %s", who(GetForegroundWindow()),
            who(GetActiveWindow()));
    }
    stopped = 1;
    while (!resume)
        Sleep(10);
    pump(1000);
    if (hides)
        DestroyWindow(own);
    if (keeps == 1)
        DestroyWindow(mid);
    DestroyWindow(theirs);
    ended = 1;
    return 0;
}

/* Lets the second thread go on 6 s after the call began, or ends the
 * program 15 s after it in the last case. */
static DWORD WINAPI watch(void *never)
{
    DWORD from = called;
    Sleep(3000);
    put("  3 s after the call began: %s", called == from ? "still in it" : "returned");
    if (never) {
        Sleep(12000);
        put("  15 s: %s", called == from ? "still in it" : "returned");
        put("done");
        ExitProcess(0);
    }
    Sleep(3000);
    resume = 1;
    return 0;
}

static void one(const char *name, int hide, int keep, int show, int never)
{
    DWORD id, from;
    HANDLE t, w;
    put("%s", name);
    hides = hide;
    keeps = keep;
    visible = show;
    stopped = resume = ended = 0;
    mainw = make(WS_VISIBLE, 0, 0);
    SetForegroundWindow(mainw);
    cover = make(WS_VISIBLE, 60, mainw);
    t = CreateThread(0, 0, second, 0, 0, &id);
    while (!stopped)
        pump(10);
    pump(300);
    from = called = GetTickCount();
    w = CreateThread(0, 0, watch, never ? &id : 0, 0, &id);
    Sleep(50);
    late = make(visible ? WS_VISIBLE : 0, 20, mainw);
    if (!visible)
        SetActiveWindow(late);
    put("  %s took %lu ms: front %s, active %s", visible ? "CreateWindowEx" : "SetActiveWindow",
        GetTickCount() - from - 50, who(GetForegroundWindow()), who(GetActiveWindow()));
    called = 0;
    while (!ended)
        pump(50);
    WaitForSingleObject(t, 5000);
    WaitForSingleObject(w, 9000);
    DestroyWindow(late);
    DestroyWindow(cover);
    DestroyWindow(mainw);
    pump(300);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int show)
{
    int k;
    InitializeCriticalSection(&busy);
    /* Windows 98's Welcome window comes some time after the start. */
    for (k = 0; k < 100; k++) {
        HWND welcome = FindWindowA("WL98CLASS", 0);
        if (welcome) {
            PostMessageA(welcome, WM_CLOSE, 0, 0);
            Sleep(1000);
            break;
        }
        Sleep(100);
    }
    DeleteFileA("C:\\PRB\\TIED.TXT");
    one("own destroyed, mid stays", 0, 1, 0, 0);
    one("own hidden, mid stays", 1, 1, 0, 0);
    one("own destroyed, mid stays, a visible window made", 0, 1, 1, 0);
    one("own destroyed, mid destroyed", 0, 0, 0, 0);
    one("own hidden, mid destroyed", 1, 0, 0, 0);
    one("own destroyed, mid destroyed after theirs is made", 0, 2, 0, 0);
    one("own hidden, mid destroyed after theirs is made", 1, 2, 0, 0);
    one("own destroyed, mid stays, the second thread never looks", 0, 1, 0, 1);
    return 0;
}
