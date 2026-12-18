#define WIN32_LEAN_AND_MEAN
#include <windows.h>
static HWND subject;
static unsigned paints, marks;
static char text[1024];

static LRESULT CALLBACK wndproc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (w == subject && msg == WM_APP) {
        ++marks;
        return 0;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        if (w == subject) ++paints;
        BeginPaint(w, &ps);
        EndPaint(w, &ps);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static void trial(const char *name, HINSTANCE inst, HWND owner,
                  int x, int y, BOOL explicit_invalidate) {
    RECT r = {99, 99, 99, 99};
    char row[128];
    BOOL region, invalidated = FALSE, update;
    subject = CreateWindowExA(0, "Cctp3463Probe", name, WS_POPUP,
        x, y, 300, 300, owner, 0, inst, 0);
    if (!subject) return;
    paints = 0;
    marks = 0;
    PostMessageA(subject, WM_APP, 0, 0);
    ShowWindow(subject, SW_SHOWDEFAULT);
    RedrawWindow(subject, 0, 0, RDW_ERASENOW | RDW_NOCHILDREN);
    if (explicit_invalidate) invalidated = InvalidateRect(subject, 0, FALSE);
    region = GetUpdateRect(subject, &r, FALSE);
    update = UpdateWindow(subject);
    wsprintfA(row, "%s: dirty=%u [%ld,%ld,%ld,%ld] update=%u paint=%u post=%u inv=%u\r\n",
        name, region, r.left, r.top, r.right, r.bottom, update, paints,
        marks, invalidated);
    lstrcatA(text, row);
    DestroyWindow(subject);
    subject = NULL;
}

void entry(void) {
    HINSTANCE inst = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND owner;
    DWORD out;
    HANDLE log;
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = wndproc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = inst;
    wc.hIcon = NULL;
    wc.hCursor = NULL;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszMenuName = NULL;
    wc.lpszClassName = "Cctp3463Probe";
    if (!RegisterClassA(&wc)) ExitProcess(3);
    owner = CreateWindowExA(0, wc.lpszClassName, "owner",
        WS_POPUP | WS_SYSMENU, 0, 0, 640, 480, NULL, NULL, inst, NULL);
    if (!owner) ExitProcess(4);
    ShowWindow(owner, SW_SHOWDEFAULT);
    UpdateWindow(owner);
    trial("off-show", inst, owner, -400, -400, FALSE);
    trial("off-explicit", inst, owner, -400, -400, TRUE);
    trial("partial-show", inst, owner, -150, -150, FALSE);
    trial("on-show", inst, owner, 100, 100, FALSE);
    log = CreateFileA("C:\\PAINTPRB.TXT", GENERIC_WRITE, 0, NULL,
        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log != INVALID_HANDLE_VALUE) {
        WriteFile(log, text, lstrlenA(text), &out, NULL);
        CloseHandle(log);
    }
    MessageBoxA(owner, text, "Paint probe", MB_OK);
    ExitProcess(0);
}
