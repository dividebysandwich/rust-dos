/* SBPROBE: how COMCTL32's status bar sizes itself and its parts, with
 * and without a frame of its own (WS_DLGFRAME, WS_BORDER), for issue
 * 2955. For each style it creates a bar with CreateStatusWindowA in a
 * 640x480 window, sets six parts, moves it as Chaos Gate's Mission
 * Builder does (MoveWindow to 0,414 633x21, which the bar's WM_SIZE
 * undoes), and writes:
 *
 * - the bar's window rectangle in its parent's client area, and its
 *   client rectangle;
 * - SB_GETBORDERS and SB_GETRECT of part 0 and of the last part;
 * - the rows of the bar's window, from its top, in which part 0 has
 *   pixels of COLOR_BTNTEXT once "Ready" is drawn, which show where the
 *   text is and whether it is cut;
 * - whether SB_SETTEXTA of the text part 0 already has leaves the bar
 *   with an update region (GetUpdateRect after UpdateWindow).
 *
 * It also writes the system metrics the sizes could come from, and the
 * bar's font's TEXTMETRIC. The results go to SBPROBE.TXT beside the
 * program.
 *
 * win98-statusbar-frame.txt has what it wrote on Windows 98 SE
 * (4.10.2222 A, COMCTL32 as the system has it), booted in rust-dos, read
 * from Notepad in the machine: the lines that end in "..." went past
 * the window's right edge. The update-region lines say nothing, since
 * SB_SETTEXTA repaints at once. The first bar's text-row counts are
 * larger than the others' and aren't explained; the last bar, the same
 * frame without the grip, has its text in the plain bars' rows of the
 * client area (6 to 16), 3 rows lower in its window.
 *
 * Built with MSVC (x86): cl /O1 /GS- /c win98-statusbar-frame.c, then
 * link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS
 * win98-statusbar-frame.obj kernel32.lib user32.lib gdi32.lib
 * comctl32.lib /OUT:SBPROBE.EXE, with the PE header's operating system
 * and subsystem versions set to 4.0 afterwards, as Windows 98 refuses
 * the 6.0 the linker writes. */
#include <windows.h>
#include <commctrl.h>

#pragma function(memset)
void *memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

#pragma function(memcpy)
void *memcpy(void *d, const void *s, size_t n)
{
    unsigned char *p = d;
    const unsigned char *q = s;
    while (n--)
        *p++ = *q++;
    return d;
}

static HANDLE out;
static char obuf[16384];
static int olen;

static void say(const char *fmt, ...)
{
    char buf[1100];
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    buf[n++] = '\r';
    buf[n++] = '\n';
    if (olen + n <= (int)sizeof obuf) {
        CopyMemory(obuf + olen, buf, n);
        olen += n;
    }
}

static LRESULT CALLBACK frame_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static void rect_line(const char *tag, RECT *r)
{
    say("  %s %d,%d - %d,%d (%dx%d)", tag, r->left, r->top, r->right, r->bottom,
        r->right - r->left, r->bottom - r->top);
}

/* The rows of the bar's window in which part 0 (its window
 * coordinates, `p`) has a pixel of the text's colour. */
static void text_rows(HWND bar, RECT *p)
{
    HDC dc = GetWindowDC(bar);
    COLORREF text = GetSysColor(COLOR_BTNTEXT);
    RECT w;
    char line[400];
    int y, x, n = 0, first = -1, last = -1;
    GetWindowRect(bar, &w);
    line[0] = 0;
    for (y = 0; y < w.bottom - w.top && y < 60; y++) {
        int count = 0;
        for (x = p->left; x < p->right && x < 200; x++)
            if (GetPixel(dc, x, y) == text)
                count++;
        if (count) {
            if (first < 0)
                first = y;
            last = y;
            n += wsprintfA(line + n, " %d:%d", y, count);
            if (n > 360)
                break;
        }
    }
    ReleaseDC(bar, dc);
    say("  text rows %d to %d:%s", first, last, line);
}

static void probe(HWND frame, const char *tag, DWORD style)
{
    static const int ends[6] = { 200, 300, 400, 480, 560, -1 };
    HWND bar;
    RECT r, c, p0, pl;
    POINT o;
    int borders[3];
    HDC dc;
    HFONT f;
    TEXTMETRICA t;
    say("%s: style %08lX", tag, style);
    bar = CreateStatusWindowA(style, "Ready", frame, 1);
    if (!bar) {
        say("  CreateStatusWindowA failed, error %lu", GetLastError());
        return;
    }
    say("  style after %08lX ex %08lX", GetWindowLongA(bar, GWL_STYLE),
        GetWindowLongA(bar, GWL_EXSTYLE));
    SendMessageA(bar, SB_SETPARTS, 6, (LPARAM)ends);
    MoveWindow(bar, 0, 414, 633, 21, TRUE);
    SendMessageA(bar, SB_SETTEXTA, 0, (LPARAM)"Ready");
    UpdateWindow(bar);
    pump();
    GetWindowRect(bar, &r);
    o.x = o.y = 0;
    ClientToScreen(frame, &o);
    OffsetRect(&r, -o.x, -o.y);
    rect_line("window", &r);
    GetClientRect(bar, &c);
    rect_line("client", &c);
    o.x = o.y = 0;
    ClientToScreen(bar, &o);
    GetWindowRect(bar, &r);
    say("  client origin in window %d,%d", o.x - r.left, o.y - r.top);
    SendMessageA(bar, SB_GETBORDERS, 0, (LPARAM)borders);
    say("  borders %d %d %d", borders[0], borders[1], borders[2]);
    SendMessageA(bar, SB_GETRECT, 0, (LPARAM)&p0);
    rect_line("part 0", &p0);
    SendMessageA(bar, SB_GETRECT, 5, (LPARAM)&pl);
    rect_line("part 5", &pl);
    dc = GetDC(bar);
    f = (HFONT)SendMessageA(bar, WM_GETFONT, 0, 0);
    if (f)
        SelectObject(dc, f);
    GetTextMetricsA(dc, &t);
    say("  font %08lX h %d asc %d desc %d il %d el %d", (DWORD)f, t.tmHeight,
        t.tmAscent, t.tmDescent, t.tmInternalLeading, t.tmExternalLeading);
    ReleaseDC(bar, dc);
    /* Part 0 in the window's coordinates. */
    OffsetRect(&p0, o.x - r.left, o.y - r.top);
    text_rows(bar, &p0);
    SendMessageA(bar, SB_SETTEXTA, 0, (LPARAM)"Ready");
    say("  same text again: update region %d", GetUpdateRect(bar, NULL, FALSE));
    UpdateWindow(bar);
    SendMessageA(bar, SB_SETTEXTA, 0, (LPARAM)"Ready!");
    say("  other text: update region %d", GetUpdateRect(bar, NULL, FALSE));
    DestroyWindow(bar);
    pump();
}

void start(void)
{
    char path[MAX_PATH], *p;
    WNDCLASSA wc;
    HWND frame;
    OSVERSIONINFOA v;
    DWORD n;
    n = GetModuleFileNameA(NULL, path, MAX_PATH);
    for (p = path + n; p > path && p[-1] != '\\'; p--)
        ;
    lstrcpyA(p, "SBPROBE.TXT");
    InitCommonControls();
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu.%lu %s", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, v.szCSDVersion);
    say("metrics cyborder %d cxborder %d cydlgframe %d cxdlgframe %d cysize %d "
        "cyedge %d cycaption %d",
        GetSystemMetrics(SM_CYBORDER), GetSystemMetrics(SM_CXBORDER),
        GetSystemMetrics(SM_CYDLGFRAME), GetSystemMetrics(SM_CXDLGFRAME),
        GetSystemMetrics(SM_CYSIZE), GetSystemMetrics(SM_CYEDGE),
        GetSystemMetrics(SM_CYCAPTION));
    ZeroMemory(&wc, sizeof wc);
    wc.lpfnWndProc = frame_proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = (HBRUSH)(COLOR_APPWORKSPACE + 1);
    wc.hCursor = LoadCursorA(NULL, IDC_ARROW);
    wc.lpszClassName = "sbprobe_frame";
    RegisterClassA(&wc);
    frame = CreateWindowA("sbprobe_frame", "SBPROBE", WS_POPUP | WS_VISIBLE, 0, 0, 640,
                          480, NULL, NULL, wc.hInstance, NULL);
    UpdateWindow(frame);
    pump();
    /* Chaos Gate's Mission Builder's style first. */
    probe(frame, "dlgframe grip", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_DLGFRAME |
                                      CCS_BOTTOM | SBARS_SIZEGRIP);
    probe(frame, "plain grip", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | CCS_BOTTOM |
                                   SBARS_SIZEGRIP);
    probe(frame, "plain", WS_CHILD | WS_VISIBLE | CCS_BOTTOM);
    probe(frame, "border grip", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_BORDER |
                                    CCS_BOTTOM | SBARS_SIZEGRIP);
    probe(frame, "dlgframe", WS_CHILD | WS_VISIBLE | WS_DLGFRAME | CCS_BOTTOM);
    DestroyWindow(frame);
    out = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(out, obuf, olen, &n, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
