/* WRAP.EXE: where Rich Edit 1.0 and 2.0 wrap a text at the window's width,
 * for the fonts and sizes of an RTF document. The control has the style and
 * the size of the one that shows MechWarrior 4's licence. Writes
 * C:\PRB\WRAP.TXT: for each document the font that GDI gives for its name,
 * then for each line, up to 400, its first character, the width up to its
 * last one (0 for the last line) and how far down it is. If there is a
 * C:\PRB\FILE.RTF, that comes last, with its size and the lines alone. */
#include <windows.h>
#include <richedit.h>
#include <stdarg.h>
#include <string.h>

static HANDLE out;

static void put(const char *fmt, ...)
{
    char line[900];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    WriteFile(out, line, n, &w, 0);
}

static const char *from;
static LONG left;

static DWORD CALLBACK give(DWORD cookie, LPBYTE to, LONG n, LONG *got)
{
    (void)cookie;
    if (n > left)
        n = left;
    memcpy(to, from, n);
    from += n;
    left -= n;
    *got = n;
    return 0;
}

static const char words[] =
    "The pilot of a machine this large has to plan each turn before it is made. Heat rises with "
    "every shot, falls slowly in the open and faster in water, and at its limit the reactor shuts "
    "down until it is cool again. WATCH THE RADAR: what stands behind a hill, or 1,250 metres "
    "away, doesn't show itself (it may still see you). Jump jets lift 45 tons for about 7 seconds; "
    "\"use them early\" is good advice. If you lose an arm, the weapons in it are gone, and so is "
    "their ammunition.";

/* The place of character `i`. */
static POINT place(HWND e, int two, LONG i)
{
    POINTL p = {0, 0};
    POINT r;
    if (two) {
        DWORD v = (DWORD)SendMessageA(e, EM_POSFROMCHAR, i, 0);
        r.x = (short)LOWORD(v);
        r.y = (short)HIWORD(v);
    } else {
        SendMessageA(e, EM_POSFROMCHAR, (WPARAM)&p, i);
        r.x = p.x;
        r.y = p.y;
    }
    return r;
}

static void lines(HWND e, int two, const char *what)
{
    char b[800];
    LONG n = SendMessageA(e, EM_GETLINECOUNT, 0, 0), i;
    int k = wsprintfA(b, "  %s: %ld lines:", what, n);
    for (i = 0; i < n && i < 400; i++) {
        LONG at = SendMessageA(e, EM_LINEINDEX, i, 0);
        LONG next = i + 1 < n ? SendMessageA(e, EM_LINEINDEX, i + 1, 0) : at + 1;
        POINT a = place(e, two, at), z = place(e, two, next - 1);
        k += wsprintfA(b + k, " %ld(%ld,%ld)", at, z.x - a.x, a.y);
        if (k > 700) {
            put("%s", b);
            k = wsprintfA(b, "   ");
        }
    }
    put("%s", b);
}

static void show(HWND parent, int two, const char *what, const char *rtf, LONG n)
{
    EDITSTREAM s;
    HWND e = CreateWindowExA(0, two ? "RichEdit20A" : "RICHEDIT", "",
                             WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | ES_READONLY |
                                 ES_AUTOVSCROLL | ES_MULTILINE,
                             10, 10, 485, 96, parent, (HMENU)5, GetModuleHandleA(0), 0);
    s.dwCookie = 0;
    s.dwError = 0;
    s.pfnCallback = (EDITSTREAMCALLBACK)give;
    from = rtf;
    left = n;
    SendMessageA(e, EM_STREAMIN, SF_RTF, (LPARAM)&s);
    lines(e, two, what);
    UpdateWindow(e);
    DestroyWindow(e);
}

static void font(const char *name, int family, int half)
{
    HDC dc = GetDC(0);
    HFONT f = CreateFontA(-MulDiv(half, GetDeviceCaps(dc, LOGPIXELSY), 144), 0, 0, 0, 400, 0, 0, 0,
                          ANSI_CHARSET, 0, 0, 0, VARIABLE_PITCH | family, name);
    HGDIOBJ old = SelectObject(dc, f);
    TEXTMETRICA t;
    SIZE z;
    char face[40];
    GetTextMetricsA(dc, &t);
    GetTextFaceA(dc, sizeof face, face);
    GetTextExtentPoint32A(dc, words, 74, &z);
    put("%s %d: %s %ld/%ld/%ld/%ld, 74 characters are %ld", name, half, face, t.tmHeight, t.tmAscent,
        t.tmDescent, t.tmAveCharWidth, z.cx);
    DeleteObject(SelectObject(dc, old));
    ReleaseDC(0, dc);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    static const struct {
        const char *name;
        int family;
        const char *kind;
    } fonts[] = {{"Times", FF_ROMAN, "froman"},
                 {"Times New Roman", FF_ROMAN, "froman"},
                 {"Helvetica", FF_SWISS, "fswiss"},
                 {"Arial", FF_SWISS, "fswiss"},
                 {"MS Sans Serif", FF_SWISS, "fswiss"}};
    static const int sizes[] = {16, 20, 24, 28};
    static char rtf[2000];
    HWND w;
    HANDLE f;
    DWORD n = 0;
    int i, j;
    (void)a, (void)b, (void)c, (void)d;
    out = CreateFileA("C:\\PRB\\WRAP.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    LoadLibraryA("RICHED32.DLL");
    LoadLibraryA("RICHED20.DLL");
    w = CreateWindowExA(0, "STATIC", "wrap", WS_POPUP | WS_VISIBLE, 20, 20, 520, 130, 0, 0, GetModuleHandleA(0), 0);
    for (i = 0; i < 5; i++)
        for (j = 0; j < 4; j++) {
            font(fonts[i].name, fonts[i].family, sizes[j]);
            wsprintfA(rtf, "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\%s\\fprq2\\fcharset0 %s;}}\\pard\\f0\\fs%d ",
                      fonts[i].kind, fonts[i].name, sizes[j]);
            lstrcatA(rtf, words);
            lstrcatA(rtf, "\\par }");
            show(w, 0, "1.0", rtf, lstrlenA(rtf));
            show(w, 1, "2.0", rtf, lstrlenA(rtf));
        }
    f = CreateFileA("C:\\PRB\\FILE.RTF", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        DWORD size = GetFileSize(f, 0);
        char *file = (char *)GlobalAlloc(GMEM_FIXED, size + 1);
        if (file && ReadFile(f, file, size, &n, 0) && n == size) {
            put("FILE.RTF: %lu bytes", size);
            show(w, 0, "1.0", file, size);
            show(w, 1, "2.0", file, size);
        } else {
            put("FILE.RTF can't be read");
        }
        CloseHandle(f);
    }
    put("done");
    CloseHandle(out);
    return 0;
}
