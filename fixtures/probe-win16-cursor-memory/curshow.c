/* When does the pointer on the screen show what is written into its memory?
   A Win16 program with a gray window and a pointer that is a black square.
   It writes a white square into the pointer's memory, and does what the
   digit at the end of its own name says (CURSHOW1.EXE): 1 nothing more, 2 GlobalUnlock, 3 GlobalUnlock and
   SetCursor of the same handle, 4 SetCursor of it while it is locked. It
   writes C:\PRB\CURSHOW.TXT, and stays for a picture of the screen. The
   mouse doesn't move. */
#include <string.h>
#include <windows.h>

#define LOG "C:\\PRB\\CURSHOW.TXT"

LRESULT CALLBACK __export show_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_SETCURSOR) return TRUE;
    return DefWindowProc(w, msg, wp, lp);
}

static void run(DWORD ms) {
    MSG msg;
    DWORD start = GetTickCount();
    while (GetTickCount() - start < ms)
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static BYTE and[128], xor[128];
    static char line[80], path[140];
    WNDCLASS wc;
    HCURSOR h;
    BYTE FAR *p;
    HFILE f;
    int i, how;
    GetModuleFileName(inst, path, sizeof path);
    how = path[lstrlen(path) - 5] - '0';
    _fmemset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = show_proc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(LTGRAY_BRUSH);
    wc.lpszClassName = "CurShow";
    RegisterClass(&wc);
    ShowWindow(CreateWindow("CurShow", "CurShow", WS_POPUP, 0, 0, 640, 480, NULL, NULL, inst, NULL), SW_SHOW);
    SetCursorPos(300, 200);
    run(1000);
    h = CreateCursor(inst, 0, 0, 32, 32, and, xor);
    SetCursor(h);
    run(2000);
    p = (BYTE FAR *)GlobalLock(h);
    if (p)
        for (i = 0; i < 128; i++) p[12 + 128 + i] = 0xFF;
    if (how == 2 || how == 3) GlobalUnlock(h);
    if (how == 3 || how == 4) SetCursor(h);
    wsprintf(line, "how %d, the memory %s\r\ndone\r\n", how, (LPSTR)(p ? "written" : "missing"));
    f = _lcreat(LOG, 0);
    _lwrite(f, line, lstrlen(line));
    _lclose(f);
    run(120000);
    return 0;
}
