/* When does the pointer on the screen show what is written into its memory?
   A Win16 program with a gray window and a pointer that is a black square.
   It writes a white square into the pointer's memory, and does what the
   digit at the end of its own name says (CURSHOW1.EXE): 1 nothing more, 2 GlobalUnlock, 3 GlobalUnlock and
   SetCursor of the same handle, 4 SetCursor of it while it is locked,
   5 all of it between ShowCursor(FALSE) and ShowCursor(TRUE), 6 GlobalUnlock
   and then both of these, 7 GlobalUnlock, SetCursor(NULL) and SetCursor of
   the handle, 8 GlobalUnlock and SetCursorPos somewhere else, 9 GlobalUnlock,
   SetCursor of the arrow and SetCursor of the handle. It writes
   C:\PRB\CURSHOW.TXT, and stays for a picture of the screen. The mouse
   doesn't move, but in 8. */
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
    if (how == 5) ShowCursor(FALSE);
    p = (BYTE FAR *)GlobalLock(h);
    if (p)
        for (i = 0; i < 128; i++) p[12 + 128 + i] = 0xFF;
    if (how != 1 && how != 4) GlobalUnlock(h);
    if (how == 6) ShowCursor(FALSE);
    if (how == 5 || how == 6) ShowCursor(TRUE);
    if (how == 7) SetCursor(NULL);
    if (how == 9) SetCursor(LoadCursor(NULL, IDC_ARROW));
    if (how == 7 || how == 9) SetCursor(h);
    if (how == 8) SetCursorPos(400, 300);
    if (how == 3 || how == 4) SetCursor(h);
    wsprintf(line, "how %d, the memory %s\r\ndone\r\n", how, (LPSTR)(p ? "written" : "missing"));
    f = _lcreat(LOG, 0);
    _lwrite(f, line, lstrlen(line));
    _lclose(f);
    run(120000);
    return 0;
}
