/* INETPRB.EXE: what Windows 98 SE's WININET.DLL returns on a machine
   with no network, for the calls that Cyberswine's player makes or
   imports (#3743): InternetOpenA as MFC's CInternetSession calls it,
   the handle's options and status callback, InternetOpenUrlA, the file
   calls on handles of the wrong type, and InternetCloseHandle. Each
   line gives a call's result and GetLastError after it. Writes
   C:\INETPRB\INETPRB.TXT. Built without the C library (build.sh). */
#include <windows.h>
#include <wininet.h>

static HANDLE log;
static int callbacks;

static void put(const char *fmt, ...)
{
    char line[512];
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

/* A call's result and the error after it. */
static void res(const char *what, DWORD r)
{
    put("%s = %08X, error %u\r\n", what, r, GetLastError());
}

static void CALLBACK status(HINTERNET h, DWORD_PTR context, DWORD code, LPVOID info,
                            DWORD len)
{
    callbacks++;
    put("  callback %08X context %08X status %u length %u\r\n", (DWORD)h, (DWORD)context,
        code, len);
}

/* InternetQueryOptionA with a buffer of `size` bytes: the result, the
   size it gives back, and the first dword of the buffer. */
static void query(HINTERNET h, const char *name, DWORD option, DWORD size)
{
    char buf[512];
    DWORD len = size, r, i;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = (char)0xCC;
    SetLastError(0xDEAD);
    r = InternetQueryOptionA(h, option, size ? buf : 0, &len);
    put("query %s (%u) size %u = %08X, error %u, length %u, first %08X", name, option, size, r,
        GetLastError(), len, *(DWORD *)buf);
    if (r && option == INTERNET_OPTION_VERSION)
        put(", second %08X", ((DWORD *)buf)[1]);
    if (r && option == INTERNET_OPTION_PROXY) {
        INTERNET_PROXY_INFO *p = (INTERNET_PROXY_INFO *)buf;
        put(", proxy %s%s%s, bypass %s%s%s", p->lpszProxy ? "\"" : "",
            p->lpszProxy ? (const char *)p->lpszProxy : "null", p->lpszProxy ? "\"" : "",
            p->lpszProxyBypass ? "\"" : "",
            p->lpszProxyBypass ? (const char *)p->lpszProxyBypass : "null",
            p->lpszProxyBypass ? "\"" : "");
        if (p->lpszProxy)
            put(", proxy at +%u", (DWORD)p->lpszProxy - (DWORD)buf);
        if (p->lpszProxyBypass)
            put(", bypass at +%u", (DWORD)p->lpszProxyBypass - (DWORD)buf);
    }
    if (r && len > 4 && len < 200 && buf[0] >= ' ') {
        buf[len < sizeof buf ? len : sizeof buf - 1] = 0;
        put(", text \"%s\"", buf);
    }
    put("\r\n");
}

static void queries(HINTERNET h)
{
    query(h, "handle type", INTERNET_OPTION_HANDLE_TYPE, 4);
    query(h, "context", INTERNET_OPTION_CONTEXT_VALUE, 4);
    query(h, "connect timeout", INTERNET_OPTION_CONNECT_TIMEOUT, 4);
    query(h, "connect retries", INTERNET_OPTION_CONNECT_RETRIES, 4);
    query(h, "send timeout", INTERNET_OPTION_SEND_TIMEOUT, 4);
    query(h, "receive timeout", INTERNET_OPTION_RECEIVE_TIMEOUT, 4);
    query(h, "data send timeout", INTERNET_OPTION_DATA_SEND_TIMEOUT, 4);
    query(h, "data receive timeout", INTERNET_OPTION_DATA_RECEIVE_TIMEOUT, 4);
    query(h, "read buffer size", INTERNET_OPTION_READ_BUFFER_SIZE, 4);
    query(h, "write buffer size", INTERNET_OPTION_WRITE_BUFFER_SIZE, 4);
    query(h, "user agent", INTERNET_OPTION_USER_AGENT, 256);
    query(h, "user agent, small", INTERNET_OPTION_USER_AGENT, 2);
    query(h, "user agent, no room for the null", INTERNET_OPTION_USER_AGENT, 9);
    query(h, "user agent, just room", INTERNET_OPTION_USER_AGENT, 10);
    query(h, "proxy, small", INTERNET_OPTION_PROXY, 8);
    query(h, "user agent, none", INTERNET_OPTION_USER_AGENT, 0);
    query(h, "proxy", INTERNET_OPTION_PROXY, 256);
    query(h, "connected state", INTERNET_OPTION_CONNECTED_STATE, 4);
    query(h, "version", INTERNET_OPTION_VERSION, 8);
    query(h, "url", INTERNET_OPTION_URL, 256);
    query(h, "max conns per server", INTERNET_OPTION_MAX_CONNS_PER_SERVER, 4);
    query(h, "handle type, small", INTERNET_OPTION_HANDLE_TYPE, 2);
    query(h, "option 9999", 9999, 4);
}

static void file_calls(HINTERNET h, const char *on)
{
    char buf[16];
    DWORD n = 0x1234, r;
    put("file calls on %s %08X\r\n", on, (DWORD)h);
    SetLastError(0xDEAD);
    r = InternetReadFile(h, buf, sizeof buf, &n);
    put("  InternetReadFile = %08X, error %u, read %08X\r\n", r, GetLastError(), n);
    n = 0x1234;
    SetLastError(0xDEAD);
    r = InternetWriteFile(h, buf, sizeof buf, &n);
    put("  InternetWriteFile = %08X, error %u, written %08X\r\n", r, GetLastError(), n);
    n = 0x1234;
    SetLastError(0xDEAD);
    r = InternetQueryDataAvailable(h, &n, 0, 0);
    put("  InternetQueryDataAvailable = %08X, error %u, available %08X\r\n", r, GetLastError(),
        n);
    SetLastError(0xDEAD);
    r = InternetSetFilePointer(h, 0, 0, FILE_BEGIN, 0);
    put("  InternetSetFilePointer = %08X, error %u\r\n", r, GetLastError());
}

static void last_response(void)
{
    char buf[256];
    DWORD err = 0x1234, len = sizeof buf, r;
    buf[0] = 'x';
    buf[1] = 0;
    SetLastError(0xDEAD);
    r = InternetGetLastResponseInfoA(&err, buf, &len);
    put("InternetGetLastResponseInfoA = %08X, error %u, code %08X, length %u, first byte %02X\r\n",
        r, GetLastError(), err, len, (BYTE)buf[0]);
}

static void open_url(HINTERNET s, const char *url, DWORD flags)
{
    HINTERNET u;
    DWORD t = GetTickCount();
    callbacks = 0;
    SetLastError(0xDEAD);
    u = InternetOpenUrlA(s, url, 0, 0, flags, 0x77);
    put("InternetOpenUrlA %s flags %08X = %08X, error %u, %u ms, %d callbacks\r\n", url, flags,
        (DWORD)u, GetLastError(), GetTickCount() - t, callbacks);
    if (u) {
        queries(u);
        file_calls(u, "the url handle");
        SetLastError(0xDEAD);
        res("InternetCloseHandle(url)", InternetCloseHandle(u));
    }
    last_response();
}

void start(void)
{
    HINTERNET s, s2, s3;
    INTERNET_STATUS_CALLBACK prev;
    DWORD r;

    CreateDirectoryA("C:\\INETPRB", 0);
    log = CreateFileA("C:\\INETPRB\\INETPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());

    last_response();
    query(0, "version, no handle", INTERNET_OPTION_VERSION, 8);
    query(0, "connected state, no handle", INTERNET_OPTION_CONNECTED_STATE, 4);
    query(0, "connect timeout, no handle", INTERNET_OPTION_CONNECT_TIMEOUT, 4);
    query(0, "handle type, no handle", INTERNET_OPTION_HANDLE_TYPE, 4);
    {
        DWORD flags = 0x1234;
        SetLastError(0xDEAD);
        r = InternetGetConnectedState(&flags, 0);
        put("InternetGetConnectedState = %08X, error %u, flags %08X\r\n", r, GetLastError(),
            flags);
    }

    /* As MFC's CInternetSession makes it: the application's name, the
       registry's settings, no proxy, no flags. */
    SetLastError(0xDEAD);
    s = InternetOpenA("Projector", INTERNET_OPEN_TYPE_PRECONFIG, 0, 0, 0);
    res("InternetOpenA(Projector, preconfig)", (DWORD)s);
    SetLastError(0xDEAD);
    s2 = InternetOpenA(0, INTERNET_OPEN_TYPE_DIRECT, 0, 0, 0);
    res("InternetOpenA(null, direct)", (DWORD)s2);
    SetLastError(0xDEAD);
    s3 = InternetOpenA("x", INTERNET_OPEN_TYPE_PROXY, "proxy:80", "<local>", INTERNET_FLAG_ASYNC);
    res("InternetOpenA(x, proxy, async)", (DWORD)s3);
    SetLastError(0xDEAD);
    res("InternetOpenA(x, type 7)", (DWORD)InternetOpenA("x", 7, 0, 0, 0));
    SetLastError(0xDEAD);
    res("InternetOpenA(x, proxy, no name)",
        (DWORD)InternetOpenA("x", INTERNET_OPEN_TYPE_PROXY, 0, 0, 0));
    SetLastError(0xDEAD);
    res("InternetOpenA(x, offline flag)",
        (DWORD)InternetOpenA("x", INTERNET_OPEN_TYPE_PRECONFIG, 0, 0, INTERNET_FLAG_OFFLINE));

    put("session handle\r\n");
    queries(s);
    put("direct session handle\r\n");
    query(s2, "proxy", INTERNET_OPTION_PROXY, 256);
    put("proxy session handle\r\n");
    query(s3, "proxy", INTERNET_OPTION_PROXY, 256);
    query(s3, "user agent", INTERNET_OPTION_USER_AGENT, 256);
    put("null-agent session handle\r\n");
    query(s2, "user agent", INTERNET_OPTION_USER_AGENT, 256);

    SetLastError(0xDEAD);
    prev = InternetSetStatusCallback(s, status);
    res("InternetSetStatusCallback(session, cb)", (DWORD)prev);
    SetLastError(0xDEAD);
    prev = InternetSetStatusCallback(s, status);
    res("InternetSetStatusCallback(session, cb) again", (DWORD)prev);
    SetLastError(0xDEAD);
    prev = InternetSetStatusCallback(0, status);
    res("InternetSetStatusCallback(null, cb)", (DWORD)prev);
    SetLastError(0xDEAD);
    prev = InternetSetStatusCallback((HINTERNET)0x12345678, status);
    res("InternetSetStatusCallback(bad handle, cb)", (DWORD)prev);

    file_calls(s, "the session");
    file_calls(0, "null");
    file_calls((HINTERNET)0x12345678, "a bad handle");

    open_url(s, "http://www.cyberswine.com/index.html", 0);
    open_url(s, "http://192.168.200.1/x", INTERNET_FLAG_RELOAD);
    open_url(s, "ftp://ftp.example.com/x", 0);
    open_url(s, "https://www.cyberswine.com/", 0);
    open_url(s, "HTTP://WWW.CYBERSWINE.COM/", 0);
    open_url(s, "gopher://gopher.example.com/", 0);
    open_url(s, "mailto:a@example.com", 0);
    open_url(s, "http://", 0);
    open_url(s, "file://C:/WINDOWS/WIN.INI", 0);
    SetLastError(0xDEAD);
    res("InternetOpenUrlA(null session)",
        (DWORD)InternetOpenUrlA(0, "http://www.cyberswine.com/", 0, 0, 0, 0));
    SetLastError(0xDEAD);
    res("InternetOpenUrlA(null url)", (DWORD)InternetOpenUrlA(s2, 0, 0, 0, 0, 0));
    open_url(s, "file://C:/INETPRB/INETPRB.TXT", 0);
    open_url(s, "C:\\INETPRB\\INETPRB.TXT", 0);
    open_url(s, "nonsense", 0);
    open_url(s2, "http://www.cyberswine.com/", 0);

    SetLastError(0xDEAD);
    prev = InternetSetStatusCallback(s, 0);
    res("InternetSetStatusCallback(session, null)", (DWORD)prev);

    SetLastError(0xDEAD);
    res("InternetCloseHandle(session)", InternetCloseHandle(s));
    SetLastError(0xDEAD);
    res("InternetCloseHandle(session) again", InternetCloseHandle(s));
    SetLastError(0xDEAD);
    res("InternetCloseHandle(null)", InternetCloseHandle(0));
    SetLastError(0xDEAD);
    res("InternetCloseHandle(bad handle)", InternetCloseHandle((HINTERNET)0x12345678));
    query(s, "handle type, closed", INTERNET_OPTION_HANDLE_TYPE, 4);
    SetLastError(0xDEAD);
    res("InternetCloseHandle(null-agent session)", InternetCloseHandle(s2));
    if (s3) {
        SetLastError(0xDEAD);
        res("InternetCloseHandle(proxy session)", InternetCloseHandle(s3));
    }

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
