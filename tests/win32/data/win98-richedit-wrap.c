/* WRAPPRB.EXE: whether a RICHEDIT control (Rich Edit 1.0, RICHED32.DLL)
   wraps its lines, for the styles Outpost 2 gives its mission briefing
   (WS_HSCROLL without ES_AUTOHSCROLL) and the styles around them. For
   each style it makes a 230-pixel-wide control, puts in one long line
   with WM_SETTEXT and logs EM_GETLINECOUNT and the control's style as
   GetWindowLong gives it. Writes C:\WRAPPRB\WRAPPRB.TXT. Built without
   the C runtime (win98-richedit-wrap.sh). */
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

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static const char text[] =
    "A volcanic eruption is imminent and the colony must be evacuated "
    "before the lava reaches the base, so load the transports now.";

static const struct {
    const char *name;
    DWORD style;
} styles[] = {
    /* Outpost 2's briefing: WS_CHILD, WS_VISIBLE, WS_VSCROLL, WS_HSCROLL,
       ES_MULTILINE, ES_READONLY, ES_SAVESEL, ES_SUNKEN. */
    {"outpost2", 0x5030C804},
    {"no-hscroll", 0x5020C804},
    {"hscroll+autohscroll", 0x5030C884},
    {"autohscroll", 0x5020C884},
    {"plain-multiline", 0x50000004},
    {"hscroll-only", 0x50100004},
};

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

void start(void)
{
    WNDCLASSA wc = {0};
    HWND top;
    HMODULE dll;
    int i;
    CreateDirectoryA("C:\\WRAPPRB", 0);
    log = CreateFileA("C:\\WRAPPRB\\WRAPPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    dll = LoadLibraryA("RICHED32.DLL");
    put("RICHED32.DLL %08X\r\n", (DWORD)dll);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "WrapPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "WrapPrb", "wrapprb", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0,
                          600, 400, 0, 0, wc.hInstance, 0);
    pump();
    for (i = 0; i < (int)(sizeof styles / sizeof styles[0]); i++) {
        HWND e = CreateWindowExA(WS_EX_CLIENTEDGE, "RICHEDIT", "", styles[i].style, 10, 10,
                                 230, 120, top, (HMENU)(100 + i), wc.hInstance, 0);
        int lines;
        RECT r;
        pump();
        SendMessageA(e, WM_SETTEXT, 0, (LPARAM)text);
        pump();
        lines = (int)SendMessageA(e, EM_GETLINECOUNT, 0, 0);
        GetClientRect(e, &r);
        put("%s: asked %08X style %08X client %d lines %d\r\n", styles[i].name,
            styles[i].style, (DWORD)GetWindowLongA(e, GWL_STYLE), (int)r.right, lines);
        DestroyWindow(e);
        pump();
    }
    put("done\r\n");
    CloseHandle(log);
    DestroyWindow(top);
    ExitProcess(0);
}
