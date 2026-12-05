/* REDRPRB.EXE: what WM_SETREDRAW does to a control's WS_VISIBLE style on
   Windows 98 SE, and whether ShowWindow then shows and paints it (Yoda
   Stories' speech bubble, an EDIT control). Writes
   C:\YODAPRB\REDRPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static int visible(HWND h)
{
    return (GetWindowLongA(h, GWL_STYLE) & WS_VISIBLE) != 0;
}

static int invalid(HWND h)
{
    RECT r;
    return GetUpdateRect(h, &r, FALSE) != 0;
}

/* Let pending paints happen, so that what is invalid afterwards is new. */
static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static void test(HWND parent, const char *cls, DWORD style)
{
    HWND h = CreateWindowExA(0, cls, "Text", WS_CHILD | WS_VISIBLE | style, 10, 10,
                             120, 40, parent, (HMENU)1, GetModuleHandleA(0), 0);
    BOOL was;
    pump();
    put("%s: created visible %d\r\n", cls, visible(h));
    SendMessageA(h, WM_SETREDRAW, FALSE, 0);
    put("%s: SETREDRAW 0 on a visible one: visible %d\r\n", cls, visible(h));
    SendMessageA(h, WM_SETREDRAW, TRUE, 0);
    put("%s: SETREDRAW 1: visible %d invalid %d\r\n", cls, visible(h), invalid(h));
    pump();
    /* The game's order: hide, SETREDRAW 0, text, move, SETREDRAW 1, show. */
    was = ShowWindow(h, SW_HIDE);
    put("%s: ShowWindow(SW_HIDE) %d visible %d\r\n", cls, was, visible(h));
    SendMessageA(h, WM_SETREDRAW, FALSE, 0);
    SetWindowTextA(h, "Other text");
    MoveWindow(h, 20, 20, 130, 26, TRUE);
    SendMessageA(h, WM_SETREDRAW, TRUE, 0);
    put("%s: hidden, SETREDRAW 0, text, move, SETREDRAW 1: visible %d invalid %d\r\n",
        cls, visible(h), invalid(h));
    was = ShowWindow(h, SW_SHOW);
    put("%s: ShowWindow(SW_SHOW) %d visible %d invalid %d\r\n", cls, was, visible(h),
        invalid(h));
    pump();
    DestroyWindow(h);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND top;
    log = CreateFileA("C:\\YODAPRB\\REDRPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "RedrPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "RedrPrb", "Probe", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50,
                          300, 200, 0, 0, wc.hInstance, 0);
    pump();
    put("version %08X\r\n", GetVersion());
    test(top, "EDIT", ES_MULTILINE);
    test(top, "EDIT", 0);
    test(top, "STATIC", 0);
    test(top, "BUTTON", 0);
    test(top, "LISTBOX", 0);
    test(top, "RedrPrb", 0);
    if (LoadLibraryA("RICHED32.DLL"))
        test(top, "RICHEDIT", ES_MULTILINE);
    else
        put("RICHED32.DLL doesn't load\r\n");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
