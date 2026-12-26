/* WBCAST.EXE: which windows a Win16 program's broadcasts reach on
 * Windows 98 SE. A Win32 program's broadcasts of a message from WM_USER
 * to 0xBFFF reach no window there (fixtures/probe-display-change-sent);
 * the launcher that Civilization II Multiplayer Gold's IVI_95NT.EXE
 * starts broadcasts WM_USER with 16-bit SendMessage.
 *
 * The program starts a second copy of itself, "C:\WBCAST.EXE recv",
 * and W32RECV.EXE (w32recv.c), a Win32 program, each of which makes a
 * top-level window and logs what it gets to a file of its own. It then
 * makes its own top-level window, broadcasts WM_USER+1 with
 * SendMessage, WM_USER+2 with PostMessage and a registered message with
 * SendMessage to HWND_BROADCAST (FFFFh), and logs which of them its
 * window gets. At the end it copies the other two logs into its own,
 * C:\WBCAST.TXT.
 */
#include <windows.h>
#include <string.h>

static HFILE out;
static UINT registered;
static LPSTR who = "own window";

static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    _lwrite(out, line, n);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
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
    if (!registered)
        registered = RegisterWindowMessage("WBCAST probe");
    if ((msg >= WM_USER && msg < 0xC000) || msg == registered) {
        put("  %s: %s w %04X l %08lX, InSendMessage %d\r\n", who,
            msg == registered ? (LPSTR)"registered" : (LPSTR)"WM_USER+n",
            wp, lp, InSendMessage() ? 1 : 0);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}

static HWND make_window(HINSTANCE inst, LPSTR title)
{
    WNDCLASS wc;
    HWND w;
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = title;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    RegisterClass(&wc);
    w = CreateWindow(title, title, WS_OVERLAPPEDWINDOW, 100, 100, 200, 100,
                     0, 0, inst, 0);
    ShowWindow(w, SW_SHOWNOACTIVATE);
    return w;
}

/* Copy the log `name` into this one. */
static void copy_log(LPSTR name)
{
    char buf[512];
    int n;
    HFILE f = _lopen(name, OF_READ);
    if (f == HFILE_ERROR) {
        put("%s: no log\r\n", name);
        return;
    }
    while ((n = _lread(f, buf, sizeof buf)) > 0)
        _lwrite(out, buf, n);
    _lclose(f);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HWND w;
    LRESULT r;
    if (cmd && lstrcmp(cmd, "recv") == 0) {
        /* The other Win16 task: log for 20 seconds, then end. */
        out = _lcreat("C:\\WBRECV16.TXT", 0);
        who = "other Win16 task's window";
        w = make_window(inst, "WBRecv16");
        pump(20000);
        _lclose(out);
        DestroyWindow(w);
        return 0;
    }
    out = _lcreat("C:\\WBCAST.TXT", 0);
    put("WinExec of the other Win16 task: %u\r\n",
        WinExec("C:\\WBCAST.EXE recv", SW_SHOWNOACTIVATE));
    put("WinExec of the Win32 program: %u\r\n",
        WinExec("C:\\W32RECV.EXE", SW_SHOWNOACTIVATE));
    w = make_window(inst, "WBcast");
    /* Until both windows are there, for at most 30 seconds. */
    {
        DWORD end = GetTickCount() + 30000;
        while ((!FindWindow("WBRecv16", 0) || !FindWindow("WBRecv32", 0))
               && GetTickCount() < end)
            pump(100);
        put("other task's window %s, Win32 program's window %s\r\n",
            FindWindow("WBRecv16", 0) ? (LPSTR)"there" : (LPSTR)"missing",
            FindWindow("WBRecv32", 0) ? (LPSTR)"there" : (LPSTR)"missing");
    }
    pump(500);
    registered = RegisterWindowMessage("WBCAST probe");

    r = SendMessage(HWND_BROADCAST, WM_USER + 1, 1, 0x11L);
    put("SendMessage(HWND_BROADCAST, WM_USER+1) returned %08lX\r\n", r);
    pump(500);
    r = PostMessage(HWND_BROADCAST, WM_USER + 2, 2, 0x22L);
    put("PostMessage(HWND_BROADCAST, WM_USER+2) returned %08lX\r\n", r);
    pump(500);
    r = SendMessage(HWND_BROADCAST, registered, 3, 0x33L);
    put("SendMessage(HWND_BROADCAST, registered) returned %08lX\r\n", r);
    /* Until the other two have ended and closed their logs. */
    {
        DWORD end = GetTickCount() + 40000;
        while ((FindWindow("WBRecv16", 0) || FindWindow("WBRecv32", 0))
               && GetTickCount() < end)
            pump(100);
    }
    pump(1000);
    copy_log("C:\\WBRECV16.TXT");
    copy_log("C:\\WBRECV32.TXT");
    put("done\r\n");
    _lclose(out);
    DestroyWindow(w);
    return 0;
}
