/* GetMessageTime and GetMessagePos in a Win16 program on Windows 98 SE,
   as msgpeek.c asks them for a Win32 program. It logs them before any
   message, then for its window's first WM_PAINT, a posted message, a
   WM_PAINT after InvalidateRect, a WM_TIMER that came due before the
   take, a WM_PAINT it posts with PostMessage, a WM_QUIT it posts with
   PostMessage and with PostAppMessage, and a WM_QUIT after
   PostQuitMessage: each after a message it posts itself and takes, then
   a move of the cursor and 110 ms (for the posted WM_PAINT and WM_QUIT,
   110 ms, a move, the post and another move and 110 ms), peeked
   at without removing it, then taken by PeekMessage, and the WM_PAINT
   and the WM_QUIT once more, taken by GetMessage, and a posted message,
   a posted WM_PAINT and a posted WM_QUIT taken by GetMessage. The log
   goes to C:\MSGTM16.TXT. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static HWND hwnd;
static int moves;

long FAR PASCAL __export wnd_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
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

/* Waits ms milliseconds of GetTickCount, without yielding. */
static void pause(DWORD ms)
{
    DWORD start = GetTickCount();

    while (GetTickCount() - start < ms)
        ;
}

static void state(const char *what)
{
    DWORD pos = GetMessagePos();

    fprintf(out, "%s: GetMessageTime %lu, GetMessagePos %d,%d, GetTickCount %lu\n",
            what, (DWORD)GetMessageTime(), (short)LOWORD(pos), (short)HIWORD(pos),
            GetTickCount());
}

/* Logs msg and the state after what, and dispatches it. */
static void logged(const char *what, MSG *msg)
{
    char line[128];

    sprintf(line, "%s: message %04X time %lu pt %d,%d", what, msg->message,
            msg->time, msg->pt.x, msg->pt.y);
    state(line);
    if (msg->message != WM_QUIT)
        DispatchMessage(msg);
}

/* Peeks at the next message from first to last with flags and logs
   it; a message it removes is dispatched. */
static void peek(const char *what, UINT first, UINT last, UINT flags)
{
    MSG msg;
    char line[128];

    if (!PeekMessage(&msg, NULL, first, last, flags)) {
        fprintf(out, "%s: none\n", what);
        return;
    }
    if (flags & PM_REMOVE) {
        logged(what, &msg);
        return;
    }
    sprintf(line, "%s: message %04X time %lu pt %d,%d", what, msg.message,
            msg.time, msg.pt.x, msg.pt.y);
    state(line);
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

static void get(const char *what, UINT first, UINT last)
{
    MSG msg;

    GetMessage(&msg, NULL, first, last);
    logged(what, &msg);
}

/* A posted message, taken at once: the known value. */
static void known(void)
{
    move();
    PostMessage(hwnd, WM_USER, 0, 0);
    peek("known message", WM_USER, WM_USER, PM_REMOVE);
}

/* Posts message to the window 110 ms after the known message, moves the
   cursor and waits 110 ms, then takes it by GetMessage. */
static void posted_get(const char *what, UINT message)
{
    known();
    pause(110);
    move();
    PostMessage(hwnd, message, 0, 0);
    move();
    pause(110);
    get(what, message, message);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    MSG msg;

    out = fopen("C:\\MSGTM16.TXT", "w");
    if (!out)
        return 1;
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "MsgTm16";
    RegisterClass(&wc);
    hwnd = CreateWindow("MsgTm16", "msgtm16", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        10, 10, 200, 100, NULL, NULL, inst, NULL);
    state("start");
    move();
    pause(110);
    both("first WM_PAINT", WM_PAINT, WM_PAINT);
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);

    known();
    move();
    fprintf(out, "posted at GetTickCount %lu\n", GetTickCount());
    PostMessage(hwnd, WM_USER + 1, 0, 0);
    move();
    pause(110);
    both("posted message", WM_USER + 1, WM_USER + 1);

    known();
    move();
    InvalidateRect(hwnd, NULL, TRUE);
    pause(110);
    both("WM_PAINT", WM_PAINT, WM_PAINT);

    known();
    move();
    InvalidateRect(hwnd, NULL, TRUE);
    pause(110);
    get("WM_PAINT by GetMessage", WM_PAINT, WM_PAINT);

    known();
    SetTimer(hwnd, 1, 55, NULL);
    fprintf(out, "SetTimer at GetTickCount %lu\n", GetTickCount());
    pause(220);
    move();
    both("WM_TIMER", WM_TIMER, WM_TIMER);
    KillTimer(hwnd, 1);
    while (PeekMessage(&msg, NULL, WM_TIMER, WM_TIMER, PM_REMOVE))
        ;

    known();
    pause(110);
    move();
    PostMessage(hwnd, WM_PAINT, 0, 0);
    move();
    pause(110);
    both("posted WM_PAINT", WM_PAINT, WM_PAINT);

    known();
    pause(110);
    move();
    PostMessage(hwnd, WM_QUIT, 7, 0);
    move();
    pause(110);
    both("posted WM_QUIT", WM_QUIT, WM_QUIT);

    known();
    pause(110);
    move();
    PostAppMessage(GetCurrentTask(), WM_QUIT, 8, 0);
    move();
    pause(110);
    both("PostAppMessage WM_QUIT", WM_QUIT, WM_QUIT);

    posted_get("posted message by GetMessage", WM_USER + 1);
    posted_get("posted WM_PAINT by GetMessage", WM_PAINT);
    posted_get("posted WM_QUIT by GetMessage", WM_QUIT);

    known();
    move();
    PostQuitMessage(9);
    pause(110);
    move();
    both("WM_QUIT", WM_QUIT, WM_QUIT);

    known();
    move();
    PostQuitMessage(9);
    pause(110);
    move();
    get("WM_QUIT by GetMessage", 0, 0);

    DestroyWindow(hwnd);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
