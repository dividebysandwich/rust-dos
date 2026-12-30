/* BTNCASES.EXE: the cases that BTNTEXT.EXE leaves out, for setting the
   text of a button and for the messages that ask for its colors. Each case
   makes a button (b) in a parent (p), some with another check box (s)
   beside it, paints the place of all of them green, does one thing after
   another, and logs after each of them:

   - the messages that the button, its parent and the check box got
     meanwhile. WM_CTLCOLORSTATIC, WM_CTLCOLORBTN and WM_DRAWITEM have
     the height of the font that the DC has;
   - the update rectangles of the three;
   - how many pixels in the button and outside it have the color of the
     WM_CTLCOLORSTATIC brush (red), of the WM_CTLCOLORBTN brush (blue), of
     the parent's WM_ERASEBKGND (yellow), or another that isn't green;
   - the box around those other pixels, and the one around the black
     pixels more than three from the button's edges (its label).

   "then" is the same after the messages that wait were handled. The log is
   C:\PRB\ and LOG, and ends with "done". Built without the C runtime, once
   for each version of Windows (build.sh). */
#include <windows.h>

#define CW 90
#define CH 26
#define GREEN RGB(0, 255, 0)
#define RED RGB(255, 0, 0)
#define BLUE RGB(0, 0, 255)
#define YELLOW RGB(255, 255, 0)
#define LONG_TEXT "A label that is longer than its box"

/* What is done to a button. */
enum { END, TEXT, TEXT0, PRESS, RELEASE, DISABLE, ENABLE, FOCUS, UNFOCUS };

typedef struct {
    const char *name;
    DWORD style; /* the button's, but for WS_CHILD | WS_VISIBLE */
    DWORD parent; /* the parent's, but for WS_POPUP */
    const char *before, *after;
    int flags;
    int what[8];
} Case;

#define HIDDEN 1 /* the parent is hidden */
#define FONT 2 /* a large font of its own */
#define SIBLING 4 /* a check box beside it, over a long label's end */
#define IMAGE 8 /* BM_SETIMAGE by the style */
#define USERS 16 /* made with USER32's instance */
#define NONE 64 /* made with no instance */
#define DLL31 128 /* made with BTNDLL31.DLL's instance */
#define DLL40 256 /* made with BTNDLL40.DLL's instance */
#define PICK 32 /* the parent selects a small font as it gives the colors */

static HANDLE log_file;
static HBRUSH red, blue, yellow, green;
static HWND top, button, sibling;
static WNDPROC button_proc;
static BOOL logging, pick;
static char messages[900];

static void put(const char *fmt, ...)
{
    char s[1100];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(s, fmt, ap);
    va_end(ap);
    WriteFile(log_file, s, n, &n, 0);
}

static void note(HWND w, UINT msg, HDC dc)
{
    char s[40];
    TEXTMETRICA tm;
    if (!logging || lstrlenA(messages) > 850)
        return;
    wsprintfA(s, " %s%04X", w == top ? "p" : w == sibling ? "s" : "b", msg);
    lstrcatA(messages, s);
    if (dc && GetTextMetricsA(dc, &tm)) {
        wsprintfA(s, "(%d)", tm.tmHeight);
        lstrcatA(messages, s);
    }
}

static LRESULT CALLBACK sub(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    note(w, m, 0);
    return CallWindowProcA(button_proc, w, m, wp, lp);
}

static LRESULT CALLBACK parent(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    char s[40];
    if (m == WM_CTLCOLORSTATIC || m == WM_CTLCOLORBTN) {
        note(w, m, (HDC)wp);
        SetBkMode((HDC)wp, TRANSPARENT);
        if (pick)
            SelectObject((HDC)wp, GetStockObject(ANSI_VAR_FONT));
        return (LRESULT)(m == WM_CTLCOLORBTN ? blue : red);
    }
    if (m == WM_DRAWITEM)
        note(w, m, ((const DRAWITEMSTRUCT *)lp)->hDC);
    if (m == WM_PAINT || m == WM_ERASEBKGND)
        note(w, m, 0);
    if (m == WM_COMMAND && logging) {
        note(w, m, 0);
        wsprintfA(s, "(%u)", HIWORD(wp));
        lstrcatA(messages, s);
    }
    if (m == WM_DRAWITEM)
        return TRUE;
    if (m == WM_ERASEBKGND) {
        RECT r;
        GetClientRect(w, &r);
        FillRect((HDC)wp, &r, yellow);
        return 1;
    }
    return DefWindowProcA(w, m, wp, lp);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
}

static void update(HWND w, const char *who)
{
    RECT r;
    if (w && GetUpdateRect(w, &r, FALSE))
        put(" %s %d,%d to %d,%d", who, r.left, r.top, r.right, r.bottom);
}

static void grow(RECT *r, int x, int y)
{
    if (r->right <= r->left)
        SetRect(r, x, y, x + 1, y + 1);
    if (x < r->left)
        r->left = x;
    if (x >= r->right)
        r->right = x + 1;
    if (y < r->top)
        r->top = y;
    if (y >= r->bottom)
        r->bottom = y + 1;
}

/* The screen's pixels: a window's own DC can be clipped. */
static void look(const char *when)
{
    HDC dc = GetDC(0);
    int n[2][4] = { { 0 } }, x, y, at;
    RECT other = { 0 }, black = { 0 };
    put("  %s:%s;", when, messages);
    messages[0] = 0;
    put(" update");
    update(button, "b");
    update(top, "p");
    update(sibling, "s");
    for (y = 0; y < 60; y++)
        for (x = 0; x < 260; x++) {
            COLORREF c = GetPixel(dc, 20 + x, 20 + y);
            if (c == GREEN)
                continue;
            at = x < 10 || x >= 10 + CW || y < 10 || y >= 10 + CH;
            n[at][c == RED ? 0 : c == BLUE ? 1 : c == YELLOW ? 2 : 3]++;
            if (c != RED && c != BLUE && c != YELLOW)
                grow(&other, x - 10, y - 10);
            if (c == 0 && x >= 13 && x < 7 + CW && y >= 13 && y < 7 + CH)
                grow(&black, x - 10, y - 10);
        }
    for (at = 0; at < 2; at++)
        put("; %s red %d blue %d yellow %d other %d", at ? "outside" : "in",
            n[at][0], n[at][1], n[at][2], n[at][3]);
    put("; box %d,%d to %d,%d", other.left, other.top, other.right, other.bottom);
    put("; black %d,%d to %d,%d", black.left, black.top, black.right, black.bottom);
    put("\r\n");
    ReleaseDC(0, dc);
}

static void run(const Case *c, HINSTANCE inst)
{
    static const char *names[] = { "", "text", "no text", "press", "release",
                                   "disable", "enable", "focus", "unfocus" };
    HFONT font = 0;
    RECT all = { 20, 20, 280, 80 };
    int i;
    HDC dc;

    put("%s\r\n", c->name);
    logging = FALSE;
    pick = c->flags & PICK;
    top = CreateWindowExA(WS_EX_TOPMOST, "BtnCasesParent", "", WS_POPUP | c->parent,
                          20, 20, 260, 60, 0, 0, inst, 0);
    if (c->flags & SIBLING)
        sibling = CreateWindowExA(0, "BUTTON", "Beside",
                                  WS_CHILD | WS_VISIBLE | BS_CHECKBOX, 120, 5, 100, 40,
                                  top, (HMENU)8, inst, 0);
    button = CreateWindowExA(0, "BUTTON", c->before, WS_CHILD | WS_VISIBLE | c->style,
                             10, 10, CW, CH, top, (HMENU)7,
                             c->flags & NONE ? 0 :
                             c->flags & DLL31 ? LoadLibraryA("C:\\PRB\\BTNDLL31.DLL") :
                             c->flags & DLL40 ? LoadLibraryA("C:\\PRB\\BTNDLL40.DLL") :
                             c->flags & USERS ? GetModuleHandleA("USER32") : inst, 0);
    if (c->flags & FONT) {
        font = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, ANSI_CHARSET, 0, 0, 0, 0, "Arial");
        SendMessageA(button, WM_SETFONT, (WPARAM)font, FALSE);
    }
    if (c->flags & IMAGE) {
        if ((c->style & BS_BITMAP) == BS_BITMAP)
            SendMessageA(button, BM_SETIMAGE, IMAGE_BITMAP,
                         (LPARAM)CreateBitmap(16, 16, 1, 1, 0));
        else
            SendMessageA(button, BM_SETIMAGE, IMAGE_ICON,
                         (LPARAM)LoadIconA(0, IDI_APPLICATION));
    }
    button_proc = (WNDPROC)SetWindowLongA(button, GWL_WNDPROC, (LONG)sub);
    if (sibling)
        SetWindowLongA(sibling, GWL_WNDPROC, (LONG)sub);
    if (!(c->flags & HIDDEN))
        ShowWindow(top, SW_SHOWNOACTIVATE);
    SetFocus(top);
    UpdateWindow(top);
    pump();
    put("  style %08lX\r\n", GetWindowLongA(button, GWL_STYLE));
    for (i = 0; c->what[i]; i++) {
        dc = GetDC(0);
        FillRect(dc, &all, green);
        ReleaseDC(0, dc);
        messages[0] = 0;
        logging = TRUE;
        switch (c->what[i]) {
        case TEXT: SetWindowTextA(button, c->after); break;
        case TEXT0: SendMessageA(button, WM_SETTEXT, 0, 0); break;
        case PRESS: SendMessageA(button, BM_SETSTATE, 1, 0); break;
        case RELEASE: SendMessageA(button, BM_SETSTATE, 0, 0); break;
        case DISABLE: EnableWindow(button, FALSE); break;
        case ENABLE: EnableWindow(button, TRUE); break;
        case FOCUS: SetFocus(button); break;
        case UNFOCUS: SetFocus(top); break;
        }
        look(names[c->what[i]]);
        pump();
        look("then");
        logging = FALSE;
    }
    DestroyWindow(top);
    pump();
    top = button = sibling = 0;
    if (font)
        DeleteObject(font);
}

#define TWICE { TEXT, TEXT, TEXT0, END }
#define FOCUSED { FOCUS, TEXT, PRESS, RELEASE, DISABLE, ENABLE, UNFOCUS, END }
#define ALL { TEXT, PRESS, RELEASE, FOCUS, UNFOCUS, DISABLE, ENABLE, END }

static const Case cases[] = {
    { "push, the same text", BS_PUSHBUTTON, 0, "New", "New", 0, TWICE },
    { "push, empty to empty", BS_PUSHBUTTON, 0, "", "", 0, TWICE },
    { "check, the same text", BS_CHECKBOX, 0, "New", "New", 0, TWICE },
    { "check, empty to empty", BS_CHECKBOX, 0, "", "", 0, TWICE },
    { "group, the same text", BS_GROUPBOX, 0, "New", "New", 0, TWICE },
    { "group, empty to empty", BS_GROUPBOX, 0, "", "", 0, TWICE },
    { "group, empty to a text", BS_GROUPBOX, 0, "", "New", 0, { TEXT, END } },
    { "owner, the same text", BS_OWNERDRAW, 0, "New", "New", 0, TWICE },
    { "owner, empty to empty", BS_OWNERDRAW, 0, "", "", 0, TWICE },
    { "push in a hidden parent", BS_PUSHBUTTON, 0, "Old", "New", HIDDEN, { TEXT, END } },
    { "check in a hidden parent", BS_CHECKBOX, 0, "Old", "New", HIDDEN, { TEXT, END } },
    { "group in a hidden parent", BS_GROUPBOX, 0, "Old", "New", HIDDEN, { TEXT, END } },
    { "owner in a hidden parent", BS_OWNERDRAW, 0, "Old", "New", HIDDEN, { TEXT, END } },
    { "group, long to short", BS_GROUPBOX, 0, LONG_TEXT, "New", 0, { TEXT, END } },
    { "group, long to short, clipsiblings", BS_GROUPBOX | WS_CLIPSIBLINGS, 0, LONG_TEXT,
      "New", SIBLING, { TEXT, END } },
    { "group, long to short, a sibling", BS_GROUPBOX, 0, LONG_TEXT, "New", SIBLING,
      { TEXT, END } },
    { "group, long to short, clipchildren", BS_GROUPBOX, WS_CLIPCHILDREN, LONG_TEXT, "New",
      SIBLING, { TEXT, END } },
    { "group, short to long", BS_GROUPBOX, 0, "Old", LONG_TEXT, 0, { TEXT, END } },
    { "group, a long label, other messages", BS_GROUPBOX, 0, LONG_TEXT, "New", 0,
      { PRESS, RELEASE, FOCUS, UNFOCUS, DISABLE, ENABLE, END } },
    { "check, short to long", BS_CHECKBOX, 0, "Old", LONG_TEXT, 0, { TEXT, END } },
    { "push, short to long", BS_PUSHBUTTON, 0, "Old", LONG_TEXT, 0, { TEXT, END } },
    { "group with a font", BS_GROUPBOX, 0, "Old", "New", FONT, { TEXT, END } },
    { "check with a font", BS_CHECKBOX, 0, "Old", "New", FONT, { TEXT, END } },
    { "push with a font", BS_PUSHBUTTON, 0, "Old", "New", FONT, { TEXT, END } },
    { "owner with a font", BS_OWNERDRAW, 0, "Old", "New", FONT, { TEXT, END } },
    { "check, the parent picks a font", BS_CHECKBOX, 0, "Old", "New", PICK, { TEXT, END } },
    { "check with a font, the parent picks one", BS_CHECKBOX, 0, "Old", "New", FONT | PICK,
      { TEXT, END } },
    { "group with a font, the parent picks one", BS_GROUPBOX, 0, "Old", "New", FONT | PICK,
      { TEXT, END } },
    { "push with a bitmap", BS_PUSHBUTTON | BS_BITMAP, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "push with an icon", BS_PUSHBUTTON | BS_ICON, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "check with a bitmap", BS_CHECKBOX | BS_BITMAP, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "check with an icon", BS_CHECKBOX | BS_ICON, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "group with a bitmap", BS_GROUPBOX | BS_BITMAP, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "group with an icon", BS_GROUPBOX | BS_ICON, 0, "Old", "New", IMAGE, { TEXT, END } },
    { "user", BS_USERBUTTON, 0, "Old", "New", 0, ALL },
    { "user, lefttext", BS_USERBUTTON | BS_LEFTTEXT, 0, "Old", "New", 0, ALL },
    { "user, icon", BS_USERBUTTON | BS_ICON, 0, "Old", "New", 0, ALL },
    { "user, bitmap", BS_USERBUTTON | BS_BITMAP, 0, "Old", "New", 0, ALL },
    { "user, pushlike", BS_USERBUTTON | BS_PUSHLIKE, 0, "Old", "New", 0, ALL },
    { "pushbox", BS_PUSHBOX, 0, "Old", "New", 0, ALL },
    { "pushbox, disabled", BS_PUSHBOX | WS_DISABLED, 0, "Old", "New", 0, ALL },
    { "pushbox, pushlike", BS_PUSHBOX | BS_PUSHLIKE, 0, "Old", "New", 0, ALL },
    { "pushbox, lefttext", BS_PUSHBOX | BS_LEFTTEXT, 0, "Old", "New", 0, ALL },
    { "pushbox, right", BS_PUSHBOX | BS_RIGHT, 0, "Old", "New", 0, ALL },
    { "user with a bitmap", BS_USERBUTTON | BS_BITMAP, 0, "Old", "New", IMAGE, ALL },
    { "user with an icon", BS_USERBUTTON | BS_ICON, 0, "Old", "New", IMAGE, ALL },
    { "user, notify, focused", BS_USERBUTTON | BS_NOTIFY, 0, "Old", "New", 0, FOCUSED },
    { "user, pushlike, focused", BS_USERBUTTON | BS_PUSHLIKE, 0, "Old", "New", 0, FOCUSED },
    { "user, icon, focused", BS_USERBUTTON | BS_ICON, 0, "Old", "New", IMAGE, FOCUSED },
    { "pushbox, focused", BS_PUSHBOX, 0, "Old", "New", 0, FOCUSED },
    { "pushbox, pushlike, focused", BS_PUSHBOX | BS_PUSHLIKE, 0, "Old", "New", 0, FOCUSED },
    { "user in a hidden parent", BS_USERBUTTON, 0, "Old", "New", HIDDEN,
      { TEXT, PRESS, RELEASE, DISABLE, ENABLE, END } },
    { "push in a hidden parent, others", BS_PUSHBUTTON, 0, "Old", "New", HIDDEN,
      { PRESS, RELEASE, DISABLE, ENABLE, END } },
    { "check of a DLL for 3.10", BS_CHECKBOX, 0, "Old", "New", DLL31, { TEXT, END } },
    { "user of a DLL for 3.10", BS_USERBUTTON, 0, "Old", "New", DLL31, { TEXT, END } },
    { "user, icon, of a DLL for 3.10", BS_USERBUTTON | BS_ICON, 0, "Old", "New", DLL31,
      { TEXT, END } },
    { "check of a DLL for 4.0", BS_CHECKBOX, 0, "Old", "New", DLL40, { TEXT, END } },
    { "user of a DLL for 4.0", BS_USERBUTTON, 0, "Old", "New", DLL40, { TEXT, END } },
    { "check of no instance", BS_CHECKBOX, 0, "Old", "New", NONE, { TEXT, END } },
    { "user of no instance", BS_USERBUTTON, 0, "Old", "New", NONE, { TEXT, END } },
    { "check of USER32's instance", BS_CHECKBOX, 0, "Old", "New", USERS, { TEXT, END } },
    { "group of USER32's instance", BS_GROUPBOX, 0, "Old", "New", USERS, { TEXT, END } },
    { "user of USER32's instance", BS_USERBUTTON, 0, "Old", "New", USERS, { TEXT, END } },
};

void start(void)
{
    HINSTANCE inst = GetModuleHandleA(0);
    WNDCLASSA wc = { 0 };
    int i;

    log_file = CreateFileA("C:\\PRB\\" LOG, GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, 0, 0);
    red = CreateSolidBrush(RED);
    blue = CreateSolidBrush(BLUE);
    yellow = CreateSolidBrush(YELLOW);
    green = CreateSolidBrush(GREEN);
    wc.lpfnWndProc = parent;
    wc.hInstance = inst;
    wc.lpszClassName = "BtnCasesParent";
    RegisterClassA(&wc);
    put("process version %08lX\r\n", GetProcessVersion(0));
    for (i = 0; i < (int)(sizeof cases / sizeof cases[0]); i++)
        run(&cases[i], inst);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
