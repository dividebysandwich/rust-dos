/* EDGE.EXE: the answers and formats of Rich Edit 1.0 and 2.0 in the cases
 * that RICH.EXE and CHANGE.EXE leave open: ranges of an empty text or past
 * its end, a selection of several formats, WM_SETFONT after WM_SETTEXT,
 * RTF without a font table, characters moved up and down, Unicode from
 * EM_STREAMOUT, and controls of one line. Writes C:\PRB\EDGE.TXT, each
 * line with the file closed after it. */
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
    f = CreateFileA("C:\\PRB\\EDGE.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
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


/* Each character's format, in short: size in points and font effects,
 * the first letter of its font and its color. */
static void all(HWND e, const char *what)
{
    char t[80], line[590];
    int n = GetWindowTextA(e, t, sizeof t), i, k;
    CHARFORMATA f;
    CHARRANGE was;
    SendMessageA(e, EM_EXGETSEL, 0, (LPARAM)&was);
    k = wsprintfA(line, "%s:", what);
    for (i = 0; i < n && k < 540; i++) {
        SendMessageA(e, EM_SETSEL, i, i + 1);
        memset(&f, 0, sizeof f);
        f.cbSize = sizeof f;
        SendMessageA(e, EM_GETCHARFORMAT, 1, (LPARAM)&f);
        k += wsprintfA(line + k, " %c%ld%c%lX.%lX", t[i] < 32 ? '~' : t[i], f.yHeight / 20,
                       f.szFaceName[0], f.dwEffects & 0x4000000F, f.crTextColor);
    }
    SendMessageA(e, EM_EXSETSEL, 0, (LPARAM)&was);
    put("%s", line);
}

static LONG size(HWND e, int range, int points)
{
    CHARFORMATA f;
    memset(&f, 0, sizeof f);
    f.cbSize = sizeof f;
    f.dwMask = CFM_SIZE;
    f.yHeight = points * 20;
    return SendMessageA(e, EM_SETCHARFORMAT, range, (LPARAM)&f);
}

static const char three[] = "{\\rtf1{\\fonttbl{\\f0 Arial;}{\\f1 Courier New;}}"
                            "{\\colortbl;\\red1\\green0\\blue0;\\red2\\green0\\blue0;}"
                            "\\f0\\fs20\\cf1 abc\\f1\\fs40\\cf2 def\\plain\\f0\\fs20\\b ghi}";

/* EM_GETTEXTRANGE into a buffer full of z. */
static void range(HWND e, int a, int b)
{
    char s[24];
    TEXTRANGEA t;
    LONG r;
    memset(s, 'z', sizeof s);
    s[23] = 0;
    t.chrg.cpMin = a;
    t.chrg.cpMax = b;
    t.lpstrText = s;
    r = SendMessageA(e, EM_GETTEXTRANGE, 0, (LPARAM)&t);
    put("  EM_GETTEXTRANGE %d-%d %ld [%s]", a, b, r, s);
}

/* The format of a selection, given from either end. */
static void mixed(HWND e, int a, int b)
{
    char s[40];
    SendMessageA(e, EM_SETSEL, a, b);
    wsprintfA(s, "selection %d-%d", a, b);
    format(e, s, 1);
}

static BYTE took[200];
static int calls, count;

static DWORD CALLBACK take(DWORD cookie, LPBYTE at, LONG n, LONG *got)
{
    calls++;
    if (count + n <= (int)sizeof took)
        memcpy(took + count, at, n);
    count += n;
    *got = n;
    return 0;
}

static void out(HWND e, const char *what, int flags)
{
    EDITSTREAM s;
    char hex[200];
    int i, k = 0;
    LONG r;
    s.dwCookie = 0;
    s.dwError = 0;
    s.pfnCallback = take;
    calls = count = 0;
    r = SendMessageA(e, EM_STREAMOUT, flags, (LPARAM)&s);
    hex[0] = 0;
    for (i = 0; i < count && i < 24; i++)
        k += wsprintfA(hex + k, " %02X", took[i]);
    put("%s: EM_STREAMOUT %X %ld error %lX calls %d bytes %d:%s", what, flags, r, s.dwError, calls,
        count, hex);
}

/* Where characters are, both ways a rich edit can answer. */
static void where(HWND e, const char *what, int n)
{
    char line[400];
    int i, k = wsprintfA(line, "%s: places", what);
    for (i = 0; i < n; i++) {
        POINTL p;
        LONG r;
        p.x = p.y = -99;
        r = SendMessageA(e, EM_POSFROMCHAR, (WPARAM)&p, i);
        k += wsprintfA(line + k, " %d:%ld,%ld", i, p.x, p.y);
        if (p.x == -99) {
            r = SendMessageA(e, EM_POSFROMCHAR, i, 0);
            k += wsprintfA(line + k, "(%d,%d)", (short)LOWORD(r), (short)HIWORD(r));
        }
    }
    put("%s", line);
}

static HWND make(HWND top, const char *cls, DWORD style)
{
    return CreateWindowExA(0, cls, "", WS_CHILD | WS_VISIBLE | style, 10, 10, 355, 180, top, 0,
                           GetModuleHandleA(0), 0);
}

static void control(HWND top, const char *dll, const char *cls)
{
    HMODULE m = LoadLibraryA(dll);
    HWND e = make(top, cls, ES_MULTILINE);
    put("== %s", cls);
    range(e, 0, 0);
    range(e, 0, 499);
    range(e, 0, -1);
    range(e, 3, 9);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "abc");
    range(e, 3, 9);
    range(e, 5, 9);
    range(e, 3, 3);
    range(e, 0, 499);
    DestroyWindow(e);
    /* The answers of an empty control. */
    e = make(top, cls, ES_MULTILINE);
    put("empty: SCF_SELECTION %ld", color(e, SCF_SELECTION, 5));
    put("empty: SCF_ALL %ld", color(e, SCF_ALL, 6));
    put("empty: 0 %ld", color(e, 0, 7));
    put("empty: SCF_SELECTION size %ld", size(e, SCF_SELECTION, 20));
    put("empty: SCF_ALL size %ld", size(e, SCF_ALL, 22));
    put("empty: 0 size %ld", size(e, 0, 24));
    put("empty: EM_SETSEL %ld", SendMessageA(e, EM_SETSEL, 0, 0));
    DestroyWindow(e);
    /* The format of a mixed selection. */
    e = make(top, cls, ES_MULTILINE);
    stream(e, "three", three, 0);
    put("EM_SETSEL %ld", SendMessageA(e, EM_SETSEL, 1, 2));
    mixed(e, 0, 5);
    mixed(e, 5, 0);
    mixed(e, 3, 9);
    mixed(e, 0, 9);
    mixed(e, 2, 4);
    mixed(e, 0, -1);
    mixed(e, 0, 3);
    DestroyWindow(e);
    /* WM_SETFONT with text that never had a format of its own. */
    e = make(top, cls, ES_MULTILINE);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "abc");
    all(e, "WM_SETTEXT");
    SendMessageA(e, WM_SETFONT, (WPARAM)GetStockObject(ANSI_FIXED_FONT), 1);
    all(e, "WM_SETFONT after WM_SETTEXT");
    format(e, "WM_SETFONT after WM_SETTEXT", 0);
    SendMessageA(e, EM_SETSEL, 3, 3);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    all(e, "put in at the end");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "new");
    all(e, "WM_SETTEXT again");
    DestroyWindow(e);
    /* What a format of all the text does to new text. */
    e = make(top, cls, ES_MULTILINE);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "abc");
    color(e, SCF_ALL, 6);
    size(e, SCF_ALL, 20);
    format(e, "SCF_ALL", 0);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "new");
    all(e, "SCF_ALL, then WM_SETTEXT");
    SendMessageA(e, EM_SETSEL, 0, -1);
    color(e, SCF_SELECTION, 7);
    format(e, "all selected", 0);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    all(e, "all selected, then EM_REPLACESEL");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "new");
    all(e, "all selected, then WM_SETTEXT");
    DestroyWindow(e);
    /* RTF without a font table. */
    e = make(top, cls, ES_MULTILINE);
    stream(e, "no table, new control", "{\\rtf1 ab\\b\\fs40 cd\\plain ef}", 0);
    all(e, "no table, new control");
    SendMessageA(e, WM_SETFONT, (WPARAM)GetStockObject(ANSI_FIXED_FONT), 1);
    color(e, 0, 5);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "xyz");
    all(e, "new text");
    SendMessageA(e, EM_SETSEL, 0, 1);
    color(e, SCF_SELECTION, 6);
    size(e, SCF_SELECTION, 14);
    stream(e, "no table", "{\\rtf1 ab\\b\\fs40 cd\\plain ef}", 0);
    all(e, "no table, after a first character of color 6 at 14 points");
    DestroyWindow(e);
    /* Lines with characters moved up and down, and of several sizes. */
    e = make(top, cls, ES_MULTILINE);
    stream(e, "up and down",
           "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0\\fs20 a\\par\\up20 b\\par\\up0 c\\par\\dn20 d\\par"
           "\\dn0 e\\par f\\up20 g\\up0 h\\par i}",
           0);
    where(e, "up and down", GetWindowTextLengthA(e));
    stream(e, "sizes", "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0\\fs20 a\\fs60 b\\fs20 c\\par d}", 0);
    where(e, "sizes", GetWindowTextLengthA(e));
    out(e, "Unicode", SF_TEXT | 0x10);
    out(e, "ANSI", SF_TEXT);
    DestroyWindow(e);
    /* A control of one line. */
    e = make(top, cls, 0);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "abcdef");
    SendMessageA(e, EM_SETSEL, 1, 3);
    put("one line: SCF_SELECTION color %ld", color(e, SCF_SELECTION, 5));
    all(e, "one line, color");
    put("one line: SCF_SELECTION size %ld", size(e, SCF_SELECTION, 20));
    all(e, "one line, size");
    put("one line: SCF_ALL size %ld", size(e, SCF_ALL, 16));
    all(e, "one line, all");
    put("one line: 0 size %ld", size(e, 0, 14));
    all(e, "one line, new");
    stream(e, "one line", three, 0);
    all(e, "one line, streamed");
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
    DeleteFileA("C:\\PRB\\EDGE.TXT");
    put("GetVersion %08lX", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "EdgPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(WS_EX_TOPMOST, "EdgPrb", "rich", WS_POPUP | WS_VISIBLE, 0, 0, 420,
                          240, 0, 0, inst, 0);
    SetForegroundWindow(top);
    SetFocus(top);
    pump();
    control(top, "RICHED32.DLL", "RICHEDIT");
    control(top, "RICHED20.DLL", "RichEdit20A");
    put("done");
    return 0;
}
