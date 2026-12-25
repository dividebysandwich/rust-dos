/* RICH.EXE: what Rich Edit 1.0 (RICHED32.DLL, "RICHEDIT") and 2.0
 * (RICHED20.DLL, "RichEdit20A") do with an RTF document's font and
 * colors, and with the messages that find and format its characters.
 * Dark Side of the Moon's dialogue shows its choices in one. Writes
 * C:\PRB\RICH.TXT, each line with the file closed after it. */
#include <windows.h>
#include <richedit.h>
#include <stdarg.h>
#include <string.h>

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    HANDLE f;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    f = CreateFileA("C:\\PRB\\RICH.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

static const char *from;

static DWORD CALLBACK give(DWORD cookie, LPBYTE to, LONG n, LONG *got)
{
    LONG left = lstrlenA(from);
    if (n > left)
        n = left;
    memcpy(to, from, n);
    from += n;
    *got = n;
    return 0;
}

static void stream(HWND e, const char *what, const char *rtf, int flags)
{
    EDITSTREAM s;
    LONG r;
    s.dwCookie = 0;
    s.dwError = 0;
    s.pfnCallback = (EDITSTREAMCALLBACK)give;
    from = rtf;
    r = SendMessageA(e, EM_STREAMIN, SF_RTF | flags, (LPARAM)&s);
    put("%s: EM_STREAMIN %ld error %ld length %ld lines %ld", what, r, s.dwError,
        SendMessageA(e, WM_GETTEXTLENGTH, 0, 0), SendMessageA(e, EM_GETLINECOUNT, 0, 0));
}

static void text(HWND e, const char *what)
{
    char t[200], h[600];
    int n = GetWindowTextA(e, t, sizeof t), i, k = 0;
    for (i = 0; i < n; i++)
        if (t[i] < 32)
            k += wsprintfA(h + k, "<%02X>", t[i]);
        else
            h[k++] = t[i];
    h[k] = 0;
    put("%s: text %d [%s]", what, n, h);
}

static void format(HWND e, const char *what, int selection)
{
    CHARFORMATA f;
    LONG r;
    memset(&f, 0xEE, sizeof f);
    f.cbSize = sizeof f;
    f.szFaceName[0] = 0;
    r = SendMessageA(e, EM_GETCHARFORMAT, selection, (LPARAM)&f);
    f.szFaceName[31] = 0;
    put("%s: EM_GETCHARFORMAT(%d) %08lX mask %08lX effects %08lX height %ld offset %ld "
        "color %08lX charset %d pitch %02X [%s]",
        what, selection, r, f.dwMask, f.dwEffects, f.yHeight, f.yOffset, f.crTextColor,
        f.bCharSet, f.bPitchAndFamily, f.szFaceName);
}

static LONG color(HWND e, int range, COLORREF c)
{
    CHARFORMATA f;
    memset(&f, 0, sizeof f);
    f.cbSize = sizeof f;
    f.dwMask = CFM_COLOR;
    f.crTextColor = c;
    return SendMessageA(e, EM_SETCHARFORMAT, range, (LPARAM)&f);
}

static void sel(HWND e, const char *what)
{
    DWORD a = 0xEEEE, b = 0xEEEE;
    CHARRANGE c;
    LONG r = SendMessageA(e, EM_GETSEL, (WPARAM)&a, (LPARAM)&b);
    SendMessageA(e, EM_EXGETSEL, 0, (LPARAM)&c);
    put("%s: EM_GETSEL %08lX %ld-%ld EM_EXGETSEL %ld-%ld type %ld", what, r, a, b, c.cpMin,
        c.cpMax, SendMessageA(e, EM_SELECTIONTYPE, 0, 0));
}

/* The colors in the client area, with how many pixels each has. */
static void pixels(HWND e, const char *what)
{
    COLORREF c[12];
    int n[12], k = 0, x, y, i, top = -1, bottom = -1;
    RECT r;
    HDC dc;
    char s[400];
    UpdateWindow(e);
    pump();
    dc = GetDC(e);
    GetClientRect(e, &r);
    for (y = 0; y < r.bottom; y++)
        for (x = 0; x < r.right; x++) {
            COLORREF p = GetPixel(dc, x, y);
            for (i = 0; i < k && c[i] != p; i++)
                ;
            if (i == k && k < 12) {
                c[k] = p;
                n[k++] = 0;
            }
            if (i < 12)
                n[i]++;
            if (p == RGB(0, 128, 0)) {
                if (top < 0)
                    top = y;
                bottom = y;
            }
        }
    ReleaseDC(e, dc);
    for (i = x = 0; i < k; i++)
        x += wsprintfA(s + x, " %06lX:%d", c[i], n[i]);
    put("%s: pixels%s green rows %d-%d", what, s, top, bottom);
}

static void at(HWND e, int x, int y)
{
    POINTL p;
    p.x = x;
    p.y = y;
    put("  at %d,%d: EM_CHARFROMPOS %08lX", x, y,
        SendMessageA(e, EM_CHARFROMPOS, 0, (LPARAM)&p));
}

static void where(HWND e, int i)
{
    POINTL p;
    LONG r;
    p.x = p.y = -7777;
    r = SendMessageA(e, EM_POSFROMCHAR, (WPARAM)&p, i);
    put("  char %d: EM_POSFROMCHAR(&p) %08lX %ld,%ld line %ld exline %ld", i, r, p.x, p.y,
        SendMessageA(e, EM_LINEFROMCHAR, i, 0), SendMessageA(e, EM_EXLINEFROMCHAR, 0, i));
}

static void range(HWND e, int a, int b)
{
    TEXTRANGEA t;
    char s[100];
    LONG r;
    int i;
    memset(s, 'z', sizeof s);
    s[99] = 0;
    t.chrg.cpMin = a;
    t.chrg.cpMax = b;
    t.lpstrText = s;
    r = SendMessageA(e, EM_GETTEXTRANGE, 0, (LPARAM)&t);
    for (i = 0; s[i]; i++)
        if (s[i] < 32)
            s[i] = '~';
    s[40] = 0;
    put("  EM_GETTEXTRANGE %d-%d %ld [%s]", a, b, r, s);
}

static const char doc[] =
    "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fnil Arial;}{\\f1\\fnil Courier New;}}"
    "{\\colortbl;\\red0\\green128\\blue0;\\red200\\green0\\blue0;}"
    "{\\plain\\adjustright\\f1\\fs36 \\cf1 First line}{\\par}{\\par}"
    "{\\plain\\adjustright\\f1\\fs36 \\cf1 Second}{\\par}{\\par}"
    "{\\plain\\adjustright\\f1\\fs36 \\cf2 Third one}}";

static void control(HWND top, const char *dll, const char *cls)
{
    HWND e;
    HMODULE m = LoadLibraryA(dll);
    LONG r;
    int i;
    char s[200];
    RECT rc;
    put("== %s %s", dll, cls);
    e = CreateWindowExA(0, cls, "", WS_CHILD | WS_VISIBLE | ES_MULTILINE, 10, 10, 355, 180,
                        top, 0, GetModuleHandleA(0), 0);
    pump();
    format(e, "new", 0);
    format(e, "new", 1);
    r = SendMessageA(e, EM_SETBKGNDCOLOR, 0, RGB(255, 255, 224));
    put("EM_SETEVENTMASK %08lX EM_GETEVENTMASK %08lX",
        SendMessageA(e, EM_SETEVENTMASK, 0, ENM_KEYEVENTS | ENM_MOUSEEVENTS),
        SendMessageA(e, EM_GETEVENTMASK, 0, 0));
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "One\r\nTwo three");
    text(e, "plain");
    pixels(e, "plain");
    stream(e, "doc", doc, 0);
    text(e, "doc");
    sel(e, "doc");
    pixels(e, "doc");
    GetClientRect(e, &rc);
    put("client %ld,%ld", rc.right, rc.bottom);
    format(e, "doc", 0);
    format(e, "doc", 1);
    for (i = 0; i < 40; i += (i < 14 ? 1 : 3))
        where(e, i);
    where(e, -1);
    where(e, 500);
    at(e, 0, 0);
    at(e, 5, 5);
    at(e, 30, 10);
    at(e, 200, 10);
    at(e, 350, 10);
    at(e, 30, 40);
    at(e, 30, 70);
    at(e, 5, 130);
    at(e, 350, 130);
    at(e, 30, 175);
    at(e, -5, 10);
    at(e, 30, -5);
    at(e, 400, 10);
    at(e, 30, 200);
    r = SendMessageA(e, EM_CHARFROMPOS, 0, MAKELONG(30, 10));
    put("  packed 30,10: EM_CHARFROMPOS %08lX", r);
    range(e, 0, 5);
    range(e, 6, 18);
    range(e, 10, 500);
    range(e, 0, -1);
    range(e, 5, 5);
    /* Highlight a part, as the game does with the line under the pointer. */
    put("EM_SETSEL %08lX", SendMessageA(e, EM_SETSEL, 0, 10));
    sel(e, "0-10");
    format(e, "0-10", 1);
    put("EM_SETCHARFORMAT %08lX", color(e, SCF_SELECTION, RGB(0, 0, 200)));
    format(e, "0-10 blue", 1);
    pixels(e, "selected without the focus");
    put("EM_HIDESELECTION(0) %08lX", SendMessageA(e, EM_HIDESELECTION, 0, 0));
    pixels(e, "EM_HIDESELECTION(0)");
    put("style %08lX", GetWindowLongA(e, GWL_STYLE));
    put("EM_HIDESELECTION(1) %08lX", SendMessageA(e, EM_HIDESELECTION, 1, 0));
    pixels(e, "EM_HIDESELECTION(1)");
    put("EM_HIDESELECTION(0, 1) %08lX", SendMessageA(e, EM_HIDESELECTION, 0, 1));
    pixels(e, "EM_HIDESELECTION(0, 1)");
    put("style %08lX", GetWindowLongA(e, GWL_STYLE));
    put("EM_HIDESELECTION(1, 1) %08lX", SendMessageA(e, EM_HIDESELECTION, 1, 1));
    pixels(e, "EM_HIDESELECTION(1, 1)");
    put("style %08lX", GetWindowLongA(e, GWL_STYLE));
    SetFocus(e);
    pixels(e, "with the focus, hidden");
    put("EM_HIDESELECTION(0) %08lX", SendMessageA(e, EM_HIDESELECTION, 0, 0));
    pixels(e, "with the focus, shown");
    SetFocus(top);
    SendMessageA(e, EM_SETSEL, 2, 20);
    format(e, "2-20", 1);
    memset(s, 'z', sizeof s);
    r = SendMessageA(e, EM_GETSELTEXT, 0, (LPARAM)s);
    s[60] = 0;
    for (i = 0; s[i]; i++)
        if (s[i] < 32)
            s[i] = '~';
    put("EM_GETSELTEXT %ld [%s]", r, s);
    SendMessageA(e, EM_SETSEL, -1, 0);
    sel(e, "EM_SETSEL(-1, 0)");
    SendMessageA(e, EM_SETSEL, 4, 4);
    format(e, "4-4", 1);
    put("empty selection: EM_SETCHARFORMAT %08lX", color(e, SCF_SELECTION, RGB(9, 9, 9)));
    format(e, "4-4 set", 1);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "new");
    SendMessageA(e, EM_SETSEL, 4, 7);
    format(e, "put in", 1);
    put("SCF_ALL: EM_SETCHARFORMAT %08lX", color(e, SCF_ALL, RGB(7, 7, 7)));
    format(e, "all", 1);
    put("default: EM_SETCHARFORMAT %08lX", color(e, 0, RGB(5, 5, 5)));
    format(e, "default set", 0);
    format(e, "default set", 1);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "Plain again");
    SendMessageA(e, EM_SETSEL, 0, 3);
    format(e, "WM_SETTEXT after", 1);
    text(e, "WM_SETTEXT after");
    stream(e, "in the selection", doc, SFF_SELECTION);
    text(e, "in the selection");
    SendMessageA(e, EM_SETSEL, 0, 3);
    format(e, "first of it", 1);
    r = SendMessageA(e, WM_GETTEXTLENGTH, 0, 0);
    SendMessageA(e, EM_SETSEL, r - 3, r);
    format(e, "last of it", 1);
    /* WM_SETFONT on a formatted text. */
    SendMessageA(e, WM_SETFONT, (WPARAM)GetStockObject(ANSI_VAR_FONT), 1);
    SendMessageA(e, EM_SETSEL, 0, 3);
    format(e, "WM_SETFONT", 1);
    format(e, "WM_SETFONT", 0);
    put("WM_GETFONT is the font: %d",
        (HFONT)SendMessageA(e, WM_GETFONT, 0, 0) == GetStockObject(ANSI_VAR_FONT));
    DestroyWindow(e);
    pump();
    FreeLibrary(m);
}

/* The format of the character at i, and where it is. */
static void one(HWND e, int v2, int i)
{
    CHARFORMATA f;
    POINTL p;
    LONG r;
    memset(&f, 0, sizeof f);
    f.cbSize = sizeof f;
    SendMessageA(e, EM_SETSEL, i, i + 1);
    SendMessageA(e, EM_GETCHARFORMAT, 1, (LPARAM)&f);
    p.x = p.y = 0;
    if (!v2) {
        SendMessageA(e, EM_POSFROMCHAR, (WPARAM)&p, i);
    } else {
        r = SendMessageA(e, EM_POSFROMCHAR, i, 0);
        p.x = LOWORD(r);
        p.y = HIWORD(r);
    }
    put("  char %d at %ld,%ld: effects %08lX height %ld offset %ld color %06lX charset %d "
        "pitch %02X [%s]",
        i, p.x, p.y, f.dwEffects, f.yHeight, f.yOffset, f.crTextColor, f.bCharSet,
        f.bPitchAndFamily, f.szFaceName);
}

static const struct {
    const char *name, *rtf;
    int chars;
} docs[] = {
    {"no font table", "{\\rtf1 a\\par b\\par c}", 1},
    {"f0 without fs", "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0 a\\par b\\par c}", 1},
    {"deff0 alone", "{\\rtf1\\deff0{\\fonttbl{\\f0 Arial;}}a\\par b\\par c}", 1},
    {"pard plain", "{\\rtf1\\deff0{\\fonttbl{\\f0 Arial;}}\\pard\\plain a\\par b\\par c}", 1},
    {"plain f0", "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\plain\\f0 a\\par b\\par c}", 1},
    {"fs alone", "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\fs40 a\\par b\\par c}", 1},
    {"a font that isn't there",
     "{\\rtf1{\\fonttbl{\\f0\\fswiss\\fcharset0 Nosuch;}}\\f0\\fs40 a\\par b\\par c}", 1},
    {"a font number that isn't there",
     "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f7\\fs40 a\\par b\\par c}", 1},
    {"styles",
     "{\\rtf1{\\fonttbl{\\f0 Arial;}{\\f1\\froman\\fcharset0\\fprq2 Times New Roman;}}\\f0\\fs20 "
     "\\b a\\b0\\i b\\i0\\ul c\\ulnone\\strike d\\strike0\\b\\i e\\plain f\\f1 g\\up6 h\\up0\\dn6 "
     "i}", 9},
    {"two sizes on a line",
     "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0\\fs20 a\\fs60 b\\fs20 c\\par d}", 6},
    {"a line of one size, ended in another",
     "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0\\fs20 a\\fs60\\par\\fs20 b}", 4},
    {"caps and nested groups",
     "{\\rtf1{\\fonttbl{\\f0 Arial;}{\\f1{\\*\\panose 020b}Courier New{\\*\\falt Arial};}}"
     "\\f0\\fs24 a{\\f1\\b b}c}", 3},
};

static void fonts(HWND top, const char *dll, const char *cls, int v2)
{
    HMODULE m = LoadLibraryA(dll);
    HWND e = CreateWindowExA(0, cls, "", WS_CHILD | WS_VISIBLE | ES_MULTILINE, 10, 10, 355,
                             180, top, 0, GetModuleHandleA(0), 0);
    int i, k, n;
    put("== fonts, %s", cls);
    for (i = 0; i < (int)(sizeof docs / sizeof docs[0]); i++) {
        stream(e, docs[i].name, docs[i].rtf, 0);
        n = GetWindowTextLengthA(e);
        for (k = 0; k < (docs[i].chars == 1 ? n : docs[i].chars); k++)
            one(e, v2, k);
    }
    /* A control with a font of its own. */
    SendMessageA(e, WM_SETFONT, (WPARAM)GetStockObject(ANSI_VAR_FONT), 1);
    for (i = 0; i < 6; i++) {
        put("WM_SETFONT before");
        stream(e, docs[i].name, docs[i].rtf, 0);
        one(e, v2, 0);
    }
    /* The selection as the focus comes and goes. */
    stream(e, "focus", doc, 0);
    SendMessageA(e, EM_SETSEL, 0, 10);
    pixels(e, "before any focus");
    SetFocus(e);
    pixels(e, "focus");
    put("EM_HIDESELECTION(1) %08lX", SendMessageA(e, EM_HIDESELECTION, 1, 0));
    pixels(e, "focus, hidden");
    SetFocus(top);
    pixels(e, "focus gone");
    SetFocus(e);
    pixels(e, "focus back");
    SetFocus(top);
    pixels(e, "focus gone again");
    SendMessageA(e, EM_SETSEL, 0, 5);
    pixels(e, "another selection");
    DestroyWindow(e);
    pump();
    FreeLibrary(m);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASSA wc;
    HWND top;
    memset(&wc, 0, sizeof wc);
    DeleteFileA("C:\\PRB\\RICH.TXT");
    put("GetVersion %08lX", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "RichPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(WS_EX_TOPMOST, "RichPrb", "rich", WS_POPUP | WS_VISIBLE, 0, 0, 420,
                          240, 0, 0, inst, 0);
    SetForegroundWindow(top);
    SetFocus(top);
    pump();
    control(top, "RICHED32.DLL", "RICHEDIT");
    control(top, "RICHED20.DLL", "RichEdit20A");
    fonts(top, "RICHED32.DLL", "RICHEDIT", 0);
    fonts(top, "RICHED20.DLL", "RichEdit20A", 1);
    put("done");
    return 0;
}
