/* URLPRB.EXE: what Windows 98 SE's InternetCanonicalizeUrlA and
   InternetCrackUrlA make of URLs and of file paths (#3743). MFC's
   CInternetSession::OpenURL parses a URL with them (AfxParseURL:
   canonicalize with ICU_BROWSER_MODE, then crack the result with
   buffers for the server and the path), and Cyberswine's player opens
   D:\CSWINECD\EPISODE1.TXT that way. Writes C:\INETPRB\URLPRB.TXT. Built
   without the C library (build.sh). */
#include <windows.h>
#include <wininet.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[2600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static const char *const urls[] = {
    "D:\\CSWINECD\\EPISODE1.TXT",
    "D:/CSWINECD/EPISODE1.TXT",
    "d:\\a dir\\b%20c.txt",
    "C:",
    "C:\\",
    "\\\\server\\share\\x.txt",
    "\\x\\y.txt",
    "file://D:\\CSWINECD\\EPISODE1.TXT",
    "file:///D:/x/y.txt",
    "file://D:/x/y.txt",
    "file:D:\\x\\y.txt",
    "file://server/share/x.txt",
    "FILE://C:/A/B.TXT",
    "http://www.bde3d.com",
    "http://www.bde3d.com/",
    "http://www.bde3d.com/a b/../c.html?x=1 2#frag",
    "HTTP://User:Pw@Host.Example.COM:8080/p/./q/../r",
    "http://host/%41%20b/c%2fd",
    "https://secure.example.com/x",
    "ftp://ftp.example.com/pub/x.txt",
    "ftp://user@ftp.example.com:2121/",
    "gopher://g.example.com/1x",
    "mailto:a@b.com",
    "news:comp.lang.c",
    "javascript:alert(1)",
    "about:blank",
    "res://x.dll/y",
    "relative/path.html",
    "www.bde3d.com",
    "nonsense",
    "http:x",
    "http://",
    "",
    0
};

static const DWORD canon_flags[] = {0, ICU_BROWSER_MODE, ICU_NO_ENCODE, ICU_DECODE,
                                    ICU_NO_META, ICU_ENCODE_SPACES_ONLY, ICU_ENCODE_PERCENT};

static void part(const char *name, LPSTR s, DWORD len)
{
    char buf[2100];
    DWORD i;
    if (!s) {
        put(" %s=null/%u", name, len);
        return;
    }
    for (i = 0; i < len && i < sizeof buf - 1; i++)
        buf[i] = s[i];
    buf[i] = 0;
    put(" %s=\"%s\"/%u", name, buf, len);
}

static void show(URL_COMPONENTSA *c)
{
    put("   scheme %d port %u", c->nScheme, c->nPort);
    part("scheme", c->lpszScheme, c->dwSchemeLength);
    part("host", c->lpszHostName, c->dwHostNameLength);
    part("user", c->lpszUserName, c->dwUserNameLength);
    part("password", c->lpszPassword, c->dwPasswordLength);
    part("path", c->lpszUrlPath, c->dwUrlPathLength);
    part("extra", c->lpszExtraInfo, c->dwExtraInfoLength);
    put("\r\n");
}

static char scheme[2100], host[2100], user[2100], pass[2100], path[2100], extra[2100];

/* As MFC's AfxParseURL: buffers for the server and the path only. */
static void crack_mfc(const char *url, DWORD flags)
{
    URL_COMPONENTSA c;
    DWORD r, i;
    for (i = 0; i < sizeof c; i++)
        ((char *)&c)[i] = 0;
    c.dwStructSize = sizeof c;
    c.lpszHostName = host;
    c.dwHostNameLength = 0x80A;
    c.lpszUrlPath = path;
    c.dwUrlPathLength = 0x80A;
    host[0] = path[0] = 'x';
    SetLastError(0xDEAD);
    r = InternetCrackUrlA(url, 0, flags, &c);
    put("  crack mfc flags %08X = %u, error %u\r\n", flags, r, GetLastError());
    if (r)
        show(&c);
}

/* Every part with a buffer of its own. */
static void crack_buffers(const char *url, DWORD flags)
{
    URL_COMPONENTSA c;
    DWORD r, i;
    for (i = 0; i < sizeof c; i++)
        ((char *)&c)[i] = 0;
    c.dwStructSize = sizeof c;
    c.lpszScheme = scheme;
    c.dwSchemeLength = 0x80A;
    c.lpszHostName = host;
    c.dwHostNameLength = 0x80A;
    c.lpszUserName = user;
    c.dwUserNameLength = 0x80A;
    c.lpszPassword = pass;
    c.dwPasswordLength = 0x80A;
    c.lpszUrlPath = path;
    c.dwUrlPathLength = 0x80A;
    c.lpszExtraInfo = extra;
    c.dwExtraInfoLength = 0x80A;
    SetLastError(0xDEAD);
    r = InternetCrackUrlA(url, 0, flags, &c);
    put("  crack buffers flags %08X = %u, error %u\r\n", flags, r, GetLastError());
    if (r)
        show(&c);
}

/* Pointers into the URL: lengths that aren't 0 and no buffers. */
static void crack_pointers(const char *url)
{
    URL_COMPONENTSA c;
    DWORD r, i;
    for (i = 0; i < sizeof c; i++)
        ((char *)&c)[i] = 0;
    c.dwStructSize = sizeof c;
    c.dwSchemeLength = c.dwHostNameLength = c.dwUserNameLength = c.dwPasswordLength =
        c.dwUrlPathLength = c.dwExtraInfoLength = 1;
    SetLastError(0xDEAD);
    r = InternetCrackUrlA(url, 0, 0, &c);
    put("  crack pointers = %u, error %u\r\n", r, GetLastError());
    if (r) {
        put("   offsets scheme %d host %d user %d password %d path %d extra %d\r\n",
            c.lpszScheme ? c.lpszScheme - url : -1, c.lpszHostName ? c.lpszHostName - url : -1,
            c.lpszUserName ? c.lpszUserName - url : -1,
            c.lpszPassword ? c.lpszPassword - url : -1,
            c.lpszUrlPath ? c.lpszUrlPath - url : -1,
            c.lpszExtraInfo ? c.lpszExtraInfo - url : -1);
        show(&c);
    }
}

void start(void)
{
    static char out[2100];
    DWORD len, r;
    int i, f;

    CreateDirectoryA("C:\\INETPRB", 0);
    log = CreateFileA("C:\\INETPRB\\URLPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());

    for (i = 0; urls[i]; i++) {
        const char *url = urls[i];
        put("url \"%s\"\r\n", url);
        for (f = 0; f < sizeof canon_flags / sizeof canon_flags[0]; f++) {
            len = 0x80A;
            out[0] = 'x';
            out[1] = 0;
            SetLastError(0xDEAD);
            r = InternetCanonicalizeUrlA(url, out, &len, canon_flags[f]);
            put("  canonicalize %08X = %u, error %u, length %u, \"%s\"\r\n", canon_flags[f], r,
                GetLastError(), len, r ? out : "");
        }
        crack_mfc(url, 0);
        crack_buffers(url, 0);
        crack_buffers(url, ICU_DECODE);
        crack_buffers(url, ICU_ESCAPE);
        crack_pointers(url);
        /* What AfxParseURL cracks: the URL canonicalized in browser mode. */
        len = 0x80A;
        if (InternetCanonicalizeUrlA(url, out, &len, ICU_BROWSER_MODE)) {
            put(" canonical\r\n");
            crack_mfc(out, 0);
        }
    }

    put("small buffers\r\n");
    for (i = 0; i < 4; i++) {
        static const DWORD sizes[] = {0, 5, 24, 25};
        len = sizes[i];
        SetLastError(0xDEAD);
        r = InternetCanonicalizeUrlA("http://www.bde3d.com/", out, &len, 0);
        put("  canonicalize size %u = %u, error %u, length %u\r\n", sizes[i], r, GetLastError(),
            len);
        len = sizes[i];
        SetLastError(0xDEAD);
        r = InternetCanonicalizeUrlA("D:\\CSWINECD\\EPISODE1.TXT", out, &len, ICU_BROWSER_MODE);
        put("  canonicalize path size %u = %u, error %u, length %u\r\n", sizes[i], r,
            GetLastError(), len);
    }
    {
        URL_COMPONENTSA c;
        DWORD j;
        for (j = 0; j < sizeof c; j++)
            ((char *)&c)[j] = 0;
        c.dwStructSize = sizeof c;
        c.lpszHostName = host;
        c.dwHostNameLength = 3;
        c.lpszUrlPath = path;
        c.dwUrlPathLength = 0x80A;
        SetLastError(0xDEAD);
        r = InternetCrackUrlA("http://www.bde3d.com/x", 0, 0, &c);
        put("  crack small host = %u, error %u, host length %u, path length %u\r\n", r,
            GetLastError(), c.dwHostNameLength, c.dwUrlPathLength);
        c.dwStructSize = 4;
        SetLastError(0xDEAD);
        r = InternetCrackUrlA("http://www.bde3d.com/x", 0, 0, &c);
        put("  crack struct size 4 = %u, error %u\r\n", r, GetLastError());
        c.dwStructSize = sizeof c;
        c.dwHostNameLength = 0x80A;
        SetLastError(0xDEAD);
        r = InternetCrackUrlA("http://www.bde3d.com/xyz", 13, 0, &c);
        put("  crack length 13 = %u, error %u\r\n", r, GetLastError());
        if (r)
            show(&c);
    }

    put("url lengths\r\n");
    {
        static const DWORD lengths[] = {13, 21, 22, 24, 25};
        for (i = 0; i < 5; i++) {
            URL_COMPONENTSA c;
            DWORD j;
            for (j = 0; j < sizeof c; j++)
                ((char *)&c)[j] = 0;
            c.dwStructSize = sizeof c;
            c.lpszHostName = host;
            c.dwHostNameLength = 0x80A;
            c.lpszUrlPath = path;
            c.dwUrlPathLength = 0x80A;
            SetLastError(0xDEAD);
            r = InternetCrackUrlA("http://www.bde3d.com/xyz?q", lengths[i], 0, &c);
            put("  crack length %u = %u, error %u\r\n", lengths[i], r, GetLastError());
            if (r)
                show(&c);
        }
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
