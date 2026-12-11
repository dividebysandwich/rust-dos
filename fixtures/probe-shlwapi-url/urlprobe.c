/* URLPROBE.EXE: three SHLWAPI functions that MSXML 3 calls when a
   program loads an XML file by a relative path, as Etherlords II does:
   PathIsURLW, UrlUnescapeW and PathSearchAndQualifyW. Logs what each
   returns and writes for a list of inputs, with the last error, which
   is set to 1234 before each call. Writes URLPROBE.TXT next to the
   program, whose folder is also the current folder. Built without the
   C runtime. */
#include <windows.h>

typedef BOOL(WINAPI *PathIsURLWFn)(const WCHAR *);
typedef HRESULT(WINAPI *UrlUnescapeWFn)(WCHAR *, WCHAR *, DWORD *, DWORD);
typedef BOOL(WINAPI *PathSearchAndQualifyWFn)(const WCHAR *, WCHAR *, UINT);

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[2048];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

/* `text` in ANSI, with each character outside 20h-7Eh as <hex>. */
static void ansi(const WCHAR *text, char *out)
{
    while (*text) {
        if (*text >= 0x20 && *text < 0x7F)
            *out++ = (char)*text;
        else
            out += wsprintfA(out, "<%x>", *text);
        text++;
    }
    *out = 0;
}

static void is_url(PathIsURLWFn f, const WCHAR *path)
{
    char a[512];
    BOOL r;
    DWORD e;
    ansi(path, a);
    SetLastError(1234);
    r = f(path);
    e = GetLastError();
    put("PathIsURLW(\"%s\") = %d, GetLastError %d\r\n", a, r, e);
}

/* UrlUnescapeW of `url` into a buffer of `room` characters filled with
   'x' first, with `flags`. */
static void unescape(UrlUnescapeWFn f, const WCHAR *url, DWORD room, DWORD flags)
{
    WCHAR in[256], out[256];
    char a[512], b[512];
    DWORD cch = room, e;
    HRESULT r;
    int i;
    lstrcpyW(in, url);
    for (i = 0; i < 255; i++)
        out[i] = 'x';
    out[255] = 0;
    ansi(url, a);
    SetLastError(1234);
    if (flags & 0x00100000)
        r = f(in, 0, 0, flags);
    else
        r = f(in, out, &cch, flags);
    e = GetLastError();
    if (flags & 0x00100000) {
        ansi(in, b);
        put("UrlUnescapeW(\"%s\", in place, flags %x) = %x, GetLastError %d, \"%s\"\r\n",
            a, flags, r, e, b);
    } else {
        out[room < 255 ? room + 2 : 255] = 0;
        ansi(out, b);
        put("UrlUnescapeW(\"%s\", room %d, flags %x) = %x, GetLastError %d, count %d, \"%s\"\r\n",
            a, room, flags, r, e, cch, b);
    }
}

static void qualify(PathSearchAndQualifyWFn f, const WCHAR *path, UINT room)
{
    WCHAR out[MAX_PATH];
    char a[512], b[512];
    BOOL r;
    DWORD e;
    int i;
    for (i = 0; i < MAX_PATH - 1; i++)
        out[i] = 'x';
    out[MAX_PATH - 1] = 0;
    ansi(path, a);
    SetLastError(1234);
    r = f(path, out, room);
    e = GetLastError();
    out[room < MAX_PATH - 2 ? room + 2 : MAX_PATH - 1] = 0;
    ansi(out, b);
    put("PathSearchAndQualifyW(\"%s\", room %d) = %d, GetLastError %d, \"%s\"\r\n", a, room, r,
        e, b);
}

void start(void)
{
    char path[MAX_PATH], *p;
    HMODULE shlwapi;
    PathIsURLWFn isurl;
    UrlUnescapeWFn unesc;
    PathSearchAndQualifyWFn qual;
    HANDLE f;
    GetModuleFileNameA(0, path, MAX_PATH);
    for (p = path + lstrlenA(path); p > path && p[-1] != '\\'; p--)
        ;
    p[-1] = 0;
    SetCurrentDirectoryA(path);
    lstrcatA(path, "\\URLPROBE.TXT");
    log = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CreateDirectoryA("SUB", 0);
    f = CreateFileA("SUB\\THERE.XML", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(f);
    GetCurrentDirectoryA(MAX_PATH, path);
    put("URLPROBE in %s\r\n", path);
    shlwapi = LoadLibraryA("SHLWAPI.DLL");
    isurl = (PathIsURLWFn)GetProcAddress(shlwapi, "PathIsURLW");
    unesc = (UrlUnescapeWFn)GetProcAddress(shlwapi, "UrlUnescapeW");
    qual = (PathSearchAndQualifyWFn)GetProcAddress(shlwapi, "PathSearchAndQualifyW");
    put("PathIsURLW %s, UrlUnescapeW %s, PathSearchAndQualifyW %s\r\n",
        isurl ? "there" : "missing", unesc ? "there" : "missing", qual ? "there" : "missing");
    if (isurl) {
        is_url(isurl, L".\\resources\\Effects.xml");
        is_url(isurl, L"C:\\WINDOWS\\WIN.INI");
        is_url(isurl, L"http://host/a.xml");
        is_url(isurl, L"HTTP://host/a.xml");
        is_url(isurl, L"file:///C:/a.xml");
        is_url(isurl, L"file:C:\\a.xml");
        is_url(isurl, L"res://x.dll/a");
        is_url(isurl, L"mk:@MSITStore:a.chm::/b.htm");
        is_url(isurl, L"foo:bar");
        is_url(isurl, L"ab:c");
        is_url(isurl, L"a:b");
        is_url(isurl, L"x-y.z+1:q");
        is_url(isurl, L"http:");
        is_url(isurl, L"");
    }
    if (unesc) {
        unescape(unesc, L".\\resources\\Effects.xml", 256, 0);
        unescape(unesc, L"a%20b%41%7e", 256, 0);
        unescape(unesc, L"a%2", 256, 0);
        unescape(unesc, L"a%zzb%", 256, 0);
        unescape(unesc, L"a%25b", 256, 0);
        unescape(unesc, L"a%e9b", 256, 0);
        unescape(unesc, L"a+b", 256, 0);
        unescape(unesc, L"a%20b?c%20d#e%20f", 256, 0);
        unescape(unesc, L"a%20b?c%20d#e%20f", 256, 0x02000000);
        unescape(unesc, L"a%20b#e%20f", 256, 0x02000000);
        unescape(unesc, L"abcdef", 6, 0);
        unescape(unesc, L"abcdef", 7, 0);
        unescape(unesc, L"ab%20cd", 6, 0);
        unescape(unesc, L"ab%20cd", 5, 0);
        unescape(unesc, L"", 4, 0);
        unescape(unesc, L"a%20b%41", 0, 0x00100000);
    }
    if (qual) {
        qualify(qual, L".\\SUB\\THERE.XML", MAX_PATH);
        qualify(qual, L"SUB\\THERE.XML", MAX_PATH);
        qualify(qual, L"SUB\\NOSUCH.XML", MAX_PATH);
        qualify(qual, L".\\nosuch\\a.xml", MAX_PATH);
        qualify(qual, L"URLPROBE.EXE", MAX_PATH);
        qualify(qual, L"NOTEPAD.EXE", MAX_PATH);
        qualify(qual, L"WIN.INI", MAX_PATH);
        qualify(qual, L"NOSUCH.TXT", MAX_PATH);
        qualify(qual, L"C:\\WINDOWS\\..\\AUTOEXEC.BAT", MAX_PATH);
        qualify(qual, L"\\WINDOWS\\WIN.INI", MAX_PATH);
        qualify(qual, L"c:\\windows\\win.ini", MAX_PATH);
        qualify(qual, L"SUB\\THERE.XML", 8);
        qualify(qual, L"", MAX_PATH);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
