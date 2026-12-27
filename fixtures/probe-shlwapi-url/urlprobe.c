/* URLPROBE.EXE: the SHLWAPI functions on URLs and paths that MSXML 3
   calls, or may call, when a program loads an XML file by a relative
   path, as Etherlords II does: PathIsURLW, UrlUnescapeW,
   PathSearchAndQualifyW and UrlCreateFromPathW first, then
   PathCreateFromUrlW, UrlIsW, UrlGetLocationW, UrlCanonicalizeW,
   PathFindExtensionW and PathFindFileNameW, and ordinal 52, which Wine
   names CreateFileWrapW, which it opens the file with, and StrCmpNW,
   which it compares the file's text with, with its siblings StrCmpW,
   StrCmpIW, StrCmpNIW, StrCmpNA and StrCmpNIA, and ordinal 45, which Wine
   names CompareStringWrapW, beside CompareStringA. Logs what each
   returns and writes for a list of inputs, with the last error, which
   is set to 1234 before each call. Writes URLPROBE.TXT next to the
   program, whose folder is also the current folder. Built without the
   C runtime. */
#include <windows.h>

typedef BOOL(WINAPI *PathIsURLWFn)(const WCHAR *);
typedef HRESULT(WINAPI *UrlUnescapeWFn)(WCHAR *, WCHAR *, DWORD *, DWORD);
typedef BOOL(WINAPI *PathSearchAndQualifyWFn)(const WCHAR *, WCHAR *, UINT);
/* UrlCreateFromPathW, PathCreateFromUrlW and UrlCanonicalizeW. */
typedef HRESULT(WINAPI *ConvertFn)(const WCHAR *, WCHAR *, DWORD *, DWORD);
typedef BOOL(WINAPI *UrlIsWFn)(const WCHAR *, int);
typedef const WCHAR *(WINAPI *FindFn)(const WCHAR *);
typedef int(WINAPI *CompareWFn)(LCID, DWORD, const WCHAR *, int, const WCHAR *, int);
typedef int(WINAPI *StrCmpNWFn)(const WCHAR *, const WCHAR *, int);
typedef int(WINAPI *StrCmpWFn)(const WCHAR *, const WCHAR *);
typedef int(WINAPI *StrCmpNAFn)(const char *, const char *, int);
typedef HANDLE(WINAPI *CreateFileWFn)(const WCHAR *, DWORD, DWORD, SECURITY_ATTRIBUTES *, DWORD,
                                      DWORD, HANDLE);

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
    for (i = 0; url[i]; i++)
        in[i] = url[i];
    in[i] = 0;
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

/* `name`(text, out, &count, flags) into a buffer of `room` characters
   filled with 'x' first. */
static void convert(const char *name, ConvertFn f, const WCHAR *text, DWORD room, DWORD flags)
{
    WCHAR out[MAX_PATH];
    char a[512], b[1024];
    DWORD cch = room, e;
    HRESULT r;
    int i;
    for (i = 0; i < MAX_PATH - 1; i++)
        out[i] = 'x';
    out[MAX_PATH - 1] = 0;
    ansi(text, a);
    SetLastError(1234);
    r = f(text, out, &cch, flags);
    e = GetLastError();
    out[room < MAX_PATH - 3 ? room + 2 : MAX_PATH - 1] = 0;
    ansi(out, b);
    put("%s(\"%s\", room %d, flags %x) = %x, GetLastError %d, count %d, \"%s\"\r\n", name, a,
        room, flags, r, e, cch, b);
}

static void url_is(UrlIsWFn f, const WCHAR *url)
{
    char a[512];
    int kind;
    ansi(url, a);
    put("UrlIsW(\"%s\")", a);
    for (kind = 0; kind <= 6; kind++) {
        SetLastError(1234);
        put(" %d", f(url, kind));
    }
    put(", GetLastError %d\r\n", GetLastError());
}

/* `name`(text): where the pointer it returns is in `text`. */
static void find(const char *name, FindFn f, const WCHAR *text)
{
    char a[512];
    const WCHAR *r;
    ansi(text, a);
    SetLastError(1234);
    r = f(text);
    if (r)
        put("%s(\"%s\") = +%d, GetLastError %d\r\n", name, a, (int)(r - text), GetLastError());
    else
        put("%s(\"%s\") = NULL, GetLastError %d\r\n", name, a, GetLastError());
}

/* CreateFileA on `name` with `access` and `disposition`, to set beside
   ordinal 52's lines. */
static void create_file_a(const char *name, DWORD access, DWORD disposition)
{
    HANDLE h;
    DWORD e;
    SetLastError(1234);
    h = CreateFileA(name, access, FILE_SHARE_READ, 0, disposition, FILE_ATTRIBUTE_NORMAL, 0);
    e = GetLastError();
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
    put("CreateFileA(\"%s\", access %x, disposition %d) = %s, GetLastError %d\r\n", name,
        access, disposition, h == INVALID_HANDLE_VALUE ? "INVALID_HANDLE_VALUE" : "a handle", e);
}

/* Ordinal 52 on `name` with `access` and `disposition`, then whether
   the files `check` and `check2` are there. */
static void create_file(CreateFileWFn f, const WCHAR *name, DWORD access, DWORD disposition,
                        const char *check, const char *check2)
{
    char a[512];
    HANDLE h;
    DWORD e, size = 0;
    ansi(name, a);
    SetLastError(1234);
    h = f(name, access, FILE_SHARE_READ, 0, disposition, FILE_ATTRIBUTE_NORMAL, 0);
    e = GetLastError();
    if (h != INVALID_HANDLE_VALUE) {
        size = GetFileSize(h, 0);
        CloseHandle(h);
    }
    put("#52(\"%s\", access %x, disposition %d) = %s, GetLastError %d, size %d; %s %s, %s %s\r\n",
        a, access, disposition, h == INVALID_HANDLE_VALUE ? "INVALID_HANDLE_VALUE" : "a handle", e,
        size, check, GetFileAttributesA(check) == 0xFFFFFFFF ? "missing" : "there", check2,
        GetFileAttributesA(check2) == 0xFFFFFFFF ? "missing" : "there");
}

static void compare45(CompareWFn f, DWORD flags, const WCHAR *a, int an, const WCHAR *b, int bn,
                      const char *aa, const char *ba)
{
    char x[256], y[256];
    int r, ra;
    DWORD e, ea;
    ansi(a, x);
    ansi(b, y);
    SetLastError(1234);
    r = f(0x409, flags, a, an, b, bn);
    e = GetLastError();
    SetLastError(1234);
    ra = CompareStringA(0x409, flags, aa, an, ba, bn);
    ea = GetLastError();
    put("#45(flags %x, \"%s\", %d, \"%s\", %d) = %d, GetLastError %d; CompareStringA %d, "
        "GetLastError %d\r\n",
        flags, x, an, y, bn, r, e, ra, ea);
}

/* The pairs the StrCmp siblings compare, as Unicode and ANSI text, and
   the count the N forms take. */
static const struct {
    const WCHAR *wa, *wb;
    const char *a, *b;
    int n;
} pairs[] = {
    {L"abc", L"abc", "abc", "abc", 3},
    {L"abc", L"abd", "abc", "abd", 3},
    {L"abc", L"ABC", "abc", "ABC", 3},
    {L"ABC", L"abd", "ABC", "abd", 3},
    {L"a-b", L"ab", "a-b", "ab", 3},
    {L"abcd", L"abc", "abcd", "abc", 3},
    {L"abcd", L"ABC", "abcd", "ABC", 4},
    {L"a", L"b", "a", "b", 0},
    {L"a", L"b", "a", "b", -1},
    {L"\xe9", L"f", "\xe9", "f", 1},
    {L"\xe9", L"\xc9", "\xe9", "\xc9", 1},
    {L"_", L"a", "_", "a", 1},
};

static void siblings(HMODULE shlwapi)
{
    static const char *wide2[] = {"StrCmpW", "StrCmpIW"};
    static const char *narrow3[] = {"StrCmpNA", "StrCmpNIA"};
    int i, k;
    for (k = 0; k < 2; k++) {
        StrCmpWFn f = (StrCmpWFn)GetProcAddress(shlwapi, wide2[k]);
        put("%s %s\r\n", wide2[k], f ? "there" : "missing");
        for (i = 0; f && i < sizeof pairs / sizeof pairs[0]; i++) {
            SetLastError(1234);
            put("%s(\"%s\", \"%s\") = %d, GetLastError %d\r\n", wide2[k], pairs[i].a,
                pairs[i].b, f(pairs[i].wa, pairs[i].wb), GetLastError());
        }
    }
    {
        StrCmpNWFn f = (StrCmpNWFn)GetProcAddress(shlwapi, "StrCmpNIW");
        put("StrCmpNIW %s\r\n", f ? "there" : "missing");
        for (i = 0; f && i < sizeof pairs / sizeof pairs[0]; i++) {
            SetLastError(1234);
            put("StrCmpNIW(\"%s\", \"%s\", %d) = %d, GetLastError %d\r\n", pairs[i].a,
                pairs[i].b, pairs[i].n, f(pairs[i].wa, pairs[i].wb, pairs[i].n), GetLastError());
        }
    }
    for (k = 0; k < 2; k++) {
        StrCmpNAFn f = (StrCmpNAFn)GetProcAddress(shlwapi, narrow3[k]);
        put("%s %s\r\n", narrow3[k], f ? "there" : "missing");
        for (i = 0; f && i < sizeof pairs / sizeof pairs[0]; i++) {
            SetLastError(1234);
            put("%s(\"%s\", \"%s\", %d) = %d, GetLastError %d\r\n", narrow3[k], pairs[i].a,
                pairs[i].b, pairs[i].n, f(pairs[i].a, pairs[i].b, pairs[i].n), GetLastError());
        }
    }
}

static void cmp(StrCmpNWFn f, const WCHAR *a, const WCHAR *b, int n)
{
    char x[256], y[256];
    ansi(a, x);
    ansi(b, y);
    SetLastError(1234);
    put("StrCmpNW(\"%s\", \"%s\", %d) = %d, GetLastError %d\r\n", x, y, n, f(a, b, n),
        GetLastError());
}

void start(void)
{
    char path[MAX_PATH], *p;
    HMODULE shlwapi;
    PathIsURLWFn isurl;
    UrlUnescapeWFn unesc;
    PathSearchAndQualifyWFn qual;
    ConvertFn create, frompath, canon;
    UrlIsWFn urlis;
    FindFn location, ext, fname;
    CreateFileWFn wrap52;
    StrCmpNWFn strcmpn;
    CompareWFn compare;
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
    create = (ConvertFn)GetProcAddress(shlwapi, "UrlCreateFromPathW");
    frompath = (ConvertFn)GetProcAddress(shlwapi, "PathCreateFromUrlW");
    canon = (ConvertFn)GetProcAddress(shlwapi, "UrlCanonicalizeW");
    urlis = (UrlIsWFn)GetProcAddress(shlwapi, "UrlIsW");
    location = (FindFn)GetProcAddress(shlwapi, "UrlGetLocationW");
    ext = (FindFn)GetProcAddress(shlwapi, "PathFindExtensionW");
    fname = (FindFn)GetProcAddress(shlwapi, "PathFindFileNameW");
    put("UrlCreateFromPathW %s, PathCreateFromUrlW %s, UrlCanonicalizeW %s, UrlIsW %s, "
        "UrlGetLocationW %s, PathFindExtensionW %s, PathFindFileNameW %s\r\n",
        create ? "there" : "missing", frompath ? "there" : "missing",
        canon ? "there" : "missing", urlis ? "there" : "missing",
        location ? "there" : "missing", ext ? "there" : "missing", fname ? "there" : "missing");
    if (create) {
        convert("UrlCreateFromPathW", create, L"C:\\URLPROBE\\SUB\\THERE.XML", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"C:\\Program Files\\Etherlords II\\a b.xml",
                MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"C:\\a#b%c&d?e;f=g+h'i~j.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"C:\\a\xe9" L"b.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"c:/a/b.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"C:\\", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"\\\\server\\share\\a.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"SUB\\THERE.XML", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"http://host/a.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"file:///C:/a.xml", MAX_PATH, 0);
        convert("UrlCreateFromPathW", create, L"C:\\a.xml", 16, 0);
        convert("UrlCreateFromPathW", create, L"C:\\a.xml", 17, 0);
        convert("UrlCreateFromPathW", create, L"", MAX_PATH, 0);
    }
    if (frompath) {
        convert("PathCreateFromUrlW", frompath, L"file:///C:/URLPROBE/SUB/THERE.XML", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file:///C:/Program%20Files/a%20b.xml",
                MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file://C:\\a\\b.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file:C:/a/b.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file:///C|/a/b.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file://server/share/a.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file:///C:/a.xml#frag", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"FILE:///C:/a.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"http://host/a.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"C:\\a.xml", MAX_PATH, 0);
        convert("PathCreateFromUrlW", frompath, L"file:///C:/a.xml", 8, 0);
        convert("PathCreateFromUrlW", frompath, L"file:///C:/a.xml", 9, 0);
    }
    if (canon) {
        convert("UrlCanonicalizeW", canon, L"file:///C:/URLPROBE/SUB/THERE.XML", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"file:///C:/a/./b/../c d.xml", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"file://C:\\a\\b.xml", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"http://Host/a/./b/../c d.xml", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"http://host/a%20b", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"C:\\a\\b.xml", MAX_PATH, 0);
        convert("UrlCanonicalizeW", canon, L"http://host/a", 13, 0);
        convert("UrlCanonicalizeW", canon, L"http://host/a", 14, 0);
    }
    if (urlis) {
        url_is(urlis, L"file:///C:/a.xml");
        url_is(urlis, L"file:///C:/dir/");
        url_is(urlis, L"http://host/a.xml?q=1");
        url_is(urlis, L"mailto:a@b");
        url_is(urlis, L"C:\\a.xml");
    }
    if (location) {
        find("UrlGetLocationW", location, L"http://host/a.xml#frag");
        find("UrlGetLocationW", location, L"http://host/a.xml?q#frag");
        find("UrlGetLocationW", location, L"http://host/a.xml");
        find("UrlGetLocationW", location, L"file:///C:/a.xml#frag");
        find("UrlGetLocationW", location, L"C:\\a.xml#b");
    }
    if (ext) {
        find("PathFindExtensionW", ext, L"C:\\GAMES\\SETUP.EXE");
        find("PathFindExtensionW", ext, L"C:\\DIR.X\\FILE");
        find("PathFindExtensionW", ext, L"file. name");
        find("PathFindExtensionW", ext, L"a.tar.gz");
    }
    if (fname) {
        find("PathFindFileNameW", fname, L"C:\\GAMES\\SETUP.EXE");
        find("PathFindFileNameW", fname, L"C:\\GAMES\\");
        find("PathFindFileNameW", fname, L"D:/x/y.txt");
        find("PathFindFileNameW", fname, L"file:///C:/a/b.xml");
    }
    wrap52 = (CreateFileWFn)GetProcAddress(shlwapi, (const char *)52);
    put("#52 %s, %s CreateFileA\r\n", wrap52 ? "there" : "missing",
        (FARPROC)wrap52 == GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "CreateFileA")
            ? "is"
            : "isn't");
    if (wrap52) {
        create_file(wrap52, L"SUB\\THERE.XML", GENERIC_READ, OPEN_EXISTING, "SUB\\THERE.XML",
                    "S");
        create_file(wrap52, L"C:\\URLPROBE\\SUB\\THERE.XML", GENERIC_READ, OPEN_EXISTING,
                    "C", "C:\\URLPROBE\\SUB\\THERE.XML");
        create_file(wrap52, L"NOSUCH.XML", GENERIC_READ, OPEN_EXISTING, "NOSUCH.XML", "N");
        create_file(wrap52, L"NEW52.TXT", GENERIC_WRITE, CREATE_ALWAYS, "NEW52.TXT", "N");
        create_file(wrap52, L"", GENERIC_READ, OPEN_EXISTING, "", "");
    }
    create_file_a("SUB\\THERE.XML", GENERIC_READ, OPEN_EXISTING);
    create_file_a("NOSUCH.XML", GENERIC_READ, OPEN_EXISTING);
    create_file_a("NEWA.TXT", GENERIC_WRITE, CREATE_ALWAYS);
    create_file_a("NEWA.TXT", GENERIC_WRITE, CREATE_ALWAYS);
    create_file_a("", GENERIC_READ, OPEN_EXISTING);
    strcmpn = (StrCmpNWFn)GetProcAddress(shlwapi, "StrCmpNW");
    put("StrCmpNW %s\r\n", strcmpn ? "there" : "missing");
    if (strcmpn) {
        cmp(strcmpn, L"xml", L"xml version", 3);
        cmp(strcmpn, L"abc", L"abd", 3);
        cmp(strcmpn, L"abd", L"abc", 3);
        cmp(strcmpn, L"abc", L"abz", 3);
        cmp(strcmpn, L"abc", L"ABC", 3);
        cmp(strcmpn, L"ABC", L"abc", 3);
        cmp(strcmpn, L"a-b", L"ab", 3);
        cmp(strcmpn, L"ab", L"a-b", 3);
        cmp(strcmpn, L"abc", L"abcd", 4);
        cmp(strcmpn, L"abcd", L"abc", 4);
        cmp(strcmpn, L"abcd", L"abc", 3);
        cmp(strcmpn, L"a", L"b", 0);
        cmp(strcmpn, L"a", L"b", -1);
        cmp(strcmpn, L"\xe9", L"f", 1);
        cmp(strcmpn, L"\x100", L"f", 1);
    }
    siblings(shlwapi);
    compare = (CompareWFn)GetProcAddress(shlwapi, (const char *)45);
    put("#45 %s\r\n", compare ? "there" : "missing");
    if (compare) {
        compare45(compare, 0, L"abc", -1, L"abc", -1, "abc", "abc");
        compare45(compare, 0, L"abc", -1, L"abd", -1, "abc", "abd");
        compare45(compare, 0, L"abc", -1, L"ABC", -1, "abc", "ABC");
        compare45(compare, 1, L"abc", -1, L"ABC", -1, "abc", "ABC");
        compare45(compare, 0, L"a-b", -1, L"ab", -1, "a-b", "ab");
        compare45(compare, 0, L"abcd", 3, L"abc", -1, "abcd", "abc");
        compare45(compare, 0, L"\xe9", -1, L"f", -1, "\xe9", "f");
        compare45(compare, 0x1000, L"a-b", -1, L"ab", -1, "a-b", "ab");
        compare45(compare, 0x80000000, L"a", -1, L"a", -1, "a", "a");
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
