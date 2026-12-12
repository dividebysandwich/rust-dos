/* GetMessageTime and GetMessagePos in a Win16 program on Windows 98 SE:
   whether a WM_PAINT or a WM_QUIT that GetMessage takes changes them,
   as uptime.c asks for a Win32 program. It posts itself a message,
   takes it, then takes a WM_PAINT and a WM_QUIT, moving the cursor
   before each, and logs each message's time and place beside
   GetTickCount, GetMessageTime and GetMessagePos to C:\MSGTM16.TXT. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static int moves;

long FAR PASCAL __export wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;

    if (msg == WM_PAINT) {
        BeginPaint(hwnd, &ps);
        EndPaint(hwnd, &ps);
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

/* Moves the cursor, takes the next message from first to last with
   GetMessage, logs it and dispatches it. */
static void take(const char *what, UINT first, UINT last)
{
    MSG msg;
    DWORD pos;

    moves++;
    SetCursorPos(100 + moves * 10, 200 + moves * 10);
    GetMessage(&msg, NULL, first, last);
    pos = GetMessagePos();
    fprintf(out, "%s time %lu, GetMessageTime %lu, GetTickCount %lu, pt %d,%d, GetMessagePos %d,%d\n",
            what, msg.time, (DWORD)GetMessageTime(), GetTickCount(),
            msg.pt.x, msg.pt.y, (short)LOWORD(pos), (short)HIWORD(pos));
    if (msg.message != WM_QUIT)
        DispatchMessage(&msg);
}

static void pause(DWORD ms)
{
    DWORD start = GetTickCount();

    while (GetTickCount() - start < ms)
        ;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND hwnd;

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
    take("first WM_PAINT", WM_PAINT, WM_PAINT);
    PostMessage(hwnd, WM_USER, 0, 0);
    take("posted message", WM_USER, WM_USER);
    pause(60);
    InvalidateRect(hwnd, NULL, TRUE);
    take("WM_PAINT", WM_PAINT, WM_PAINT);
    PostMessage(hwnd, WM_USER, 0, 0);
    take("posted message", WM_USER, WM_USER);
    pause(60);
    PostQuitMessage(0);
    take("WM_QUIT", 0, 0);
    DestroyWindow(hwnd);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
