/* WBCAST.EXE: which windows a Win16 program's broadcasts reach on
 * Windows 98 SE. A Win32 program's broadcasts of a message from WM_USER
 * to 0xBFFF reach no window there (fixtures/probe-display-change-sent);
 * the launcher that Civilization II Multiplayer Gold's IVI_95NT.EXE
 * starts broadcasts WM_USER with 16-bit SendMessage. The program makes
 * a top-level window, broadcasts WM_USER+1 with SendMessage, WM_USER+2
 * with PostMessage and a registered message with SendMessage to
 * HWND_BROADCAST (0xFFFF), and logs which of them the window gets.
 * Writes C:\WBCAST.TXT.
 */
#include <windows.h>
#include <string.h>

static HFILE out;
static UINT registered;

static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    _lwrite(out, line, n);
}

static void pump(void)
{
    DWORD end = GetTickCount() + 500;
    MSG m;
    while (GetTickCount() < end) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
    }
}

LRESULT CALLBACK proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if ((msg >= WM_USER && msg < 0xC000) || (registered && msg == registered)) {
        put("  window: %s w %04X l %08lX, InSendMessage %d\r\n",
            msg == registered ? (LPSTR)"registered" : (LPSTR)"WM_USER+n",
            wp, lp, InSendMessage() ? 1 : 0);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND w;
    LRESULT r;
    out = _lcreat("C:\\WBCAST.TXT", 0);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "WBcast";
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    RegisterClass(&wc);
    w = CreateWindow("WBcast", "WBCAST", WS_OVERLAPPEDWINDOW, 100, 100,
                     200, 100, 0, 0, inst, 0);
    ShowWindow(w, SW_SHOW);
    pump();
    registered = RegisterWindowMessage("WBCAST probe");

    r = SendMessage(HWND_BROADCAST, WM_USER + 1, 1, 0x11L);
    put("SendMessage(HWND_BROADCAST, WM_USER+1) returned %08lX\r\n", r);
    pump();
    r = PostMessage(HWND_BROADCAST, WM_USER + 2, 2, 0x22L);
    put("PostMessage(HWND_BROADCAST, WM_USER+2) returned %08lX\r\n", r);
    pump();
    r = SendMessage(HWND_BROADCAST, registered, 3, 0x33L);
    put("SendMessage(HWND_BROADCAST, registered) returned %08lX\r\n", r);
    pump();
    put("done\r\n");
    _lclose(out);
    DestroyWindow(w);
    return 0;
}
