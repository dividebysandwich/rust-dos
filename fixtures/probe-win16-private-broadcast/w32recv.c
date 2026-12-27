/* W32RECV.EXE: the Win32 program of WBCAST.EXE's probe (wbcast.c). It
 * makes a top-level window, logs the messages from WM_USER to 0xBFFF
 * and WBCAST's registered message that it gets in the next 20 seconds
 * to C:\WBRECV32.TXT, and ends.
 */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static UINT registered;

static LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if ((msg >= WM_USER && msg < 0xC000) || (registered && msg == registered)) {
        fprintf(out, "  Win32 program's window: %s w %04X l %08lX, InSendMessage %d\r\n",
                msg == registered ? "registered" : "WM_USER+n", (unsigned)wp,
                (unsigned long)lp, InSendMessage() ? 1 : 0);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc;
    HWND w;
    DWORD end;
    MSG m;
    out = fopen("C:\\WBRECV32.TXT", "wb");
    setvbuf(out, NULL, _IONBF, 0);
    registered = RegisterWindowMessageA("WBCAST probe");
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "WBRecv32";
    wc.hbrBackground = (HBRUSH)GetStockObject(WHITE_BRUSH);
    RegisterClassA(&wc);
    w = CreateWindowA("WBRecv32", "WBRecv32", WS_OVERLAPPEDWINDOW, 300, 100, 200,
                      100, 0, 0, inst, 0);
    ShowWindow(w, SW_SHOWNOACTIVATE);
    end = GetTickCount() + 20000;
    while (GetTickCount() < end) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    }
    fclose(out);
    DestroyWindow(w);
    return 0;
}
