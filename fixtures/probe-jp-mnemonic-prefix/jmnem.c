/* How Windows 98 treats the bytes 1Eh and 1Fh in prefix-processed text,
   next to '&': in DrawTextA, in a dialog's mnemonic search
   (IsDialogMessageA) and in a popup menu's (TrackPopupMenu).

   DrawTextA: each case's text is drawn in black on white into a 32-bit
   DIB with the system font, with the case's flags and again with
   DT_NOPREFIX added. Each drawing is compared with drawings of the
   case's candidate texts, made with DT_NOPREFIX: "cand N" names the
   first candidate whose drawing differs from it in nothing, or only in
   one or two rows of pixels, an underline, whose span the line gives
   as the candidate's characters it lies under. DT_CALCRECT's width and
   height are logged in pixels, and as candidates whose own sizes match.

   Dialog: a modeless dialog with two push buttons, "Zz" (ID 100, which
   has the focus) and the case's text (ID 200), gets WM_CHAR and then
   WM_SYSCHAR through IsDialogMessageA for each key. The line gives the
   WM_COMMAND IDs that reached the dialog and the control with the
   focus after it.

   Menu: a popup menu with "Zz" (ID 100) and the case's text (ID 200),
   tracked with TPM_RETURNCMD after a WM_CHAR for the key was posted to
   the owner. The line gives the ID TrackPopupMenu returned and whether
   the owner got WM_MENUCHAR, which it answers with MNC_CLOSE. A timer
   ends a menu that is still open after a second, with WM_CANCELMODE.

   The log is C:\JMNEM\JMNEM.TXT, one line per result; its last line is
   "done". */
#include <windows.h>

/* No C library: ZeroMemory compiles to memset. */
#pragma function(memset)
void *memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

#define W 320
#define H 64

static const char *logname = "C:\\JMNEM\\JMNEM.TXT";

static void put(const char *s)
{
    DWORD n;
    HANDLE f = CreateFileA(logname, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                           0, NULL);
    SetFilePointer(f, 0, NULL, FILE_END);
    WriteFile(f, s, lstrlenA(s), &n, NULL);
    WriteFile(f, "\r\n", 2, &n, NULL);
    CloseHandle(f);
}

/* The candidates of a case: texts as they may be shown, drawn with
   DT_NOPREFIX. The case's own text, drawn with DT_NOPREFIX, is always
   candidate 0. */
#define MAXC 6
struct dcase {
    const char *name;
    const char *text;
    UINT flags;
    const char *cand[MAXC];
};

#define E "\x1e"
#define K "\x1f"
#define SI "\xbc"         /* half-width katakana SHI */
#define TE "\x83\x65"     /* katakana TE, a double-byte character */
#define FB "\x82\x82"     /* full-width b, whose trail byte is a lead byte */
#define KANJI "\x8f\x49\x97\xb9" /* two kanji */
#define SL DT_SINGLELINE
#define TB DT_EXPANDTABS

static const struct dcase dcases[] = {
    {"e-x-k-kana", "(" E "X" K SI ")", SL,
     {"(X)", "(X" SI ")", "(" SI ")", "()"}},
    {"kanji-e-x-k-kana", KANJI " (" E "X" K SI ")", SL,
     {KANJI " (X)", KANJI " (X" SI ")"}},
    {"e-x", E "X", SL, {"X"}},
    {"k-x", "A" K "X" "B", SL, {"AB", "AXB"}},
    {"k-kana", "A" K SI "B", SL, {"AB", "A" SI "B"}},
    {"k-dbcs", "A" K TE "B", SL, {"AB", "A" TE "B", "A\x65" "B", "A\x65"}},
    {"k-dbcs-2", "AB" K TE "CD", SL, {"ABCD", "AB\x65" "CD", "AB\x65" "C"}},
    {"e-kana", "A" E SI "B", SL, {"A" SI "B", "AB"}},
    {"e-dbcs", "A" E TE "B", SL, {"A" TE "B", "AB", "A\x65" "B"}},
    {"amp-dbcs", "A&" TE "B", SL, {"A" TE "B", "A\x65" "B"}},
    {"amp-dbcs-leadtrail", "A&" FB "B", SL, {"A" FB "B", "A\x82" "B"}},
    {"e-trailing", "AB" E, SL, {"AB"}},
    {"k-trailing", "AB" K, SL, {"AB", "A"}},
    {"k-trailing-3", "ABC" K, SL, {"ABC", "AB", "A"}},
    {"k-only", K, SL, {""}},
    {"amp-trailing", "AB&", SL, {"AB"}},
    {"e-e", "A" E E "X" "B", SL, {"AXB", "A" E "XB", "AB"}},
    {"k-k", "A" K K "X" "B", SL, {"AB", "AXB", "A" K "B", "A" K "XB", "A"}},
    {"amp-amp-e", "&&" E "X", SL, {"&X", "&" E "X"}},
    {"amp-amp", "A&&B", SL, {"A&B", "AB"}},
    {"amp-a-amp-b", "&A&B", SL, {"AB"}},
    {"e-a-e-b", E "A" E "B", SL, {"AB"}},
    {"e-only", E, SL, {""}},
    {"e-k", "A" E K "X" "B", SL, {"AB", "AXB"}},
    {"e-then-amp", E "A&B", SL, {"AB", "A&B"}},
    {"amp-then-e", "&A" E "B", SL, {"AB", "A" E "B"}},
    {"k-amp", "A" K "&X" "B", SL, {"AXB", "AB", "A&XB", "A&B"}},
    {"e-amp", "A" E "&B", SL, {"A&B", "AB"}},
    {"amp-k", "A&" K "X" "B", SL, {"AXB", "AB", "A" K "XB"}},
    {"e-lf-single", "A" E "\nB", SL, {"A\nB", "AB"}},
    {"k-lf-single", "A" K "\nB", SL, {"A\nB", "AB"}},
    {"e-lf", "A" E "\nB", 0, {"A\nB", "AB", "A"}},
    {"k-lf", "A" K "\nB", 0, {"A\nB", "AB", "A"}},
    {"amp-lf", "A&\nB", 0, {"A\nB", "AB", "A"}},
    {"e-crlf", "A" E "\r\nB", 0, {"A\r\nB", "A\nB", "AB", "A"}},
    {"k-crlf", "A" K "\r\nB", 0, {"A\r\nB", "A\nB", "AB", "A"}},
    {"k-cr-x", "A" K "\rX" "B", 0, {"A\rXB", "A\nXB", "AXB", "AB"}},
    /* DT_EXPANDTABS: whether a prefix's width moves the next tab stop */
    {"tab-amp-4", "&AAAA\tD", SL | TB, {"AAAA\tD", "&AAAA\tD"}},
    {"tab-amp-5", "&AAAAA\tD", SL | TB, {"AAAAA\tD", "&AAAAA\tD"}},
    {"tab-amp-6", "&AAAAAA\tD", SL | TB, {"AAAAAA\tD", "&AAAAAA\tD"}},
    {"tab-amp-7", "&AAAAAAA\tD", SL | TB, {"AAAAAAA\tD", "&AAAAAAA\tD"}},
    {"tab-amp-two", "&A\tB&C", SL | TB, {"A\tBC", "&A\tB&C"}},
    {"tab-e-5", E "AAAAA\tD", SL | TB, {"AAAAA\tD", E "AAAAA\tD"}},
    {"tab-k-4", "A" K SI "AAAA\tD", SL | TB, {"AAAAA\tD", "A" K SI "AAAA\tD"}},
    {"tab-amp-amp-run", "&A&B\tC", SL | TB, {"AB\tC"}},
    {"tab-amp-before", "AB&\tC", SL | TB, {"AB\tC"}},
    {"tab-k-before", "AB" K "\tCD", SL | TB, {"ABCD", "AB\tCD", "A\tCD", "AB\tD"}},
    {"tab-k-before-2", "A" K "\tB", SL | TB, {"AB", "A\tB", "\tB", "A"}},
    {"tab-ampamp-5", "&&AAAAB\tD", SL | TB, {"&AAAAB\tD", "&&AAAAB\tD"}},
    /* DT_CENTER and DT_RIGHT: whether the drawn or the DT_CALCRECT width
       places the line */
    {"center-amp-amp", "A&&B", SL | DT_CENTER, {"A&B", "AB", "A&&B"}},
    {"right-amp-amp", "A&&B", SL | DT_RIGHT, {"A&B", "AB", "A&&B"}},
    {"center-k-k", "A" K K "XB", SL | DT_CENTER, {"AXB", "AB"}},
    {"right-k-trailing", "AB" K, SL | DT_RIGHT, {"A", "AB"}},
};

static HDC dc;
static DWORD *bits;
static DWORD shot[MAXC + 1][W * H];
static DWORD mine[W * H];
static char line[600];

static void draw(const char *s, UINT flags, DWORD *out)
{
    RECT r;
    int i;
    r.left = 0;
    r.top = 0;
    r.right = W;
    r.bottom = H;
    PatBlt(dc, 0, 0, W, H, WHITENESS);
    DrawTextA(dc, s, -1, &r, flags);
    GdiFlush();
    for (i = 0; i < W * H; i++)
        out[i] = bits[i] & 0xFFFFFF;
}

static void calc(const char *s, UINT flags, int *w, int *h)
{
    RECT r;
    r.left = 0;
    r.top = 0;
    r.right = W;
    r.bottom = 0;
    DrawTextA(dc, s, -1, &r, flags | DT_CALCRECT);
    *w = r.right;
    *h = r.bottom;
}

/* The candidate's characters under the columns x0 to x1: its first
   line's characters, by their extents. */
static void chars_under(const char *s, int x0, int x1, int *c0, int *c1)
{
    int i = 0, n = 0;
    SIZE sz;
    *c0 = -1;
    *c1 = -1;
    while (s[i] && s[i] != '\r' && s[i] != '\n') {
        int len = IsDBCSLeadByte((BYTE)s[i]) && s[i + 1] ? 2 : 1;
        int left, right;
        GetTextExtentPoint32A(dc, s, i, &sz);
        left = sz.cx;
        GetTextExtentPoint32A(dc, s, i + len, &sz);
        right = sz.cx;
        if (*c0 < 0 && x0 < right)
            *c0 = n;
        if (x1 >= left)
            *c1 = n;
        i += len;
        n++;
    }
}

/* Compares the drawing in `mine` with candidate k's. Returns 0 if they
   differ, 1 if they are the same, 2 if they differ in an underline;
   for 2, sets the underline's columns. */
static int ul_top;

static int compare(int k, int *x0, int *x1)
{
    int i, top = H, bottom = -1, left = W, right = -1;
    for (i = 0; i < W * H; i++) {
        if (mine[i] != shot[k][i]) {
            int x = i % W, y = i / W;
            if (y < top) top = y;
            if (y > bottom) bottom = y;
            if (x < left) left = x;
            if (x > right) right = x;
        }
    }
    if (bottom < 0)
        return 1;
    if (bottom - top > 1)
        return 0;
    /* An underline is drawn where the candidate drew nothing, and in
       the text's colour. */
    for (i = top * W; i < (bottom + 1) * W; i++)
        if (mine[i] != shot[k][i] && mine[i] != 0)
            return 0;
    *x0 = left;
    *x1 = right;
    ul_top = top;
    return 2;
}

static void describe(const struct dcase *c, int ncand, UINT flags)
{
    int k, x0, x1, w, h, cw, ch, c0, c1, n;
    char part[160];
    const char *names[MAXC + 1];
    names[0] = c->text;
    for (k = 0; k < ncand; k++)
        names[k + 1] = c->cand[k];
    calc(c->text, flags, &w, &h);
    wsprintfA(line, "draw %s%s: calc %dx%d =", c->name,
              flags & DT_NOPREFIX ? " noprefix" : "", w, h);
    n = 0;
    for (k = 0; k <= ncand; k++) {
        calc(names[k], c->flags | DT_NOPREFIX, &cw, &ch);
        if (cw == w && ch == h) {
            wsprintfA(part, " cand%d", k);
            lstrcatA(line, part);
            n++;
        }
    }
    if (!n)
        lstrcatA(line, " none");
    lstrcatA(line, " (cands");
    for (k = 0; k <= ncand; k++) {
        calc(names[k], c->flags | DT_NOPREFIX, &cw, &ch);
        wsprintfA(part, " %dx%d", cw, ch);
        lstrcatA(line, part);
    }
    lstrcatA(line, ")");
    draw(c->text, flags, mine);
    lstrcatA(line, "; drawn =");
    for (k = 0; k <= ncand; k++) {
        int r = compare(k, &x0, &x1);
        if (r == 1) {
            wsprintfA(part, " cand%d", k);
            lstrcatA(line, part);
            break;
        }
        if (r == 2) {
            chars_under(names[k], x0, x1, &c0, &c1);
            wsprintfA(part, " cand%d underline under chars %d-%d (x %d-%d)",
                      k, c0, c1, x0, x1);
            lstrcatA(line, part);
            {
                /* The underline's runs of columns, in case there are
                   several. */
                int x, from = -1;
                lstrcatA(line, " runs");
                for (x = 0; x <= W; x++) {
                    int on = x < W && mine[ul_top * W + x] != shot[k][ul_top * W + x];
                    if (on && from < 0)
                        from = x;
                    if (!on && from >= 0) {
                        wsprintfA(part, " %d-%d", from, x - 1);
                        lstrcatA(line, part);
                        from = -1;
                    }
                }
            }
            break;
        }
    }
    if (k > ncand) {
        int i, l = W, r = -1, t = H, b = -1;
        for (i = 0; i < W * H; i++) {
            if (mine[i] != 0xFFFFFF) {
                if (i % W < l) l = i % W;
                if (i % W > r) r = i % W;
                if (i / W < t) t = i / W;
                if (i / W > b) b = i / W;
            }
        }
        wsprintfA(part, " none (ink x %d-%d, y %d-%d)", l, r, t, b);
        lstrcatA(line, part);
    }
    put(line);
}

static void drawtext_cases(void)
{
    BITMAPINFO bi;
    HBITMAP bmp;
    TEXTMETRICA tm;
    int i, k, ncand;
    ZeroMemory(&bi, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = W;
    bi.bmiHeader.biHeight = -H;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    dc = CreateCompatibleDC(NULL);
    bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    SelectObject(dc, bmp);
    SelectObject(dc, GetStockObject(SYSTEM_FONT));
    SetTextColor(dc, RGB(0, 0, 0));
    SetBkColor(dc, RGB(255, 255, 255));
    SetBkMode(dc, TRANSPARENT);
    GetTextMetricsA(dc, &tm);
    wsprintfA(line, "system font: height %d, charset %d", tm.tmHeight,
              tm.tmCharSet);
    put(line);
    {
        static const char *one[] = {"A", "B", "C", "D", "X", "e", "&", SI,
                                    TE, E, K, ""};
        SIZE sz;
        lstrcpyA(line, "widths:");
        for (k = 0; one[k][0]; k++) {
            char part[32];
            GetTextExtentPoint32A(dc, one[k], lstrlenA(one[k]), &sz);
            wsprintfA(part, " %d", sz.cx);
            lstrcatA(line, part);
        }
        put(line);
        GetTextExtentPoint32A(dc, "\x83", 1, &sz);
        wsprintfA(line, "lone lead byte 83h: %d", sz.cx);
        put(line);
    }
    for (i = 0; i < sizeof dcases / sizeof dcases[0]; i++) {
        const struct dcase *c = &dcases[i];
        for (ncand = 0; ncand < MAXC && c->cand[ncand]; ncand++)
            ;
        draw(c->text, c->flags | DT_NOPREFIX, shot[0]);
        for (k = 0; k < ncand; k++)
            draw(c->cand[k], c->flags | DT_NOPREFIX, shot[k + 1]);
        describe(c, ncand, c->flags);
        describe(c, ncand, c->flags | DT_NOPREFIX);
    }
}

/* Texts for the dialog and menu, and the keys sent to each. */
struct mcase {
    const char *name;
    const char *text;
};

static const struct mcase mcases[] = {
    {"amp-x", "(&X)"},
    {"e-x", "(" E "X)"},
    {"k-kana", "(" K SI ")"},
    {"e-x-k-kana", "(" E "X" K SI ")"},
    {"kanji-e-x-k-kana", KANJI " (" E "X" K SI ")"},
    {"amp-x-k-kana", "(&X" K SI ")"},
    {"k-kana-amp-x", "(" K SI "&X)"},
    {"e-dbcs", "(" E TE ")"},
    {"k-dbcs", "(" K TE ")"},
    {"amp-dbcs", "(&" TE ")"},
    {"amp-dbcs-leadtrail", "(&" FB ")"},
    {"e-x-e-y", "(" E "X" E "Y)"},
    {"amp-y-e-x", "(&Y" E "X)"},
    {"lead-then-x", TE "&X"},
    {"k-amp-x", "(" K "&X)"},
    {"e-amp-x", "(" E "&X)"},
    {"e-amp-x-amp-y", "(" E "&X&Y)"},
    {"amp-e-x", "(&" E "X)"},
    {"e-e-x", "(" E E "X)"},
    {"e-ampamp-x", "(" E "&&X)"},
};

static const UINT keys[] = {'x', 'X', 'y', 0xBC, 0x83, 0x65, 0x82, '&'};

static UINT got[8];
static int ngot;
static int menuchar;

static BOOL CALLBACK dlgproc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_COMMAND && ngot < 8)
        got[ngot++] = LOWORD(wp);
    if (msg == WM_INITDIALOG)
        return TRUE;
    return FALSE;
}

/* A dialog template in memory: the header, then two push buttons. */
static WORD tmpl[512];

static WORD *str(WORD *p, const char *s)
{
    int n = MultiByteToWideChar(CP_ACP, 0, s, -1, (LPWSTR)p, 128);
    return p + n;
}

static WORD *align(WORD *p)
{
    return (WORD *)(((ULONG_PTR)p + 3) & ~(ULONG_PTR)3);
}

static WORD *item(WORD *p, short x, int id, const char *text)
{
    DLGITEMTEMPLATE *it;
    p = align(p);
    it = (DLGITEMTEMPLATE *)p;
    it->style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON;
    it->dwExtendedStyle = 0;
    it->x = x;
    it->y = 10;
    it->cx = 60;
    it->cy = 14;
    it->id = (WORD)id;
    p = (WORD *)(it + 1);
    *p++ = 0xFFFF;
    *p++ = 0x0080;
    p = str(p, text);
    *p++ = 0;
    return p;
}

static HWND make_dialog(const char *text)
{
    DLGTEMPLATE *d = (DLGTEMPLATE *)tmpl;
    WORD *p;
    ZeroMemory(tmpl, sizeof tmpl);
    d->style = WS_POPUP | WS_CAPTION | DS_MODALFRAME | DS_SETFONT;
    d->cdit = 2;
    d->x = 10;
    d->y = 10;
    d->cx = 160;
    d->cy = 40;
    p = (WORD *)(d + 1);
    *p++ = 0;
    *p++ = 0;
    p = str(p, "JMNEM");
    *p++ = 9;
    p = str(p, "System");
    p = item(p, 10, 100, "Zz");
    item(p, 80, 200, text);
    return CreateDialogIndirectParamA(GetModuleHandleA(NULL),
                                      (DLGTEMPLATE *)tmpl, NULL, dlgproc, 0);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static void log_got(char *part)
{
    int i;
    char n[16];
    lstrcpyA(part, ngot ? "" : " none");
    for (i = 0; i < ngot; i++) {
        wsprintfA(n, " %u", got[i]);
        lstrcatA(part, n);
    }
}

static void dialog_cases(void)
{
    int i, j, sys;
    char part[64];
    for (i = 0; i < sizeof mcases / sizeof mcases[0]; i++) {
        for (j = 0; j < sizeof keys / sizeof keys[0]; j++) {
            for (sys = 0; sys < 2; sys++) {
                HWND d = make_dialog(mcases[i].text), f;
                MSG m;
                if (!d) {
                    wsprintfA(line, "dlg %s: no dialog", mcases[i].name);
                    put(line);
                    return;
                }
                ShowWindow(d, SW_SHOW);
                SetFocus(GetDlgItem(d, 100));
                pump();
                ngot = 0;
                ZeroMemory(&m, sizeof m);
                m.hwnd = GetFocus();
                m.message = sys ? WM_SYSCHAR : WM_CHAR;
                m.wParam = keys[j];
                m.lParam = sys ? 0x20000001 : 1;
                IsDialogMessageA(d, &m);
                pump();
                f = GetFocus();
                log_got(part);
                wsprintfA(line, "dlg %s %s %02X: command%s; focus %d",
                          mcases[i].name, sys ? "syschar" : "char", keys[j],
                          part, f ? GetDlgCtrlID(f) : 0);
                put(line);
                DestroyWindow(d);
                pump();
            }
        }
    }
}

static LRESULT CALLBACK ownerproc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_MENUCHAR) {
        menuchar = 1;
        return MAKELRESULT(0, MNC_CLOSE);
    }
    if (msg == WM_TIMER) {
        /* DefWindowProc ends menu tracking on WM_CANCELMODE. */
        KillTimer(h, wp);
        return DefWindowProcA(h, WM_CANCELMODE, 0, 0);
    }
    return DefWindowProcA(h, msg, wp, lp);
}

static void menu_cases(void)
{
    WNDCLASSA wc;
    HWND owner;
    int i, j;
    ZeroMemory(&wc, sizeof wc);
    wc.lpfnWndProc = ownerproc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "JMNEMOWNER";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&wc);
    owner = CreateWindowA("JMNEMOWNER", "JMNEM", WS_OVERLAPPEDWINDOW |
                          WS_VISIBLE, 0, 0, 300, 200, NULL, NULL,
                          wc.hInstance, NULL);
    for (i = 0; i < sizeof mcases / sizeof mcases[0]; i++) {
        for (j = 0; j < sizeof keys / sizeof keys[0]; j++) {
            HMENU m = CreatePopupMenu();
            int r;
            AppendMenuA(m, MF_STRING, 100, "Zz");
            AppendMenuA(m, MF_STRING, 200, mcases[i].text);
            SetForegroundWindow(owner);
            pump();
            menuchar = 0;
            PostMessageA(owner, WM_CHAR, keys[j], 1);
            SetTimer(owner, 1, 1000, NULL);
            r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_LEFTALIGN, 20, 20, 0,
                               owner, NULL);
            KillTimer(owner, 1);
            pump();
            wsprintfA(line, "menu %s %02X: returned %d; menuchar %d",
                      mcases[i].name, keys[j], r, menuchar);
            put(line);
            DestroyMenu(m);
        }
    }
    DestroyWindow(owner);
}

void start(void)
{
    DeleteFileA(logname);
    wsprintfA(line, "ansi code page %u, oem %u", GetACP(), GetOEMCP());
    put(line);
    drawtext_cases();
    dialog_cases();
    menu_cases();
    put("done");
    ExitProcess(0);
}
