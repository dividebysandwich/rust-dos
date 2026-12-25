/* CHANGE.EXE: how the formats of Rich Edit 1.0 and 2.0's characters go on
 * as the text and the control's own format change: EM_SETCHARFORMAT of new
 * text and of an empty selection, EM_REPLACESEL, typing, WM_SETTEXT and
 * undo, what that does to EM_SETRECT's rectangle and the margins, and RTF
 * without a font table or with a font's name in hex. Writes
 * C:\PRB\CHANGE.TXT, each line with the file closed after it. */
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
    f = CreateFileA("C:\\PRB\\CHANGE.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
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

static void place(HWND e, const char *what)
{
    RECT r;
    SetRectEmpty(&r);
    SendMessageA(e, EM_GETRECT, 0, (LPARAM)&r);
    put("%s: EM_GETRECT %d,%d-%d,%d margins %08lX", what, r.left, r.top, r.right, r.bottom,
        SendMessageA(e, EM_GETMARGINS, 0, 0));
}

static const char three[] = "{\\rtf1{\\fonttbl{\\f0 Arial;}{\\f1 Courier New;}}"
                            "{\\colortbl;\\red1\\green0\\blue0;\\red2\\green0\\blue0;}"
                            "\\f0\\fs20\\cf1 abc\\f1\\fs40\\cf2 def\\plain\\f0\\fs20\\b ghi}";

static void type(HWND e, const char *s)
{
    for (; *s; s++)
        SendMessageA(e, WM_CHAR, *s, 1);
}

static HWND make(HWND top, const char *cls, DWORD style)
{
    return CreateWindowExA(0, cls, "", WS_CHILD | WS_VISIBLE | ES_MULTILINE | style, 10, 10, 355,
                           180, top, 0, GetModuleHandleA(0), 0);
}

static void bar(HWND e, const char *what)
{
    int a = -1, b = -1;
    GetScrollRange(e, SB_VERT, &a, &b);
    put("%s: bar %d range %d-%d", what, (GetWindowLongA(e, GWL_STYLE) & WS_VSCROLL) != 0, a, b);
}

static void control(HWND top, const char *dll, const char *cls)
{
    HMODULE m = LoadLibraryA(dll);
    HWND e = make(top, cls, 0);
    RECT r;
    int i;
    put("== %s", cls);
    stream(e, "three", three, 0);
    all(e, "three");
    /* The format of new text. */
    SendMessageA(e, EM_SETSEL, 1, 2);
    put("default color: %08lX", color(e, 0, 5));
    all(e, "default color");
    stream(e, "three", three, 0);
    SendMessageA(e, EM_SETSEL, 7, 7);
    size(e, 0, 30);
    all(e, "default size, caret");
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "X");
    all(e, "default size, X put in at 7");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "new");
    all(e, "WM_SETTEXT after");
    /* What is put in place of text, or between it. */
    for (i = 0; i < 6; i++) {
        static const int from[] = {2, 3, 0, 3, 9, 6}, to[] = {5, 6, 0, 3, 9, 6};
        char s[40];
        wsprintfA(s, "%d-%d gives way", from[i], to[i]);
        stream(e, "three", three, 0);
        SendMessageA(e, EM_SETSEL, from[i], to[i]);
        SendMessageA(e, EM_REPLACESEL, 1, (LPARAM) "XY");
        all(e, s);
        SendMessageA(e, EM_UNDO, 0, 0);
        all(e, "undone");
        stream(e, "three", three, 0);
        SendMessageA(e, EM_SETSEL, from[i], to[i]);
        type(e, "XY");
        all(e, "typed");
    }
    /* An empty selection's format. */
    stream(e, "three", three, 0);
    SendMessageA(e, EM_SETSEL, 2, 2);
    put("empty: %08lX", color(e, SCF_SELECTION, 9));
    size(e, SCF_SELECTION, 40);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    type(e, "Z");
    all(e, "empty, put in and typed");
    stream(e, "three", three, 0);
    SendMessageA(e, EM_SETSEL, 2, 2);
    color(e, SCF_SELECTION, 9);
    type(e, "XY");
    all(e, "empty, typed");
    stream(e, "three", three, 0);
    SendMessageA(e, EM_SETSEL, 2, 2);
    color(e, SCF_SELECTION, 9);
    SendMessageA(e, EM_SETSEL, 5, 5);
    SendMessageA(e, EM_SETSEL, 2, 2);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    all(e, "empty, gone elsewhere and back");
    stream(e, "three", three, 0);
    SendMessageA(e, EM_SETSEL, 9, 9);
    color(e, SCF_SELECTION, 9);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    SendMessageA(e, EM_SETSEL, 11, 11);
    color(e, SCF_SELECTION, 8);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "Z");
    all(e, "appended");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "");
    color(e, SCF_SELECTION, 7);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    all(e, "empty control, SCF_SELECTION");
    format(e, "empty control, SCF_SELECTION", 0);
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "ab");
    all(e, "WM_SETTEXT after");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "");
    color(e, SCF_ALL, 6);
    SendMessageA(e, EM_REPLACESEL, 0, (LPARAM) "XY");
    all(e, "empty control, SCF_ALL");
    /* RTF whose font table is missing, or has names in hex. */
    stream(e, "no table", "{\\rtf1\\b\\fs40 ab\\b0\\i c\\plain d}", 0);
    all(e, "no table");
    stream(e, "hex", "{\\rtf1{\\fonttbl{\\f0 \\'43ourier\\'20New;}}\\f0\\fs20 a}", 0);
    SendMessageA(e, EM_SETSEL, 0, 1);
    format(e, "hex", 1);
    /* Sizes no font has. */
    for (i = 0; i < 4; i++) {
        static const int points[] = {0, -10, 5000, 0x6000000};
        size(e, SCF_ALL, points[i]);
        format(e, "a size", 1);
    }
    DestroyWindow(e);
    /* The rectangle and the margins. */
    e = make(top, cls, 0);
    place(e, "new");
    SetRect(&r, 20, 30, 200, 150);
    SendMessageA(e, EM_SETRECT, 0, (LPARAM)&r);
    place(e, "EM_SETRECT");
    size(e, 0, 30);
    place(e, "default size, no text");
    size(e, SCF_ALL, 20);
    place(e, "SCF_ALL size, no text");
    SendMessageA(e, WM_SETFONT, (WPARAM)GetStockObject(ANSI_VAR_FONT), 1);
    place(e, "WM_SETFONT");
    SendMessageA(e, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, MAKELONG(12, 14));
    place(e, "EM_SETMARGINS");
    size(e, 0, 30);
    place(e, "default size after it");
    DestroyWindow(e);
    /* A scroll bar as the text's formats change. */
    e = make(top, cls, WS_VSCROLL);
    bar(e, "new");
    SendMessageA(e, WM_SETTEXT, 0, (LPARAM) "a\r\nb\r\nc\r\nd\r\ne");
    bar(e, "five lines");
    size(e, SCF_ALL, 60);
    bar(e, "five lines at 60 points");
    size(e, SCF_ALL, 8);
    bar(e, "five lines at 8 points");
    stream(e, "tall", "{\\rtf1{\\fonttbl{\\f0 Arial;}}\\f0\\fs120 a\\par b\\par c\\par d}", 0);
    bar(e, "tall");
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
    DeleteFileA("C:\\PRB\\CHANGE.TXT");
    put("GetVersion %08lX", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "ChgPrb";
    RegisterClassA(&wc);
    top = CreateWindowExA(WS_EX_TOPMOST, "ChgPrb", "rich", WS_POPUP | WS_VISIBLE, 0, 0, 420,
                          240, 0, 0, inst, 0);
    SetForegroundWindow(top);
    SetFocus(top);
    pump();
    control(top, "RICHED32.DLL", "RICHEDIT");
    control(top, "RICHED20.DLL", "RichEdit20A");
    put("done");
    return 0;
}
