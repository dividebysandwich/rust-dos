/* What a message's time and place are, and what GetMessageTime and
   GetMessagePos give, when 100 ms pass between the event that makes a
   message and its take, for a Win32 program on Windows 98 SE. Before
   each case the program posts itself a message and takes it, so that
   GetMessageTime and GetMessagePos have a known value, then moves the
   cursor. Each case peeks at the message without removing it, then
   takes it: the first WM_PAINT of its window before any other message,
   a posted message, a WM_PAINT after InvalidateRect, a WM_TIMER that
   came due 150 ms before the take, a WM_PAINT and a WM_QUIT that it
   posts itself 100 ms after the known message, so their times differ
   from its, a WM_QUIT posted with PostMessage, a WM_PAINT posted with
   PostThreadMessage and a WM_QUIT after PostQuitMessage, then a posted
   message, a posted WM_PAINT and a posted WM_QUIT taken by GetMessage.
   The log goes to C:\MSGPEEK.TXT. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static HWND hwnd;
static int moves;

static LRESULT CALLBACK wnd_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;

    if (msg == WM_PAINT) {
        BeginPaint(w, &ps);
        EndPaint(w, &ps);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}

static void move(void)
{
    moves++;
    SetCursorPos(100 + moves * 10, 200 + moves * 10);
}

/* Logs GetMessageTime, GetMessagePos and GetTickCount, after what. */
static void state(const char *what)
{
    DWORD pos = GetMessagePos();

    fprintf(out, "%s: GetMessageTime %lu, GetMessagePos %d,%d, GetTickCount %lu\n",
            what, (DWORD)GetMessageTime(), (short)LOWORD(pos), (short)HIWORD(pos),
            GetTickCount());
}

/* Peeks at the next message from first to last with flags, and logs
   it and the state. Returns whether there was one. */
static int peek(const char *what, UINT first, UINT last, UINT flags)
{
    MSG msg;
    char line[128];

    if (!PeekMessage(&msg, NULL, first, last, flags)) {
        fprintf(out, "%s: none\n", what);
        return 0;
    }
    sprintf(line, "%s: message %04X time %lu pt %ld,%ld", what, msg.message,
            msg.time, msg.pt.x, msg.pt.y);
    state(line);
    if (flags & PM_REMOVE && msg.message != WM_QUIT)
        DispatchMessage(&msg);
    return 1;
}

static void known(void);

/* Takes the next message from first to last by GetMessage, and logs it
   and the state. */
static void get(const char *what, UINT first, UINT last)
{
    MSG msg;
    char line[128];
    BOOL got = GetMessage(&msg, NULL, first, last);

    sprintf(line, "%s: returned %d, message %04X time %lu pt %ld,%ld", what, got,
            msg.message, msg.time, msg.pt.x, msg.pt.y);
    state(line);
    if (msg.message != WM_QUIT)
        DispatchMessage(&msg);
}

/* Posts message with post 100 ms after the known message, moves the
   cursor and waits 100 ms, then takes it by GetMessage. */
static void posted_get(const char *what, UINT message, int thread)
{
    known();
    Sleep(100);
    move();
    if (thread)
        PostThreadMessage(GetCurrentThreadId(), message, 0, 0);
    else
        PostMessage(hwnd, message, 0, 0);
    Sleep(100);
    move();
    get(what, message, message);
}

/* Peeks at the message without removing it, then takes it. */
static void both(const char *what, UINT first, UINT last)
{
    char name[64];

    sprintf(name, "%s, PM_NOREMOVE", what);
    peek(name, first, last, PM_NOREMOVE);
    sprintf(name, "%s, PM_REMOVE", what);
    peek(name, first, last, PM_REMOVE);
}

/* A posted message, taken at once: the known value. */
static void known(void)
{
    move();
    PostThreadMessage(GetCurrentThreadId(), WM_USER, 0, 0);
    peek("known message", WM_USER, WM_USER, PM_REMOVE);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    MSG msg;
    DWORD posted;

    out = fopen("C:\\MSGPEEK.TXT", "w");
    if (!out)
        return 1;
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "MsgPeek";
    RegisterClass(&wc);
    hwnd = CreateWindow("MsgPeek", "msgpeek", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        10, 10, 200, 100, NULL, NULL, inst, NULL);
    /* No PeekMessage before this one: the queue is the window's. */
    state("start");
    move();
    Sleep(100);
    both("first WM_PAINT", WM_PAINT, WM_PAINT);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);

    known();
    move();
    posted = GetTickCount();
    PostThreadMessage(GetCurrentThreadId(), WM_USER + 1, 0, 0);
    fprintf(out, "posted at GetTickCount %lu\n", posted);
    move();
    Sleep(100);
    both("posted message", WM_USER + 1, WM_USER + 1);

    known();
    move();
    InvalidateRect(hwnd, NULL, TRUE);
    Sleep(100);
    both("WM_PAINT", WM_PAINT, WM_PAINT);

    known();
    SetTimer(hwnd, 1, 50, NULL);
    fprintf(out, "SetTimer at GetTickCount %lu\n", GetTickCount());
    Sleep(200);
    move();
    both("WM_TIMER", WM_TIMER, WM_TIMER);
    KillTimer(hwnd, 1);
    while (PeekMessage(&msg, NULL, WM_TIMER, WM_TIMER, PM_REMOVE))
        ;

    known();
    Sleep(100);
    move();
    PostMessage(hwnd, WM_PAINT, 0, 0);
    Sleep(100);
    move();
    both("posted WM_PAINT", WM_PAINT, WM_PAINT);

    known();
    Sleep(100);
    move();
    PostThreadMessage(GetCurrentThreadId(), WM_QUIT, 7, 0);
    Sleep(100);
    move();
    both("posted WM_QUIT", WM_QUIT, WM_QUIT);

    known();
    Sleep(100);
    move();
    PostMessage(hwnd, WM_QUIT, 8, 0);
    Sleep(100);
    move();
    both("PostMessage WM_QUIT", WM_QUIT, WM_QUIT);

    known();
    Sleep(100);
    move();
    PostThreadMessage(GetCurrentThreadId(), WM_PAINT, 0, 0);
    Sleep(100);
    move();
    both("PostThreadMessage WM_PAINT", WM_PAINT, WM_PAINT);

    known();
    move();
    PostQuitMessage(9);
    Sleep(100);
    move();
    both("WM_QUIT", WM_QUIT, WM_QUIT);

    /* Last: in a run with these before PostQuitMessage, its WM_QUIT
       didn't come after GetMessage had returned the posted one. */
    posted_get("posted message by GetMessage", WM_USER + 1, 1);
    posted_get("posted WM_PAINT by GetMessage", WM_PAINT, 0);
    posted_get("posted WM_QUIT by GetMessage", WM_QUIT, 1);

    DestroyWindow(hwnd);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
