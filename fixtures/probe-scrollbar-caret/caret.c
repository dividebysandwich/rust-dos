/* CARET.EXE: the caret of a scroll bar control that has the focus, while
   its thumb moves. After each step it logs GetCaretPos, and each picture
   of the control it sees in 1.3 seconds of blinking. Logs C:\CARET.LOG. */
#include <windows.h>

static HWND top, bar, other;
static HFILE out;
static int horizontal, answers;

static void say(const char *s)
{
    _lwrite(out, s, lstrlen(s));
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
    } while ((LONG)(end - GetTickCount()) > 0);
}

/* A letter a pixel: . face, w white, g dark grey, # black. */
static char letter(COLORREF c)
{
    return c == 0xC0C0C0 ? '.' : c == 0xFFFFFF ? 'w' : c == 0x808080 ? 'g' : c == 0 ? '#' : '?';
}

/* Down the middle of the control, past the arrows' triangles, and
   across it two pixels under the caret's top. */
static void pattern(char *s)
{
    HDC dc = GetDC(bar);
    RECT r;
    POINT p;
    int i, len;
    GetClientRect(bar, &r);
    GetCaretPos(&p);
    len = horizontal ? r.right : r.bottom;
    for (i = 0; i < len; ++i)
        *s++ = letter(horizontal ? GetPixel(dc, i, 4) : GetPixel(dc, 4, i));
    *s++ = ' ';
    for (i = 0; i < 16; ++i)
        *s++ = letter(horizontal ? GetPixel(dc, p.x + 2, i) : GetPixel(dc, i, p.y + 2));
    *s = 0;
    ReleaseDC(bar, dc);
}

static void look(const char *step)
{
    static char seen[6][300], now[300];
    char line[400];
    int n = 0, i, k;
    POINT p = {-1, -1};
    BOOL ok = GetCaretPos(&p);
    wsprintf(line, "%s: caret %d,%d (%d) pos %d focus %d\r\n", step, p.x, p.y, ok,
             GetScrollPos(bar, SB_CTL), GetFocus() == bar);
    say(line);
    for (k = 0; k < 13; ++k) {
        pump(100);
        pattern(now);
        for (i = 0; i < n && lstrcmp(seen[i], now); ++i)
            ;
        if (i == n && n < 6)
            lstrcpy(seen[n++], now);
    }
    /* The patterns in a fixed order, since the blink's phase isn't. */
    for (k = 0; k < n; ++k) {
        int best = -1;
        for (i = 0; i < n; ++i)
            if (seen[i][0] && (best < 0 || lstrcmp(seen[i], seen[best]) < 0))
                best = i;
        wsprintf(line, "  %s\r\n", seen[best]);
        say(line);
        seen[best][0] = 0;
    }
}

/* Whether the caret moves with the thumb at any moment of its blink. */
static void phases(void)
{
    char line[100];
    int k;
    POINT p;
    say("SetScrollPos 70 and 30 in turn, 90 ms further into the blink each time:");
    for (k = 0; k < 14; ++k) {
        pump(620);
        SetScrollPos(bar, SB_CTL, k & 1 ? 30 : 70, TRUE);
        GetCaretPos(&p);
        wsprintf(line, " %d", horizontal ? p.x : p.y);
        say(line);
    }
    say("\r\n");
}

/* The thumb with the caret on it: 16 by 16 pixels from the caret's
   place less 2. */
static void dump(void)
{
    char line[40];
    HDC dc = GetDC(bar);
    POINT p;
    int k, x, y;
    GetCaretPos(&p);
    for (k = 0; k < 20; ++k) {
        for (y = 0; y < 16; ++y)
            for (x = 0; x < 16; ++x)
                if (GetPixel(dc, p.x + x, p.y + y) == 0x808080 && x > 0 && x < 10 && y > 0 && y < 10) {
                    for (y = 0; y < 16; ++y) {
                        for (x = 0; x < 16; ++x)
                            line[x] = letter(GetPixel(dc, p.x - 2 + x, p.y - 2 + y));
                        lstrcpy(line + 16, "\r\n");
                        say(line);
                    }
                    ReleaseDC(bar, dc);
                    return;
                }
        pump(100);
    }
    say("no caret seen\r\n");
    ReleaseDC(bar, dc);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    if ((m == WM_VSCROLL || m == WM_HSCROLL) && LOWORD(a) >= SB_THUMBPOSITION) {
        char line[100];
        POINT p;
        GetCaretPos(&p);
        wsprintf(line, "  scroll code %d, position %d: caret %d,%d\r\n", LOWORD(a), (short)HIWORD(a), p.x, p.y);
        say(line);
    }
    if ((m == WM_VSCROLL || m == WM_HSCROLL) && (LOWORD(a) == SB_PAGEDOWN || LOWORD(a) == SB_LINEUP))
        SetScrollPos(bar, SB_CTL, GetScrollPos(bar, SB_CTL) + (LOWORD(a) == SB_PAGEDOWN ? 30 : -5), TRUE);
    if ((m == WM_VSCROLL || m == WM_HSCROLL) && LOWORD(a) == SB_THUMBTRACK && answers) {
        char line[100], seen[300];
        POINT p;
        SetScrollPos(bar, SB_CTL, (short)HIWORD(a), TRUE);
        GetCaretPos(&p);
        wsprintf(line, "    after SetScrollPos: caret %d,%d\r\n    ", p.x, p.y);
        say(line);
        pattern(seen);
        say(seen);
        say("\r\n");
    }
    return DefWindowProc(w, m, a, b);
}

static void click(int along)
{
    LPARAM at = horizontal ? MAKELPARAM(along, 8) : MAKELPARAM(8, along);
    PostMessage(bar, WM_LBUTTONDOWN, MK_LBUTTON, at);
    PostMessage(bar, WM_LBUTTONUP, 0, at);
    pump(50);
}

static void run(const char *name)
{
    SCROLLINFO si;
    bar = CreateWindow("SCROLLBAR", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | (horizontal ? SBS_HORZ : SBS_VERT),
                       10, 10, horizontal ? 200 : 16, horizontal ? 16 : 200, top, 0, GetModuleHandle(0), 0);
    SetScrollRange(bar, SB_CTL, 0, 100, TRUE);
    say(name);
    pump(100);
    look("no focus");
    SetFocus(bar);
    look("focus");
    dump();
    SetScrollPos(bar, SB_CTL, 50, TRUE);
    look("SetScrollPos 50, redraw");
    phases();
    SetScrollPos(bar, SB_CTL, 80, FALSE);
    look("SetScrollPos 80, no redraw");
    InvalidateRect(bar, 0, TRUE);
    UpdateWindow(bar);
    look("painted");
    SendMessage(bar, SBM_SETPOS, 20, TRUE);
    look("SBM_SETPOS 20, redraw");
    SetScrollRange(bar, SB_CTL, 0, 40, TRUE);
    look("SetScrollRange 0 to 40, redraw");
    si.cbSize = sizeof(si);
    si.fMask = SIF_PAGE;
    si.nPage = 20;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    look("SetScrollInfo page 20, redraw");
    si.nPage = 0;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    look("SetScrollInfo page 0, redraw");
    SetScrollRange(bar, SB_CTL, 0, 0, TRUE);
    look("SetScrollRange 0 to 0, redraw");
    SetScrollRange(bar, SB_CTL, 0, 100, TRUE);
    click(120);
    look("a click below the thumb");
    click(3);
    look("a click on the first arrow");
    SetScrollPos(bar, SB_CTL, 45, TRUE);
    say("a drag of the thumb by 40 pixels, and the button let go\r\n");
    {
        int k, at = 100;
        PostMessage(bar, WM_LBUTTONDOWN, MK_LBUTTON, horizontal ? MAKELPARAM(at - 8, 8) : MAKELPARAM(8, at - 8));
        for (k = 10; k <= 40; k += 10)
            PostMessage(bar, WM_MOUSEMOVE, MK_LBUTTON, horizontal ? MAKELPARAM(at - 8 + k, 8) : MAKELPARAM(8, at - 8 + k));
        PostMessage(bar, WM_LBUTTONUP, 0, horizontal ? MAKELPARAM(at + 32, 8) : MAKELPARAM(8, at + 32));
        pump(50);
    }
    look("after the drag");
    PostMessage(bar, WM_KEYDOWN, horizontal ? VK_LEFT : VK_UP, 1);
    PostMessage(bar, WM_KEYUP, horizontal ? VK_LEFT : VK_UP, 0xC0000001);
    pump(50);
    look("an arrow key");
    EnableWindow(bar, FALSE);
    look("disabled");
    EnableWindow(bar, TRUE);
    look("enabled");
    SetFocus(bar);
    MoveWindow(bar, 10, 10, horizontal ? 150 : 16, horizontal ? 16 : 150, TRUE);
    look("the focus again, and resized to 150");
    SetScrollPos(bar, SB_CTL, 60, TRUE);
    SetFocus(other);
    look("focus lost after SetScrollPos 60");
    SetScrollPos(bar, SB_CTL, 10, TRUE);
    look("SetScrollPos 10 without the focus");
    DestroyWindow(bar);
}

/* A control 20 pixels wide of the range 0 to 10, with a page of 5 as it
   gets the focus; its thumb dragged as the program follows it; and the
   thumb gone and back. */
static void wide(const char *name)
{
    SCROLLINFO si;
    int k, at = 40;
    si.cbSize = sizeof(si);
    say(name);
    bar = CreateWindow("SCROLLBAR", "", WS_CHILD | WS_VISIBLE | (horizontal ? SBS_HORZ : SBS_VERT),
                       10, 10, horizontal ? 200 : 20, horizontal ? 20 : 200, top, 0, GetModuleHandle(0), 0);
    si.fMask = SIF_PAGE | SIF_RANGE | SIF_POS;
    si.nMin = 0;
    si.nMax = 10;
    si.nPage = 5;
    si.nPos = 0;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    SetFocus(bar);
    look("focus with a page of 5");
    si.fMask = SIF_PAGE;
    si.nPage = 1;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    look("SetScrollInfo page 1, redraw");
    SetScrollPos(bar, SB_CTL, 4, TRUE);
    look("SetScrollPos 4, redraw");
    si.nPage = 0;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    SetScrollPos(bar, SB_CTL, 1, TRUE);
    SetFocus(other);
    SetFocus(bar);
    look("page 0, and the focus again");
    say("a drag that the program answers with SetScrollPos\r\n");
    answers = 1;
    PostMessage(bar, WM_LBUTTONDOWN, MK_LBUTTON, horizontal ? MAKELPARAM(at, 10) : MAKELPARAM(10, at));
    for (k = 5; k <= 40; k += 5)
        PostMessage(bar, WM_MOUSEMOVE, MK_LBUTTON, horizontal ? MAKELPARAM(at + k, 10) : MAKELPARAM(10, at + k));
    /* The control reads its messages itself until the button is up. */
    PostMessage(bar, WM_LBUTTONUP, 0, horizontal ? MAKELPARAM(at + 40, 10) : MAKELPARAM(10, at + 40));
    pump(50);
    answers = 0;
    look("after the drag");
    si.fMask = SIF_PAGE | SIF_DISABLENOSCROLL;
    si.nPage = 20;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    look("no thumb: page 20 with SIF_DISABLENOSCROLL");
    si.nPage = 0;
    SetScrollInfo(bar, SB_CTL, &si, TRUE);
    look("the thumb back");
    EnableScrollBar(bar, SB_CTL, ESB_DISABLE_LTUP);
    look("EnableScrollBar, the first arrow off");
    MoveWindow(bar, 10, 10, horizontal ? 30 : 20, horizontal ? 20 : 30, TRUE);
    look("resized to 30");
    SetFocus(other);
    SetFocus(bar);
    look("the focus again at 30");
    MoveWindow(bar, 10, 10, horizontal ? 200 : 20, horizontal ? 20 : 200, TRUE);
    look("resized to 200");
    SetScrollPos(bar, SB_CTL, 5, TRUE);
    look("SetScrollPos 5, redraw");
    DestroyWindow(bar);
}

static void state(const char *what)
{
    char line[120];
    wsprintf(line, "  %s: enabled %d, focus %d\r\n", what, IsWindowEnabled(bar), GetFocus() == bar);
    say(line);
}

/* What enables and disables the control. */
static void enabling(void)
{
    SCROLLINFO si;
    int back;
    si.cbSize = sizeof(si);
    say("a control enabled and disabled\r\n");
    for (back = 0; back < 4; ++back) {
        bar = CreateWindow("SCROLLBAR", "", WS_CHILD | WS_VISIBLE | SBS_VERT, 10, 10, 20, 200, top, 0, GetModuleHandle(0), 0);
        SetScrollRange(bar, SB_CTL, 0, 10, TRUE);
        SetFocus(bar);
        state("range 0 to 10");
        si.fMask = SIF_PAGE | SIF_DISABLENOSCROLL;
        si.nPage = 20;
        if (back == 3) {
            EnableScrollBar(bar, SB_CTL, ESB_DISABLE_BOTH);
            state("EnableScrollBar, both off");
        } else {
            SetScrollInfo(bar, SB_CTL, &si, TRUE);
            state("page 20 with SIF_DISABLENOSCROLL");
        }
        si.nPage = 1;
        if (back == 0) {
            SetScrollInfo(bar, SB_CTL, &si, TRUE);
            state("page 1 with SIF_DISABLENOSCROLL");
        } else if (back == 1) {
            si.fMask = SIF_PAGE;
            SetScrollInfo(bar, SB_CTL, &si, TRUE);
            state("page 1");
        } else {
            SetScrollRange(bar, SB_CTL, 0, 60, TRUE);
            state("range 0 to 60");
        }
        EnableScrollBar(bar, SB_CTL, ESB_DISABLE_LTUP);
        state("EnableScrollBar, the first arrow off");
        EnableWindow(bar, FALSE);
        state("EnableWindow(FALSE)");
        si.fMask = SIF_PAGE | SIF_DISABLENOSCROLL;
        si.nPage = 2;
        SetScrollInfo(bar, SB_CTL, &si, TRUE);
        state("page 2 with SIF_DISABLENOSCROLL");
        DestroyWindow(bar);
    }
}

/* CreateCaret's grey bitmap in a child at an odd place. */
static void grey(void)
{
    HWND w = CreateWindow("CaretProbe", "", WS_CHILD | WS_VISIBLE, 13, 10, 30, 30, top, 0, GetModuleHandle(0), 0);
    char line[40];
    HDC dc = GetDC(w);
    int k, x, y, n = 0;
    BOOL ok = CreateCaret(w, (HBITMAP)1, 6, 6);
    wsprintf(line, "CreateCaret(1) %d\r\n", ok);
    say(line);
    SetCaretPos(3, 4);
    ShowCaret(w);
    for (k = 0; k < 20 && !n; ++k) {
        for (y = 0; y < 12; ++y)
            for (x = 0; x < 12; ++x)
                n += GetPixel(dc, x, y) != 0xC0C0C0;
        if (!n)
            pump(100);
    }
    for (y = 0; n && y < 12; ++y) {
        for (x = 0; x < 12; ++x)
            line[x] = GetPixel(dc, x, y) == 0xC0C0C0 ? '.' : '#';
        lstrcpy(line + 12, "\r\n");
        say(line);
    }
    ReleaseDC(w, dc);
    DestroyWindow(w);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    WNDCLASS c = {0};
    c.lpfnWndProc = proc;
    c.hInstance = self;
    c.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    c.lpszClassName = "CaretProbe";
    RegisterClass(&c);
    out = _lcreat("C:\\CARET.LOG", 0);
    top = CreateWindow("CaretProbe", "Caret", WS_POPUP | WS_VISIBLE, 100, 100, 300, 300, 0, 0, self, 0);
    SetWindowPos(top, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    SetForegroundWindow(top);
    other = CreateWindow("BUTTON", "b", WS_CHILD | WS_VISIBLE, 250, 250, 20, 20, top, 0, self, 0);
    pump(20000);
    SetForegroundWindow(top);
    pump(300);
    run("a vertical control\r\n");
    horizontal = 1;
    run("a horizontal control\r\n");
    MoveWindow(top, 101, 100, 300, 300, TRUE);
    run("a horizontal control, its window a pixel to the right\r\n");
    grey();
    MoveWindow(top, 100, 100, 300, 300, TRUE);
    grey();
    wide("a horizontal control 20 pixels high\r\n");
    horizontal = 0;
    wide("a vertical control 20 pixels wide\r\n");
    enabling();
    say("done\r\n");
    _lclose(out);
    return 0;
}
