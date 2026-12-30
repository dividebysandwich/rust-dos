/* BTNTEXT.EXE: what each kind of button draws, and asks its parent, when
   its text is set. For each style it makes a button in a window of its
   own, paints the button's client area green, sets the text, and logs
   the messages that the button and its parent got meanwhile and which
   part of the client area isn't green any more: red is the brush that the
   parent gives for WM_CTLCOLORSTATIC, blue the one for WM_CTLCOLORBTN.
   Then it does the same for the WM_PAINT that may follow, and for the one
   after the button's client area is painted green again and invalidated.
   "label" is the box around the pixels of the label's color inside.
   Last it gives the button the focus and sets the text again. "other" is
   the box around the pixels that are no brush's, and "rows" has the red
   pixels of each row, as y=first-last:count. The log is
   C:\PRB\BTNTEXT.TXT (or LOG), and ends with "done". Built without the C
   runtime (build.sh). */
#include <windows.h>

#ifndef LOG
#define LOG "BTNTEXT.TXT"
#endif

#define CW 90
#define CH 26
#define GREEN RGB(0, 255, 0)
#define RED RGB(255, 0, 0)
#define BLUE RGB(0, 0, 255)

static HANDLE log_file;
static HBRUSH red, blue, green;
static HWND button;
static WNDPROC button_proc;
static int from = 3; /* the first column that the label can be in */
static BOOL logging;
static char messages[1024], rows[1024];

static void put(const char *fmt, ...)
{
    char s[1200];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(s, fmt, ap);
    va_end(ap);
    WriteFile(log_file, s, n, &n, 0);
}

static void note(const char *who, UINT msg)
{
    char s[40];
    if (!logging || lstrlenA(messages) > 960)
        return;
    wsprintfA(s, " %s%04X", who, msg);
    lstrcatA(messages, s);
}

static LRESULT CALLBACK sub(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note("b", m);
    return CallWindowProcA(button_proc, w, m, wp, lp);
}

static LRESULT CALLBACK parent(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_CTLCOLORSTATIC || m == WM_CTLCOLORBTN) {
        note("p", m);
        SetBkMode((HDC)wp, TRANSPARENT);
        return (LRESULT)(m == WM_CTLCOLORBTN ? blue : red);
    }
    if (m == WM_DRAWITEM) {
        char s[40];
        const DRAWITEMSTRUCT *d = (const DRAWITEMSTRUCT *)lp;
        note("p", m);
        wsprintfA(s, "(action %u)", d->itemAction);
        if (logging)
            lstrcatA(messages, s);
        return TRUE;
    }
    if (m == WM_COMMAND)
        note("p", m);
    if (m == WM_ERASEBKGND)
        return 1;
    return DefWindowProcA(w, m, wp, lp);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

/* What isn't green: the box around it, and the pixels of each color. */
static void look(const char *when)
{
    HDC dc = GetDC(button);
    int x, y, x0 = 999, x1 = -1, y0 = 999, y1 = -1, r = 0, b = 0, other = 0;
    int left = 999, top = 999, right = -1, bottom = -1;
    RECT text = { 999, 999, -1, -1 };
    for (y = 0; y < CH; y++)
        for (x = 0; x < CW; x++) {
            COLORREF c = GetPixel(dc, x, y);
            if (c == GREEN)
                continue;
            if (c == GetSysColor(COLOR_BTNTEXT) && x >= from && x < CW - 3
                && y >= 3 && y < CH - 3) {
                if (x < text.left) text.left = x;
                if (x > text.right) text.right = x;
                if (y < text.top) text.top = y;
                if (y > text.bottom) text.bottom = y;
            }
            r += c == RED;
            b += c == BLUE;
            if (c != RED && c != BLUE) {
                other++;
                if (x < left) left = x;
                if (x > right) right = x;
                if (y < top) top = y;
                if (y > bottom) bottom = y;
            }
            if (x < x0) x0 = x;
            if (x > x1) x1 = x;
            if (y < y0) y0 = y;
            if (y > y1) y1 = y;
        }
    rows[0] = 0;
    for (y = 0; y < CH; y++) {
        int first = -1, last = 0, n = 0;
        for (x = 0; x < CW; x++)
            if (GetPixel(dc, x, y) == RED) {
                if (first < 0)
                    first = x;
                last = x;
                n++;
            }
        if (n)
            wsprintfA(rows + lstrlenA(rows), " %d=%d-%d:%d", y, first, last, n);
    }
    ReleaseDC(button, dc);
    logging = FALSE;
    if (x1 < 0)
        put("  %s: nothing drawn;%s\r\n", when, messages);
    else
        put("  %s: %d,%d to %d,%d, red %d blue %d other %d;%s\r\n", when, x0, y0,
            x1, y1, r, b, other, messages);
    if (text.right >= 0)
        put("    label %ld,%ld to %ld,%ld\r\n", text.left, text.top, text.right,
            text.bottom);
    if (x1 >= 0 && r)
        put("    other %d,%d to %d,%d, rows%s\r\n", left, top, right, bottom, rows);
    messages[0] = 0;
}

/* A group box with a label longer than itself: which of its parent's
   pixels change right of it, painted green like the rest before, when the
   label is set to a short one. */
static void long_label(HINSTANCE inst)
{
    HWND p = CreateWindowExA(WS_EX_TOPMOST, "BtnTextParent", "", WS_POPUP | WS_VISIBLE,
                             20, 20, 300, 80, 0, 0, inst, 0);
    RECT all = { 0, 0, 300, 80 };
    HDC dc;
    int stage, x, y;
    button = CreateWindowExA(0, "BUTTON", "A label that is longer than its box",
                             WS_CHILD | WS_VISIBLE | BS_GROUPBOX, 10, 10, CW, CH, p,
                             (HMENU)7, inst, 0);
    UpdateWindow(p);
    pump();
    dc = GetDC(p);
    FillRect(dc, &all, green);
    for (stage = 0; stage < 2; stage++) {
        int beside = 0, inside = 0, brush = 0, other = 0;
        RECT o = { 999, 999, -1, -1 };
        if (stage)
            pump();
        else
            SetWindowTextA(button, "New");
        for (y = 0; y < 80; y++)
            for (x = 0; x < 300; x++)
                if (GetPixel(dc, x, y) != GREEN) {
                    if (x >= 10 && x < 10 + CW && y >= 10 && y < 10 + CH)
                        inside++;
                    else {
                        beside++;
                        brush += GetPixel(dc, x, y) == RED;
                        other += GetPixel(dc, x, y) == BLUE;
                        if (x < o.left) o.left = x;
                        if (x > o.right) o.right = x;
                        if (y < o.top) o.top = y;
                        if (y > o.bottom) o.bottom = y;
                    }
                }
        put("groupbox with a long label, %s: %d pixels in it, %d outside",
            stage ? "paint" : "set", inside, beside);
        put(" (%d red, %d blue), %d,%d to %d,%d\r\n", brush, other, o.left, o.top, o.right, o.bottom);
    }
    ReleaseDC(p, dc);
    DestroyWindow(p);
    pump();
}

static void test(HINSTANCE inst, const char *name, DWORD style, DWORD ex,
                 BOOL show, const char *old, const char *text)
{
    HWND p = CreateWindowExA(WS_EX_TOPMOST, "BtnTextParent", "", WS_POPUP | WS_VISIBLE,
                             20, 20, 200, 80, 0, 0, inst, 0);
    HDC dc;
    RECT all = { 0, 0, CW, CH };
    MSG m;
    button = CreateWindowExA(ex, "BUTTON", old, WS_CHILD | (show ? WS_VISIBLE : 0) | style,
                             10, 10, CW, CH, p, (HMENU)7, inst, 0);
    UpdateWindow(p);
    pump();
    button_proc = (WNDPROC)SetWindowLongA(button, GWL_WNDPROC, (LONG)sub);
    dc = GetDC(show ? button : p);
    if (!show)
        SetViewportOrgEx(dc, 10, 10, 0);
    FillRect(dc, &all, green);
    ReleaseDC(show ? button : p, dc);
    put("%s, \"%s\" to \"%s\"\r\n", name, old, text);
    logging = TRUE;
    SetWindowTextA(button, text);
    look("set");
    logging = TRUE;
    while (PeekMessageA(&m, 0, WM_PAINT, WM_PAINT, PM_REMOVE))
        DispatchMessageA(&m);
    look("paint");
    dc = GetDC(show ? button : p);
    if (!show)
        SetViewportOrgEx(dc, 10, 10, 0);
    FillRect(dc, &all, green);
    ReleaseDC(show ? button : p, dc);
    logging = TRUE;
    InvalidateRect(button, 0, TRUE);
    UpdateWindow(button);
    look("repaint");
    logging = TRUE;
    SetFocus(button);
    look("focus");
    logging = TRUE;
    SetWindowTextA(button, "Newer");
    look("set");
    put("  style %08lX\r\n", GetWindowLongA(button, GWL_STYLE));
    DestroyWindow(p);
    pump();
}

void start(void)
{
    static const char *names[] = {
        "pushbutton", "defpushbutton", "checkbox", "autocheckbox",
        "radiobutton", "3state", "auto3state", "groupbox", "userbutton",
        "autoradiobutton", "pushbox", "ownerdraw",
    };
    HINSTANCE inst = GetModuleHandleA(0);
    WNDCLASSA c;
    volatile char *z = (volatile char *)&c;
    char s[60];
    int i;
    for (i = 0; i < (int)sizeof c; i++)
        z[i] = 0;
    log_file = CreateFileA("C:\\PRB\\" LOG, GENERIC_WRITE,
                           FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    red = CreateSolidBrush(RED);
    blue = CreateSolidBrush(BLUE);
    green = CreateSolidBrush(GREEN);
    c.lpfnWndProc = parent;
    c.hInstance = inst;
    c.lpszClassName = "BtnTextParent";
    RegisterClassA(&c);
    for (i = 0; i < 12; i++) {
        test(inst, names[i], i, 0, TRUE, "Old label", "New");
        test(inst, names[i], i, 0, TRUE, "", "New");
        test(inst, names[i], i, 0, TRUE, "Old label", "");
    }
    for (i = 2; i < 10; i += i == 4 ? 5 : 1) {
        wsprintfA(s, "%s pushlike", names[i]);
        test(inst, s, i | BS_PUSHLIKE, 0, TRUE, "Old label", "New");
    }
    for (i = 0; i < 12; i++) {
        static const char *places[] = { "left", "right", "center", "top", "bottom", "multiline" };
        static const DWORD bits[] = { BS_LEFT, BS_RIGHT, BS_CENTER, BS_TOP, BS_BOTTOM, BS_MULTILINE };
        wsprintfA(s, "%s %s", i < 6 ? "pushbutton" : "checkbox", places[i % 6]);
        from = i < 6 ? 3 : 14;
        test(inst, s, (i < 6 ? BS_PUSHBUTTON : BS_CHECKBOX) | bits[i % 6], 0, TRUE, "Old label", "New");
    }
    from = 14;
    test(inst, "radiobutton lefttext", BS_RADIOBUTTON | BS_LEFTTEXT, 0, TRUE, "Old label", "New");
    from = 3;
    test(inst, "ownerdraw transparent", BS_OWNERDRAW, WS_EX_TRANSPARENT, TRUE, "Old label", "New");
    test(inst, "ownerdraw disabled", BS_OWNERDRAW | WS_DISABLED, 0, TRUE, "Old label", "New");
    test(inst, "checkbox disabled", BS_CHECKBOX | WS_DISABLED, 0, TRUE, "Old label", "New");
    test(inst, "checkbox centered", BS_CHECKBOX | BS_CENTER, 0, TRUE, "Old label", "New");
    test(inst, "checkbox hidden", BS_CHECKBOX, 0, FALSE, "Old label", "New");
    test(inst, "ownerdraw hidden", BS_OWNERDRAW, 0, FALSE, "Old label", "New");
    test(inst, "groupbox hidden", BS_GROUPBOX, 0, FALSE, "Old label", "New");
    test(inst, "groupbox disabled", BS_GROUPBOX | WS_DISABLED, 0, TRUE, "Old label", "New");
    test(inst, "groupbox right", BS_GROUPBOX | BS_RIGHT, 0, TRUE, "Old label", "New");
    test(inst, "groupbox centered", BS_GROUPBOX | BS_CENTER, 0, TRUE, "Old label", "New");
    long_label(inst);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
