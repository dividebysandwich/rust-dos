/* The common Font dialog (ChooseFont) for a Win32 and a Win16 program: its
 * controls, the lists for each setting, what follows a choice, and what
 * the program gets back (#5048). README.md says how to run it.
 *
 * A timer that runs in the dialog's own message loop writes the controls
 * and the lists, then does the run's steps, one at a time, as a user's
 * messages do. After the dialog the log has the result, the extended
 * error, the LOGFONT and the other fields. */
#include <windows.h>
#include <commdlg.h>

#ifdef _WIN32
#define LOG "C:\\PRB\\FONTDLG.TXT"
#define COMMAND(dlg, id, code, w) SendMessage(dlg, WM_COMMAND, MAKEWPARAM(id, code), (LPARAM)(w))
#define CALL CALLBACK
/* The compiler calls it for structures, and no C runtime is linked. */
#pragma function(memset)
void *memset(void *at, int value, size_t n)
{
    char *p = at;
    while (n--)
        *p++ = (char)value;
    return at;
}
#else
#define LOG "C:\\PRB\\FONTDL16.TXT"
#define COMMAND(dlg, id, code, w) SendMessage(dlg, WM_COMMAND, id, MAKELPARAM((UINT)(w), code))
#define CALL __far __pascal __export
#endif

#ifndef CLR_INVALID
#define CLR_INVALID 0xFFFFFFFFL
#endif

#define GETLOGFONT (WM_USER + 1)
#define SETLOGFONT (WM_USER + 101)
#define SETFLAGS (WM_USER + 102)
#define SELECTSCRIPT 0x00400000L
#ifndef DWL_USER
#define DWL_USER 8
#endif

struct run {
    const char *name;
    DWORD flags;
    int font;          /* which of fonts[] the LOGFONT starts as, -1 none */
    int min, max;
    const char *steps; /* see step() */
    const char *style; /* lpszStyle, "Bold" for NULL */
    int place;         /* see owners() */
};

static HINSTANCE self;
static HWND owner, dlg;
static UINT help;
static const char *at;
static BOOL shown;
static CHOOSEFONT cf;
static char buf[4096];
static LOGFONT fonts[24], given;
static BOOL eats;

static void line(const char *text)
{
    HFILE h = _lopen(LOG, OF_WRITE);
    _llseek(h, 0, 2);
    _lwrite(h, text, lstrlen(text));
    _lwrite(h, "\r\n", 2);
    _lclose(h);
}

static void zero(void *p, unsigned n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static void items(int id, const char *name)
{
    char text[128];
    HWND c = GetDlgItem(dlg, id);
    int i, n, count;
    if (!c) {
        wsprintf(buf, "  %s: none", (LPSTR)name);
        line(buf);
        return;
    }
    count = (int)SendMessage(c, CB_GETCOUNT, 0, 0);
    GetWindowText(c, text, sizeof text);
    n = wsprintf(buf, "  %s: %d items, selected %d, text \"%s\", item height %d:", (LPSTR)name,
        count, (int)SendMessage(c, CB_GETCURSEL, 0, 0), (LPSTR)text,
        (int)SendMessage(c, CB_GETITEMHEIGHT, 0, 0));
    for (i = 0; i < count && n < 3900; ++i) {
        text[0] = 0;
        SendMessage(c, CB_GETLBTEXT, i, (LPARAM)(LPSTR)text);
        n += wsprintf(buf + n, " [%s]", (LPSTR)text);
    }
    line(buf);
}

static void lists(void)
{
    char text[200];
    int i, n;
    items(0x470, "font");
    items(0x471, "style");
    items(0x472, "size");
    items(0x473, "color");
    items(0x474, "script");
    text[0] = 0;
    GetDlgItemText(dlg, 0x445, text, sizeof text);
    n = wsprintf(buf, "  boxes %d %d, focus %X in %X, description \"%s\", sample",
        (int)IsDlgButtonChecked(dlg, 0x410), (int)IsDlgButtonChecked(dlg, 0x411),
        (UINT)GetDlgCtrlID(GetFocus()), (UINT)GetDlgCtrlID(GetParent(GetFocus())), (LPSTR)text);
    /* Its bytes, since the scripts have letters of their own. */
    text[0] = 0;
    GetDlgItemText(dlg, 0x444, text, sizeof text);
    for (i = 0; text[i]; ++i)
        n += wsprintf(buf + n, " %02X", (UINT)(BYTE)text[i]);
    line(buf);
}

BOOL CALL child(HWND w, LPARAM unused)
{
    char class[40], text[128];
    RECT r;
    (void)unused;
    GetClassName(w, class, sizeof class);
    GetWindowText(w, text, sizeof text);
    GetWindowRect(w, &r);
    ScreenToClient(dlg, (POINT FAR *)&r.left);
    ScreenToClient(dlg, (POINT FAR *)&r.right);
    wsprintf(buf, "  %s %X in %X: style %08lX at %d,%d size %dx%d%s%s \"%s\"", (LPSTR)class,
        (UINT)GetDlgCtrlID(w), GetParent(w) == dlg ? 0 : (UINT)GetDlgCtrlID(GetParent(w)),
        GetWindowLong(w, GWL_STYLE), (int)r.left, (int)r.top, (int)(r.right - r.left),
        (int)(r.bottom - r.top), (LPSTR)(IsWindowVisible(w) ? "" : " hidden"),
        (LPSTR)(IsWindowEnabled(w) ? "" : " disabled"), (LPSTR)text);
    line(buf);
    return TRUE;
}

static void font(const char *what, LOGFONT FAR *lf)
{
    wsprintf(buf, "  %s %ld %ld %ld %ld %ld, %u %u %u, set %u, %u %u %u %u \"%s\"", (LPSTR)what,
        (long)lf->lfHeight, (long)lf->lfWidth, (long)lf->lfEscapement, (long)lf->lfOrientation,
        (long)lf->lfWeight, (UINT)lf->lfItalic, (UINT)lf->lfUnderline, (UINT)lf->lfStrikeOut,
        (UINT)lf->lfCharSet, (UINT)lf->lfOutPrecision, (UINT)lf->lfClipPrecision,
        (UINT)lf->lfQuality, (UINT)lf->lfPitchAndFamily, (LPSTR)lf->lfFaceName);
    line(buf);
}

/* The dialog's pixels, each row as colors and how often each repeats, for
 * a look at it; the committed logs leave these lines out. */
static void picture(void)
{
    RECT r;
    int x, y, n, same;
    COLORREF c, last;
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bits;
    GetWindowRect(dlg, &r);
    bits = CreateCompatibleBitmap(screen, r.right - r.left, r.bottom - r.top);
    SelectObject(dc, bits);
    BitBlt(dc, 0, 0, r.right - r.left, r.bottom - r.top, screen, r.left, r.top, SRCCOPY);
    for (y = 0; y < r.bottom - r.top; ++y) {
        n = wsprintf(buf, "pic");
        last = GetPixel(dc, 0, y);
        same = 0;
        for (x = 0; x <= r.right - r.left && n < 4000; ++x) {
            c = x < r.right - r.left ? GetPixel(dc, x, y) : CLR_INVALID;
            if (c != last) {
                n += wsprintf(buf + n, " %06lX*%d", last, same);
                last = c;
                same = 0;
            }
            ++same;
        }
        line(buf);
    }
    DeleteDC(dc);
    DeleteObject(bits);
    ReleaseDC(NULL, screen);
}

/* How many pixels of each color the window `id` has. */
static void colors(UINT id)
{
    COLORREF seen[12], c;
    int count[12], n = 0, i, x, y, used;
    RECT r;
    HWND w = GetDlgItem(dlg, id);
    HDC screen = GetDC(NULL);
    GetWindowRect(w, &r);
    if (id == 0x470) {
        r.top += 23;
        r.left += 2;
        r.right = r.left + 20;
        r.bottom = r.top + 91;
    }
    for (y = r.top; y < r.bottom; ++y)
        for (x = r.left; x < r.right; ++x) {
            c = GetPixel(screen, x, y);
            for (i = 0; i < n && seen[i] != c; ++i)
                ;
            if (i == n && n < 12) {
                seen[n] = c;
                count[n++] = 0;
            }
            if (i < 12)
                ++count[i];
        }
    ReleaseDC(NULL, screen);
    used = wsprintf(buf, "  colors of %X:", id);
    for (i = 0; i < n; ++i)
        used += wsprintf(buf + used, " %06lX*%d", seen[i], count[i]);
    line(buf);
}

/* The dialog's owner: 0 the window at 20,20, 1 the same at 0,0, 2 at
 * 60,250, 3 none. Also where its client area and the work area are. */
static HWND owners(int place)
{
    POINT at;
    RECT area;
    at.x = at.y = 0;
    SetWindowPos(owner, NULL, place == 1 ? 0 : place == 2 ? 60 : 20,
        place == 1 ? 0 : place == 2 ? 250 : 20, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    ClientToScreen(owner, &at);
    SetRectEmpty(&area);
    SystemParametersInfo(0x30, 0, &area, 0);
    wsprintf(buf, "  owner %d: client at %d,%d, work area %d,%d to %d,%d", place, (int)at.x,
        (int)at.y, (int)area.left, (int)area.top, (int)area.right, (int)area.bottom);
    line(buf);
    return place == 3 ? NULL : owner;
}

static void windows(void)
{
#ifdef _WIN32
    EnumChildWindows(dlg, child, 0);
#else
    FARPROC p = MakeProcInstance((FARPROC)child, self);
    EnumChildWindows(dlg, (WNDENUMPROC)p, 0);
    FreeProcInstance(p);
#endif
}

static DWORD hex(const char *text)
{
    DWORD v = 0;
    for (; *text; ++text)
        v = v * 16 + (*text <= '9' ? *text - '0' : *text - 'A' + 10);
    return v;
}

/* One step: a letter and its text, up to a bar.
 *   F S Z C R   choose the item in the font, style, size, color or script
 *               list, as a click does
 *   f z s       type the text into that box, over what is there
 *   B           click the button with this hexadecimal id
 *   G           ask for the LOGFONT (WM_CHOOSEFONT_GETLOGFONT)
 *   W           set the LOGFONT to fonts[] of this number
 *               (WM_CHOOSEFONT_SETLOGFONT)
 *   V v         set the flags to these, hexadecimal (WM_CHOOSEFONT_SETFLAGS):
 *               as lParam, and in a CHOOSEFONT that lParam points to, as the
 *               documentation has it
 *   T           give the program's LOGFONT this lfCharSet, hexadecimal
 *   Q           write the program's LOGFONT and flags as they are now
 *   K           double-click the font (CBN_DBLCLK only)
 *   E e         choose a font, telling the dialog only CBN_SELCHANGE, or
 *               only CBN_SELENDOK
 *   I           post WM_COMMAND with this hexadecimal id
 *   Y           have the hook answer 1 to WM_COMMAND from now on
 *   p           count the colors of this window's pixels; of 470, those of
 *               the first 20 columns of its list
 *   U           put a value of our own in DWL_USER, as a hook can
 *   D           write the dialog's windows
 *   L           write the lists
 *   P           write the picture
 *   O X         OK, Cancel */
static void step(void)
{
    static const char kinds[] = "FSZCRfszKEe";
    static const UINT ids[] = {0x470, 0x471, 0x472, 0x473, 0x474, 0x470, 0x471, 0x472, 0x470,
        0x470, 0x470};
    char kind = *at++, text[64];
    int n = 0, k;
    UINT id = 0;
    LONG i;
    HWND c;
    while (*at && *at != '|' && n < 63)
        text[n++] = *at++;
    text[n] = 0;
    if (*at == '|')
        ++at;
    wsprintf(buf, "  step %c \"%s\"", (int)kind, (LPSTR)text);
    line(buf);
    for (k = 0; kinds[k]; ++k)
        if (kinds[k] == kind)
            id = ids[k];
    c = GetDlgItem(dlg, id);
    switch (kind) {
    case 'F': case 'S': case 'Z': case 'C': case 'R':
        i = (int)SendMessage(c, CB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)(LPSTR)text);
        SendMessage(c, CB_SETCURSEL, (WPARAM)i, 0);
        COMMAND(dlg, id, CBN_SELCHANGE, c);
        COMMAND(dlg, id, CBN_SELENDOK, c);
        break;
    case 'f': case 's': case 'z':
        c = GetWindow(c, GW_CHILD);
        while (c && GetDlgCtrlID(c) != 0x3E9)
            c = GetWindow(c, GW_HWNDNEXT);
        SetFocus(c);
#ifdef _WIN32
        SendMessage(c, EM_SETSEL, 0, -1);
#else
        SendMessage(c, EM_SETSEL, 0, MAKELPARAM(0, -1));
#endif
        for (n = 0; text[n]; ++n)
            SendMessage(c, WM_CHAR, (BYTE)text[n], 1);
        if (!n)
            SendMessage(c, WM_CHAR, 8, 1);
        break;
    case 'K':
        COMMAND(dlg, id, CBN_DBLCLK, c);
        break;
    case 'E': case 'e':
        i = (int)SendMessage(c, CB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)(LPSTR)text);
        SendMessage(c, CB_SETCURSEL, (WPARAM)i, 0);
        COMMAND(dlg, id, kind == 'E' ? CBN_SELCHANGE : CBN_SELENDOK, c);
        break;
    case 'T':
        given.lfCharSet = (BYTE)hex(text);
        break;
    case 'Q':
        wsprintf(buf, "  now flags %08lX, points %d, color %06lX, type %04X, style \"%s\"", cf.Flags,
            (int)cf.iPointSize, cf.rgbColors, (UINT)cf.nFontType, (LPSTR)cf.lpszStyle);
        line(buf);
        font("now", &given);
        break;
    case 'I':
        PostMessage(dlg, WM_COMMAND, (WPARAM)hex(text), 0);
        break;
    case 'Y':
        eats = TRUE;
        break;
    case 'p':
        colors((UINT)hex(text));
        break;
    case 'B':
        c = GetDlgItem(dlg, (UINT)hex(text));
        PostMessage(c, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(4, 4));
        PostMessage(c, WM_LBUTTONUP, 0, MAKELPARAM(4, 4));
        break;
    case 'G': {
        LOGFONT lf;
        zero(&lf, sizeof lf);
        i = SendMessage(dlg, GETLOGFONT, 0, (LPARAM)(LOGFONT FAR *)&lf);
        wsprintf(buf, "  answered %ld", (long)i);
        line(buf);
        font("asked:", &lf);
        break;
    }
    case 'W': {
        static LOGFONT lf;
        lf = fonts[(int)hex(text)];
        i = SendMessage(dlg, SETLOGFONT, 0, (LPARAM)(LOGFONT FAR *)&lf);
        wsprintf(buf, "  answered %ld", (long)i);
        line(buf);
        break;
    }
    case 'V':
    case 'v': {
        static CHOOSEFONT other;
        LPARAM lp = (LPARAM)hex(text);
        if (kind == 'v') {
            other = cf;
            other.Flags = hex(text);
            lp = (LPARAM)(CHOOSEFONT FAR *)&other;
        }
        i = SendMessage(dlg, SETFLAGS, 0, lp);
        wsprintf(buf, "  answered %08lX, the program's flags %s", (long)i,
            (LPSTR)(cf.Flags == (DWORD)lp ? "are lParam" : "aren't lParam"));
        line(buf);
        break;
    }
    case 'U':
        i = SetWindowLong(dlg, DWL_USER, 0x1234);
        wsprintf(buf, "  it was %d", i != 0);
        line(buf);
        break;
    case 'D':
        windows();
        break;
    case 'L':
        lists();
        break;
    case 'P':
        picture();
        break;
    default:
        PostMessage(GetDlgItem(dlg, kind == 'O' ? IDOK : IDCANCEL), WM_LBUTTONDOWN, MK_LBUTTON,
            MAKELPARAM(4, 4));
        PostMessage(GetDlgItem(dlg, kind == 'O' ? IDOK : IDCANCEL), WM_LBUTTONUP, 0,
            MAKELPARAM(4, 4));
    }
}

static BOOL all;

void CALL tick(HWND w, UINT msg, UINT id, DWORD now)
{
    char text[300];
    RECT r, c;
    HWND top = GetActiveWindow();
    (void)w, (void)msg, (void)id, (void)now;
    if (!top || top == owner || !IsWindowVisible(top))
        return;
    if (!GetDlgItem(top, 0x470)) {
        /* A message box: its text, then its OK. */
        HWND s = GetWindow(top, GW_CHILD);
        GetWindowText(top, text, sizeof text);
        wsprintf(buf, "  box \"%s\", style %08lX", (LPSTR)text, GetWindowLong(top, GWL_STYLE));
        line(buf);
        for (; s; s = GetWindow(s, GW_HWNDNEXT)) {
            GetWindowText(s, text, sizeof text);
            /* An icon's name is FFh and its number. */
            if ((BYTE)text[0] == 0xFF)
                wsprintf(text, "icon %X", (UINT)(BYTE)text[1] | (UINT)(BYTE)text[2] << 8);
            wsprintf(buf, "    %X \"%s\"", (UINT)GetDlgCtrlID(s), (LPSTR)text);
            line(buf);
        }
        PostMessage(top, WM_COMMAND, IDCANCEL, 0);
        PostMessage(top, WM_COMMAND, IDOK, 0);
        return;
    }
    dlg = top;
    if (!shown) {
        shown = TRUE;
        GetWindowText(dlg, text, sizeof text);
        GetWindowRect(dlg, &r);
        GetClientRect(dlg, &c);
        wsprintf(buf, "  dialog \"%s\": style %08lX %08lX at %d,%d size %dx%d client %dx%d focus %X",
            (LPSTR)text, GetWindowLong(dlg, GWL_STYLE), GetWindowLong(dlg, GWL_EXSTYLE), (int)r.left, (int)r.top,
            (int)(r.right - r.left), (int)(r.bottom - r.top), (int)c.right, (int)c.bottom,
            (UINT)GetDlgCtrlID(GetFocus()));
        line(buf);
        if (all)
            windows();
        lists();
        if (cf.Flags & CF_ENABLEHOOK) {
            HWND f = GetFocus();
            wsprintf(buf, "  the focus is %s", (LPSTR)(f == dlg ? "the dialog's"
                : f == owner ? "the owner's" : f ? "a control's" : "nobody's"));
            line(buf);
        }
    } else {
        step();
    }
}

static BOOL takes; /* the hook answers 1 to WM_INITDIALOG: place 9 */

UINT CALL hook(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    char text[100];
    if (msg == WM_INITDIALOG)
        wsprintf(text, "  hook: WM_INITDIALOG, the structure %d, fonts listed %d",
            lp == (LPARAM)(CHOOSEFONT FAR *)&cf,
            (int)SendDlgItemMessage(w, 0x470, CB_GETCOUNT, 0, 0));
    else if (msg == WM_COMMAND && (LOWORD(wp) <= IDCANCEL || LOWORD(wp) == 0x402))
        wsprintf(text, "  hook: WM_COMMAND %d", (int)LOWORD(wp));
    else if (msg == WM_MEASUREITEM || msg == WM_SETFONT || msg == WM_ACTIVATE
        || msg == WM_SETFOCUS || msg == WM_SHOWWINDOW || msg == WM_DESTROY)
        wsprintf(text, "  hook: message %X", msg);
    else
        return 0;
    line(text);
    return eats && msg == WM_COMMAND || takes && msg == WM_INITDIALOG;
}

LRESULT CALL owner_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (help && msg == help) {
        char text[100];
        wsprintf(text, "  owner: help, the dialog %d, the structure %d", (HWND)wp == dlg,
            lp == (LPARAM)(CHOOSEFONT FAR *)&cf);
        line(text);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}


#define SCREEN CF_SCREENFONTS
#define INIT CF_INITTOLOGFONTSTRUCT

static const struct run runs[] = {
    {"plain", SCREEN, 0, 0, 0, "P|X"},
    {"effects", SCREEN | CF_EFFECTS | INIT, 1, 0, 0, "P|O"},
    {"nothing chosen", SCREEN, 0, 0, 0, "O"},
    {"Courier New, Bold, 14", SCREEN | CF_EFFECTS, 0, 0, 0, "FCourier New|SBold|Z14|L|O"},
    {"MS Sans Serif", SCREEN | INIT, 1, 0, 0, "FMS Sans Serif|L|G|O"},
    {"System", SCREEN | INIT, 1, 0, 0, "FSystem|L|O"},
    {"Symbol", SCREEN | INIT, 1, 0, 0, "FSymbol|SItalic|Z72|L|O"},
    {"boxes and color", SCREEN | CF_EFFECTS | INIT, 1, 0, 0, "B410|B411|CBlue|L|G|O"},
    {"boxes from the font", SCREEN | CF_EFFECTS | INIT, 2, 0, 0, "L|O"},
    {"script", SCREEN | INIT, 1, 0, 0, "RGreek|L|FTimes New Roman|L|O"},
    {"typed size 13", SCREEN | INIT, 1, 0, 0, "z13|L|G|O"},
    {"typed size 14", SCREEN | INIT, 1, 0, 0, "z14|L|O"},
    {"typed size 0", SCREEN | INIT, 1, 0, 0, "z0|O|X"},
    {"typed size x", SCREEN | INIT, 1, 0, 0, "zx|O|X"},
    {"typed size 1639", SCREEN | INIT, 1, 0, 0, "z1639|O|X"},
    {"limits 10 to 14, typed 20", SCREEN | CF_LIMITSIZE | INIT, 1, 10, 14, "z20|O|X"},
    {"typed font cou", SCREEN | INIT, 1, 0, 0, "fcou|L|O"},
    {"typed font tahoma", SCREEN | INIT, 1, 0, 0, "ftahoma|L|O"},
    {"typed font Nothing", SCREEN | INIT, 1, 0, 0, "fNothing|L|O|X"},
    {"typed font Nothing, must exist", SCREEN | CF_FORCEFONTEXIST | INIT, 1, 0, 0,
        "fNothing|O|L|X"},
    {"typed style Heavy, must exist", SCREEN | CF_FORCEFONTEXIST | INIT, 1, 0, 0, "sHeavy|O|L|X"},
    {"typed style Heavy", SCREEN | INIT, 1, 0, 0, "sHeavy|O|X"},
    {"a font that isn't there", SCREEN | INIT, 3, 0, 0, "O|X"},
    {"no face, no style, no size selected", SCREEN | INIT | CF_NOFACESEL | CF_NOSTYLESEL
        | CF_NOSIZESEL, 1, 0, 0, "O"},
    {"no script selected", SCREEN | INIT | 0x00800000L, 1, 0, 0, "O"},
    {"help and apply", SCREEN | INIT | CF_SHOWHELP | CF_APPLY, 1, 0, 0, "B40E|B402|X"},
    {"hook", SCREEN | INIT | CF_ENABLEHOOK, 1, 0, 0, "O"},
    {"limited to 10 to 14", SCREEN | CF_LIMITSIZE | INIT, 1, 10, 14, "O"},
    {"limits the wrong way", SCREEN | CF_LIMITSIZE | INIT, 1, 14, 10, "X"},
    {"fixed pitch", SCREEN | CF_FIXEDPITCHONLY, 0, 0, 0, "X"},
    {"fixed pitch, from Arial", SCREEN | CF_FIXEDPITCHONLY | INIT, 1, 0, 0, "O|X"},
    {"TrueType", SCREEN | CF_TTONLY, 0, 0, 0, "X"},
    {"ANSI only, no vector", SCREEN | CF_ANSIONLY | CF_NOVECTORFONTS, 0, 0, 0, "X"},
    {"style by name", SCREEN | CF_USESTYLE | INIT, 1, 0, 0, "SItalic|O"},
    {"no font flags", 0, 0, 0, 0, "X"},
    {"from an empty font", SCREEN | INIT, 0, 0, 0, "O"},
    {"a font given but not to start from", SCREEN, 2, 0, 0, "O"},
    {"boxes from the font, no effects", SCREEN | INIT, 2, 0, 0, "O"},
    {"typed size 10.5", SCREEN | INIT, 1, 0, 0, "z10.5|O|X"},
    {"limits 12 to 14, typed 8", SCREEN | CF_LIMITSIZE | INIT, 1, 12, 14, "z8|O|L|X"},
    {"typed font arial black", SCREEN | INIT, 1, 0, 0, "farial black|L|O"},
    {"typed style italic", SCREEN | INIT, 1, 0, 0, "sitalic|L|O"},
    {"scripts", SCREEN | INIT, 1, 0, 0,
        "RHebrew|L|RArabic|L|RGreek|L|RTurkish|L|RBaltic|L|RCentral European|L|RCyrillic|L|O"},
    {"no simulations", SCREEN | INIT | CF_NOSIMULATIONS, 1, 0, 0, "FMS Sans Serif|L|O"},
    {"the font's script only", SCREEN | INIT | SELECTSCRIPT, 1, 0, 0, "O"},
    {"another color", SCREEN | CF_EFFECTS | INIT, 1, 0x1234, 0, "O"},
    {"System, 16 high", SCREEN | INIT, 4, 0, 0, "O"},
    {"Arial, 20 high", SCREEN | INIT, 5, 0, 0, "O"},
    {"MS Sans Serif, 13 high", SCREEN | INIT, 6, 0, 0, "O"},
    {"style by name, no font given", SCREEN | CF_USESTYLE, 2, 0, 0, "X"},
    {"one script, Greek", SCREEN | INIT | SELECTSCRIPT, 7, 0, 0, "FTimes New Roman|L|O"},
    {"one script, Greek, no font given", SCREEN | SELECTSCRIPT, 7, 0, 0, "FTimes New Roman|L|O"},
    {"the largest limit", SCREEN | CF_LIMITSIZE | INIT, 1, 8, (int)(~0U >> 1), "z1639|O|X"},
    {"LOGFONT set", SCREEN | INIT, 1, 0, 0, "W4|L|W5|L|O"},
    {"LOGFONT set, effects", SCREEN | CF_EFFECTS | INIT, 1, 0, 0, "W2|L|G|O"},
    {"LOGFONT set, an unknown font", SCREEN | INIT, 1, 0, 0, "W3|L|O|X"},
    {"flags set by a pointer", SCREEN | INIT, 1, 0, 0, "v141|X"},
    {"flags set, effects", SCREEN | INIT, 1, 0, 0, "V141|D|L|O"},
    {"flags set, TrueType", SCREEN | INIT, 1, 0, 0, "V40041|L|FCourier New|L|FCourier|L|O"},
    {"flags set, limits", SCREEN | INIT, 1, 10, 12, "V2041|L|FCourier New|L|z14|O|X"},
    {"flags set, must exist", SCREEN | INIT, 1, 0, 0, "V10041|fNothing|O|L|X"},
    {"asked at once", SCREEN | CF_EFFECTS, 2, 0, 0, "Q|X"},
    {"asked after a refusal", SCREEN | INIT | CF_FORCEFONTEXIST | CF_EFFECTS | CF_USESTYLE, 1, 0, 0,
        "CBlue|SItalic|z14|Q|fNothing|O|Q|X"},
    {"font and style unknown, must exist", SCREEN | INIT | CF_FORCEFONTEXIST, 1, 0, 0,
        "fNothing|sHeavy|O|X"},
    {"800h", SCREEN | 0x800L, 0, 0, 0, "X"},
    {"scalable", SCREEN | CF_SCALABLEONLY, 0, 0, 0, "X"},
    {"no vertical fonts", SCREEN | 0x01000000L, 0, 0, 0, "X"},
    {"WYSIWYG", SCREEN | CF_WYSIWYG, 0, 0, 0, "X"},
    {"inactive fonts", SCREEN | 0x02000000L, 0, 0, 0, "X"},
    {"ANSI only", SCREEN | CF_ANSIONLY, 0, 0, 0, "X"},
    {"both", CF_BOTH | INIT, 1, 0, 0, "L|O"},
    {"printer fonts", CF_PRINTERFONTS | INIT, 1, 0, 0, "L|O|X"},
    {"LOGFONT set, Greek", SCREEN | INIT, 1, 0, 0, "W7|L|O"},
    {"LOGFONT set, weights", SCREEN | INIT, 1, 0, 0, "W8|L|W9|L|WA|L|WB|L|O"},
    {"weight 500", SCREEN | INIT, 8, 0, 0, "O"},
    {"weight 600", SCREEN | INIT, 9, 0, 0, "O"},
    {"weight 800", SCREEN | INIT, 10, 0, 0, "O"},
    {"weight 900", SCREEN | INIT, 11, 0, 0, "O"},
    {"Arial Black, 900", SCREEN | INIT, 12, 0, 0, "L|O"},
    {"Arial Black, 400", SCREEN | INIT, 13, 0, 0, "L|O"},
    {"System, 400", SCREEN | INIT, 14, 0, 0, "L|O"},
    {"flags set, no simulations", SCREEN | INIT, 1, 0, 0, "V1041|FMS Sans Serif|L|O"},
    {"flags set, no script", SCREEN | INIT, 1, 0, 0, "V800041|FTimes New Roman|L|O"},
    {"flags set, style by name", SCREEN | INIT, 1, 0, 0, "VC1|SItalic|O"},
    {"flags set, effects off", SCREEN | INIT | CF_EFFECTS, 2, 0, 0, "V41|CBlue|O"},
    {"flags set, the same", SCREEN | INIT, 1, 0, 0, "V41|FCourier|L|O"},
    {"flags set, 20000000h kept", SCREEN | INIT, 1, 0, 0, "V20000041|FCourier|L|O"},
    {"the character set changed", SCREEN | INIT | SELECTSCRIPT, 1, 0, 0,
        "TA1|FTimes New Roman|L|O"},
    {"one script, DEFAULT_CHARSET", SCREEN | INIT | SELECTSCRIPT, 15, 0, 0, "L|O|X"},
    {"one script, OEM_CHARSET", SCREEN | INIT | SELECTSCRIPT, 16, 0, 0, "L|O|X"},
    {"one script, Japanese", SCREEN | INIT | SELECTSCRIPT, 17, 0, 0, "L|O|X"},
    {"DEFAULT_CHARSET", SCREEN | INIT, 15, 0, 0, "L|O"},
    {"OEM_CHARSET", SCREEN | INIT, 16, 0, 0, "L|O"},
    {"Greek", SCREEN | INIT, 7, 0, 0, "L|O"},
    {"Italic, then System", SCREEN | INIT, 1, 0, 0, "SItalic|FSystem|L|FArial|L|O"},
    {"Regular, then System", SCREEN | INIT, 1, 0, 0, "SRegular|FSystem|L|FArial|L|O"},
    {"Greek, then MS Sans Serif", SCREEN | INIT, 1, 0, 0,
        "RGreek|FMS Sans Serif|L|FArial|L|O"},
    {"limits 12 to 14, size cleared", SCREEN | CF_LIMITSIZE | INIT, 1, 12, 14, "z|O|X"},
    {"limits 14 to 20 from 12", SCREEN | CF_LIMITSIZE | INIT, 1, 14, 20, "O|X"},
    {"limits 14 to 20, not started", SCREEN | CF_LIMITSIZE, 1, 14, 20, "O|X"},
    {"Helv", SCREEN | INIT, 18, 0, 0, "L|O|X"},
    {"Tms Rmn", SCREEN | INIT, 19, 0, 0, "L|O|X"},
    {"typed font helv", SCREEN | INIT, 1, 0, 0, "fhelv|L|O|X"},
    {"style Italic by name", SCREEN | CF_USESTYLE, 1, 0, 0, "Q|L|X", "Italic"},
    {"style bold by name", SCREEN | CF_USESTYLE | INIT, 5, 0, 0, "L|O|X", "bold"},
    {"style Heavy by name", SCREEN | CF_USESTYLE | INIT, 5, 0, 0, "L|O|X", "Heavy"},
    {"no style by name", SCREEN | CF_USESTYLE | INIT, 5, 0, 0, "L|O|X", ""},
    {"height -18", SCREEN | INIT, 20, 0, 0, "O"},
    {"height -2000", SCREEN | INIT, 21, 0, 0, "O|X"},
    {"height -1", SCREEN | INIT, 22, 0, 0, "O|X"},
    {"typed size -5", SCREEN | INIT, 1, 0, 0, "z-5|O|X"},
    {"typed size with spaces", SCREEN | INIT, 1, 0, 0, "z 12|O|z12 |O|X"},
    {"typed size 1638", SCREEN | INIT, 1, 0, 0, "z1638|O|X"},
    {"raster fonts", SCREEN | INIT, 1, 0, 0,
        "FMS Serif|L|FSmall Fonts|L|FFixedsys|L|FTerminal|L|O"},
    {"a double click", SCREEN | INIT, 1, 0, 0, "K|X"},
    {"only CBN_SELCHANGE", SCREEN | INIT, 1, 0, 0, "EMS Sans Serif|L|O"},
    {"only CBN_SELENDOK", SCREEN | INIT, 1, 0, 0, "eMS Sans Serif|L|O"},
    {"nothing selected, then chosen", SCREEN | INIT | CF_NOFACESEL | CF_NOSTYLESEL
        | CF_NOSIZESEL, 1, 0, 0, "FArial|SBold|Z14|O"},
    {"limits the wrong way, not started", SCREEN | CF_LIMITSIZE, 1, 14, 10, "X"},
    {"asked with the size x", SCREEN | INIT, 1, 0, 0, "zx|G|X"},
    {"IDABORT", SCREEN | INIT, 1, 0, 0, "I3|X"},
    {"no script selected, windows", SCREEN | INIT | 0x00800000L, 1, 0, 0,
        "D|FTimes New Roman|L|D|O"},
    {"the hook takes OK", SCREEN | INIT | CF_ENABLEHOOK, 1, 0, 0, "Y|O|I3|X"},
    {"what is written when", SCREEN | INIT | CF_EFFECTS, 1, 0, 0,
        "FCourier New|Q|SItalic|Q|RGreek|Q|Z14|Q|CBlue|Q|B411|Q|FSystem|Q|sRegular|Q|G|Q|X"},
    {"what is written when, not started", SCREEN, 1, 0, 0,
        "FCourier New|Q|SItalic|Q|RGreek|Q|Z14|Q|sHeavy|Q|FSystem|Q|L|X"},
    {"LOGFONT set, asked at once", SCREEN | INIT, 1, 0, 0, "W8|Q|FSystem|L|Q|FArial|L|Q|X"},
    {"typed style italic, then System", SCREEN | INIT, 1, 0, 0,
        "sitalic|Q|FSystem|L|FArial|L|X"},
    {"typed style Heavy, then System", SCREEN | INIT, 1, 0, 0, "sHeavy|FSystem|L|FArial|L|X"},
    {"no style selected, then Arial", SCREEN | INIT | CF_NOSTYLESEL, 1, 0, 0,
        "FTimes New Roman|L|FSystem|L|O"},
    {"both, other fonts", CF_BOTH | INIT, 1, 0, 0, "FCourier|L|FMS Sans Serif|L|FSymbol|L|O"},
    {"both, no font", CF_BOTH, 1, 0, 0, "L|X"},
    {"both, raster font's own style", CF_BOTH | INIT, 1, 0, 0,
        "FCourier|SRegular|L|SItalic|L|sHeavy|L|O"},
    {"style bold by name, other font", SCREEN | INIT | CF_USESTYLE, 5, 0, 0,
        "FTimes New Roman|L|Q|X"},
    {"no script, then flags set", SCREEN | INIT | 0x00800000L, 1, 0, 0,
        "V41|FTimes New Roman|L|O"},
    {"limits 10 to 14, size cleared", SCREEN | INIT | CF_LIMITSIZE, 1, 10, 14, "z|O|X"},
    {"a plus before the size", SCREEN | INIT, 1, 0, 0, "z+13|O|X"},
    {"only a minus as the size", SCREEN | INIT, 1, 0, 0, "z-|O|X"},
    {"only a space as the size", SCREEN | INIT, 1, 0, 0, "z |O|X"},
    {"a space after the size", SCREEN | INIT, 1, 0, 0, "z13 |O|X"},
    {"a letter after the size", SCREEN | INIT, 1, 0, 0, "z13x|O|X"},
    {"flags set, no script, windows", SCREEN | INIT, 1, 0, 0, "V800041|D|FSystem|L|O"},
    {"the hook's windows", SCREEN | INIT | CF_ENABLEHOOK, 1, 0, 0, "D|L|X"},
    {"colors, no font", SCREEN, 0, 0, 0, "p444|p470|X"},
    {"colors, Arial", SCREEN | INIT, 1, 0, 0, "p444|p470|X"},
    {"owner at 0,0", SCREEN, 0, 0, 0, "X", NULL, 1},
    {"owner at 60,250", SCREEN, 0, 0, 0, "X", NULL, 2},
    {"no owner", SCREEN, 0, 0, 0, "X", NULL, 3},
    {"owner at 60,250, a font", SCREEN | INIT, 1, 0, 0, "X", NULL, 2},
#ifdef _WIN32
    /* Only the 32-bit program tries it. */
    {"no LOGFONT", SCREEN | INIT, -1, 0, 0, "O"},
#endif
    {"the hook takes the start", SCREEN | INIT | CF_ENABLEHOOK, 1, 0, 0, "L|O", NULL, 9},
    {"apply with a hook", SCREEN | INIT | CF_ENABLEHOOK | CF_APPLY, 1, 0, 0,
        "SItalic|B402|G|L|O", NULL, 9},
    {"DWL_USER used", SCREEN | INIT, 1, 0, 0, "U|FCourier New|L|O|X"},
};

static void result(BOOL ok, LOGFONT FAR *lf)
{
    wsprintf(buf, "  returned %d, error %lX, flags %08lX, points %d, color %06lX, type %04X, style \"%s\"",
        (int)ok, CommDlgExtendedError(), cf.Flags, (int)cf.iPointSize, cf.rgbColors,
        (UINT)cf.nFontType, (LPSTR)cf.lpszStyle);
    line(buf);
    font("LOGFONT", lf);
}

static void probe(void)
{
    static WNDCLASS wc;
    static char style[64];
    static const char *const others[] = {"", "Arial", "Arial Black", "System", "Helv", "Tms Rmn"};
    int i;
    BOOL ok;
    UINT t;
    HWND from;
    FARPROC timer = (FARPROC)tick, hooked = (FARPROC)hook;
#ifndef _WIN32
    timer = MakeProcInstance(timer, self);
    hooked = MakeProcInstance(hooked, self);
#endif
    _lclose(_lcreat(LOG, 0));
    help = RegisterWindowMessage("commdlg_help");
    wc.lpfnWndProc = owner_proc;
    wc.hInstance = self;
    wc.hbrBackground = (HBRUSH)GetStockObject(LTGRAY_BRUSH);
    wc.lpszClassName = "FontOwner";
    RegisterClass(&wc);
    owner = CreateWindow("FontOwner", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 560, 400,
        NULL, NULL, self, NULL);
    /* fonts[0] is empty. */
    fonts[7].lfHeight = -16;
    fonts[7].lfWeight = FW_NORMAL;
    fonts[7].lfCharSet = 161;
    lstrcpy(fonts[7].lfFaceName, "Arial");
    /* The height of the cell, not of the letters. */
    fonts[4].lfHeight = 16;
    fonts[4].lfWeight = FW_BOLD;
    lstrcpy(fonts[4].lfFaceName, "System");
    fonts[5].lfHeight = 20;
    fonts[5].lfWeight = FW_NORMAL;
    lstrcpy(fonts[5].lfFaceName, "Arial");
    fonts[6].lfHeight = 13;
    fonts[6].lfWeight = FW_NORMAL;
    lstrcpy(fonts[6].lfFaceName, "MS Sans Serif");
    fonts[1].lfHeight = -16;
    fonts[1].lfWeight = FW_BOLD;
    fonts[1].lfItalic = 1;
    lstrcpy(fonts[1].lfFaceName, "Arial");
    fonts[2] = fonts[1];
    fonts[2].lfUnderline = 1;
    fonts[2].lfStrikeOut = 1;
    fonts[2].lfWeight = 400;
    fonts[2].lfHeight = 19;
    fonts[2].lfWidth = 5;
    fonts[2].lfEscapement = 900;
    fonts[2].lfPitchAndFamily = 34;
    fonts[3] = fonts[1];
    lstrcpy(fonts[3].lfFaceName, "Nowhere");
    for (i = 8; i < 24; ++i) {
        /* The height, the weight, the character set and the name. */
        static const int rest[16][4] = {{-16, 500, 0, 1}, {-16, 600, 0, 1}, {-16, 800, 0, 1},
            {-16, 900, 0, 1}, {-16, 900, 0, 2}, {-16, 400, 0, 2}, {-13, 400, 0, 3},
            {-16, 400, 1, 1}, {-16, 400, 255, 1}, {-16, 400, 128, 1}, {-13, 400, 0, 4},
            {-13, 400, 0, 5}, {-18, 400, 0, 1}, {-2000, 400, 0, 1}, {-1, 400, 0, 1}, {0, 0, 0, 0}};
        fonts[i].lfHeight = rest[i - 8][0];
        fonts[i].lfWeight = rest[i - 8][1];
        fonts[i].lfCharSet = (BYTE)rest[i - 8][2];
        lstrcpy(fonts[i].lfFaceName, others[rest[i - 8][3]]);
    }
    for (i = 0; i < sizeof runs / sizeof runs[0]; ++i) {
        line(runs[i].name);
        takes = runs[i].place == 9;
        from = owners(takes ? 0 : runs[i].place);
        eats = FALSE;
        given = fonts[runs[i].font < 0 ? 0 : runs[i].font];
        lstrcpy(style, runs[i].style ? runs[i].style : "Bold");
        zero(&cf, sizeof cf);
        cf.lStructSize = sizeof cf;
        cf.hwndOwner = from;
        cf.lpLogFont = runs[i].font < 0 ? NULL : &given;
        cf.Flags = runs[i].flags;
        cf.lpfnHook = (void FAR *)hooked;
        cf.hInstance = self;
        cf.lpszStyle = style;
        cf.nSizeMin = runs[i].min;
        cf.nSizeMax = runs[i].max;
        cf.rgbColors = cf.Flags & CF_EFFECTS && runs[i].min ? runs[i].min : RGB(255, 0, 0);
        at = runs[i].steps;
        shown = FALSE;
        all = i < 2;
        t = SetTimer(NULL, 0, 250, (void FAR *)timer);
        ok = ChooseFont(&cf);
        KillTimer(NULL, t);
        result(ok, &given);
    }
    line("a wrong size");
    cf.Flags = SCREEN;
    cf.lStructSize = 4;
    result(ChooseFont(&cf), &given);
    line("a hook that is none");
    cf.lStructSize = sizeof cf;
    cf.Flags = SCREEN | CF_ENABLEHOOK;
    cf.lpfnHook = NULL;
    result(ChooseFont(&cf), &given);
    for (i = 0x10; i <= 0x40; i += 0x10) {
        wsprintf(buf, "a message box with the icon %X", i);
        line(buf);
        t = SetTimer(NULL, 0, 250, (void FAR *)timer);
        MessageBox(owner, "text", "Font", i);
        KillTimer(NULL, t);
    }
    line("done");
}

#ifdef _WIN32
void start(void)
{
    self = GetModuleHandle(NULL);
    probe();
    ExitProcess(0);
}
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int show)
{
    (void)prev, (void)args, (void)show;
    self = inst;
    probe();
    return 0;
}
#endif
