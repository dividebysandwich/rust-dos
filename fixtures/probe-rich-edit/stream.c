/* STREAM.EXE: what EM_STREAMOUT gives the program's callback in Rich Edit
 * 1.0 (RICHED32.DLL, "RICHEDIT") and 2.0 (RICHED20.DLL, "RichEdit20A").
 * Dark Side of the Moon reads the name of a saved game that way. Writes
 * C:\PRB\STREAM.TXT, each line with the file closed after it. */
#include <windows.h>
#include <richedit.h>
#include <stdarg.h>
#include <string.h>

static void put(const char *fmt, ...)
{
    char line[1000];
    DWORD w;
    HANDLE f;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    line[n++] = 13;
    line[n++] = 10;
    f = CreateFileA("C:\\PRB\\STREAM.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

static struct {
    int calls, shown;
    LONG total;
    int fail_at;       /* the call that gives 77, from 1 */
    int accept;        /* what goes in *took: -1 all, else that number */
} st;

static DWORD CALLBACK take(DWORD cookie, LPBYTE p, LONG n, LONG *took)
{
    char s[400];
    int i, o = 0;
    st.calls++;
    for (i = 0; i < n && o < 330; i++) {
        if (p[i] < 32 || p[i] > 126)
            o += wsprintfA(s + o, "<%02X>", p[i]);
        else
            s[o++] = p[i];
    }
    s[o] = 0;
    if (st.shown++ < 6)
        put("    call %d: cookie %ld, %ld bytes, *took %ld: %s", st.calls, cookie, n, *took,
            n > 300 ? "(long)" : s);
    st.total += n;
    /* Taking nothing makes it ask for ever. */
    *took = st.accept < 0 || (st.accept == 0 && st.calls > 5) ? n : st.accept;
    return st.calls == st.fail_at ? 77 : 0;
}

static void out(HWND e, const char *what, WPARAM format, int fail_at, int accept)
{
    EDITSTREAM s;
    LONG r;
    memset(&st, 0, sizeof st);
    st.fail_at = fail_at;
    st.accept = accept;
    s.dwCookie = 5;
    s.dwError = 99;
    s.pfnCallback = (EDITSTREAMCALLBACK)take;
    put("  %s, format %04X, error at %d, takes %d", what, format, fail_at, accept);
    r = SendMessageA(e, EM_STREAMOUT, format, (LPARAM)&s);
    put("    = %ld, dwError %ld, %d calls, %ld bytes", r, s.dwError, st.calls, st.total);
}

static void one(HWND top, const char *dll, const char *cls, DWORD style)
{
    static char big[10001];
    HMODULE m = LoadLibraryA(dll);
    HWND e = CreateWindowExA(0, cls, "", WS_CHILD | WS_VISIBLE | style, 10, 10, 300, 150, top, 0,
                             GetModuleHandleA(0), 0);
    CHARRANGE c;
    int i;
    put("== %s %s style %lX", dll, cls, style);
    out(e, "empty", SF_TEXT, 0, -1);
    SetWindowTextA(e, "POLISH");
    out(e, "POLISH", SF_TEXT, 0, -1);
    out(e, "POLISH", SF_TEXT | SFF_SELECTION, 0, -1);
    out(e, "POLISH", 0, 0, -1);
    out(e, "POLISH", SF_TEXTIZED, 0, -1);
    out(e, "POLISH", SF_RTF, 0, -1);
    out(e, "POLISH", SF_TEXT | SF_RTF, 0, -1);
    out(e, "POLISH", SF_TEXT, 1, -1);
    out(e, "POLISH", SF_TEXT, 1, 0);
    out(e, "POLISH", SF_TEXT, 0, 0);
    out(e, "POLISH", SF_TEXT, 0, 2);
    out(e, "POLISH", SF_TEXT, 0, 9);
    c.cpMin = 1;
    c.cpMax = 4;
    SendMessageA(e, EM_EXSETSEL, 0, (LPARAM)&c);
    out(e, "1 to 4", SF_TEXT | SFF_SELECTION, 0, -1);
    out(e, "1 to 4", SF_TEXT, 0, -1);
    SetWindowTextA(e, "one\r\ntwo\tand\r\n\r\nfour\xE9");
    out(e, "lines", SF_TEXT, 0, -1);
    out(e, "lines", SF_TEXTIZED, 0, -1);
    c.cpMin = 0;
    c.cpMax = -1;
    SendMessageA(e, EM_EXSETSEL, 0, (LPARAM)&c);
    out(e, "all lines", SF_TEXT | SFF_SELECTION, 0, -1);
    for (i = 0; i < 10000; i++)
        big[i] = i % 100 == 98 ? 13 : i % 100 == 99 ? 10 : 'a' + i % 26;
    SendMessageA(e, EM_EXLIMITTEXT, 0, 60000);
    SetWindowTextA(e, big);
    put("  the long text has %d characters", GetWindowTextLengthA(e));
    out(e, "long", SF_TEXT, 0, -1);
    out(e, "long", SF_TEXT, 2, -1);
    out(e, "long", SF_TEXT, 0, 1000);
    DestroyWindow(e);
    FreeLibrary(m);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HWND top;
    DeleteFileA("C:\\PRB\\STREAM.TXT");
    put("GetVersion %08lX", GetVersion());
    top = CreateWindowExA(0, "STATIC", "stream", WS_POPUP | WS_VISIBLE, 0, 0, 420, 300, 0, 0, inst,
                          0);
    one(top, "RICHED32.DLL", "RICHEDIT", ES_MULTILINE);
    one(top, "RICHED20.DLL", "RichEdit20A", ES_MULTILINE);
    one(top, "RICHED32.DLL", "RICHEDIT", ES_AUTOHSCROLL);
    put("done");
    return 0;
}
