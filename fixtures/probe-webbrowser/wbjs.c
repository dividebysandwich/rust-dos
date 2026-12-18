/* WBJS.EXE: what IE 5's JScript gives in a page shown by Windows 98 SE's
 * WebBrowser control (SHDOCVW.DLL): the date cases of jscript-dates.js,
 * String() of a date, navigator's fields, document.title read before and
 * after the <title> element, and document.location. The page writes the
 * results into its body, and the probe reads them back through
 * IHTMLDocument2. It then runs jscript-dates.js (put in the guest as
 * C:\WBJS\JSDATES.JS) with cscript.exe, if Windows has it, and logs what
 * it printed. Writes C:\WBJS\WBJS.TXT. Built without the C runtime
 * (build.cmd).
 */
#include "wbcom.h"

#define DIR "C:\\WBJS\\"
#define WDIR L"C:\\WBJS\\"

static const char kPage[] =
    "<html><head><script>var preTitle = document.title;</script>"
    "<title>JS Title</title></head><body><script>\n"
    "function o(n, v) { document.write(n + ' = ' + v + '<br>'); }\n"
    "function parsed(t) { var d = new Date(t); o(t, d.getFullYear() + '/' +"
    " (d.getMonth() + 1) + '/' + d.getDate() + ' ' + d.getHours() + ':' +"
    " d.getMinutes()); }\n"
    "o('engine', ScriptEngine() + ' ' + ScriptEngineMajorVersion() + '.' +"
    " ScriptEngineMinorVersion() + '.' + ScriptEngineBuildVersion());\n"
    "o('getYear in 1899', new Date(1899, 5, 1).getYear());\n"
    "o('getYear in 1900', new Date(1900, 5, 1).getYear());\n"
    "o('getYear in 1998', new Date(1998, 5, 1).getYear());\n"
    "o('getYear in 1999', new Date(1999, 11, 31).getYear());\n"
    "o('getYear in 2001', new Date(2001, 5, 1).getYear());\n"
    "o('getFullYear of year 98', new Date(98, 0, 1).getFullYear());\n"
    "o('getDate of day 0 of March 2001', new Date(2001, 2, 0).getDate());\n"
    "parsed('December 24, 2001 18:30:00');\n"
    "parsed('24 Dec 2001');\n"
    "parsed('12/24/2001 6:30 PM');\n"
    "parsed('12/24/98');\n"
    "parsed('12-24-2001');\n"
    "parsed('2001/12/24');\n"
    "parsed('2001-12-24');\n"
    "parsed('bad');\n"
    "o('String(new Date(2001,11,24,18,30,0))', String(new Date(2001, 11, 24, 18, 30, 0)));\n"
    "o('navigator.appName', navigator.appName);\n"
    "o('navigator.appVersion', navigator.appVersion);\n"
    "o('navigator.userAgent', navigator.userAgent);\n"
    "o('navigator.appCodeName', navigator.appCodeName);\n"
    "o('navigator.platform', navigator.platform);\n"
    "o('document.title before the title element', '[' + preTitle + ']');\n"
    "o('document.title after the title element', '[' + document.title + ']');\n"
    "o('typeof document.location', typeof document.location);\n"
    "o('document.location', document.location);\n"
    "o('String(document.location)', String(document.location));\n"
    "o('location.href', location.href);\n"
    "o('end', 'end');\n"
    "</script></body></html>";

/* Logs a BSTR line by line, CR LF and LF splitting lines. */
static void log_lines(const char *prefix, BSTR s)
{
    UINT i, n, from = 0;
    if (!s || s == (BSTR)SENT_PTR) {
        put("%s (no text)", prefix);
        return;
    }
    n = SysStringLen(s);
    for (i = 0; i <= n; i++) {
        if (i == n || s[i] == '\n' || s[i] == '\r') {
            if (i > from || (i < n && s[i] == '\n' && (i == 0 || s[i - 1] != '\r'))) {
                LB b;
                lb_init(&b);
                lb_f(&b, "%s ", prefix);
                lb_wn(&b, s + from, (int)(i - from), -1);
                lb_end(&b);
            }
            if (i < n && s[i] == '\r' && i + 1 < n && s[i + 1] == '\n')
                i++;
            from = i + 1;
        }
    }
}

static void read_body(void)
{
    IDispatch *d = NULL;
    IHTMLDocument2 *doc = NULL;
    IHTMLElement *body = NULL;
    BSTR txt = (BSTR)SENT_PTR;
    HRESULT hr = E_FAIL;
    if (SUCCEEDED(g_wb->lpVtbl->get_Document(g_wb, &d)) && d) {
        if (SUCCEEDED(d->lpVtbl->QueryInterface(d, &IID_IHTMLDocument2, (void **)&doc))) {
            if (SUCCEEDED(doc->lpVtbl->get_body(doc, &body)) && body) {
                hr = body->lpVtbl->get_innerText(body, &txt);
                body->lpVtbl->Release(body);
            }
            doc->lpVtbl->Release(doc);
        }
        d->lpVtbl->Release(d);
    }
    put("15 body innerText hr=0x%08lX, line by line:", (unsigned long)hr);
    log_lines("15 page:", txt);
    free_bstr(txt);
}

static void run_cscript(void)
{
    static const char *paths[] = {"C:\\WINDOWS\\COMMAND\\CSCRIPT.EXE",
        "C:\\WINDOWS\\CSCRIPT.EXE", "C:\\WINDOWS\\SYSTEM\\CSCRIPT.EXE"};
    const char *exe = NULL;
    int i;
    SECURITY_ATTRIBUTES sa;
    HANDLE outf, in;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char cmd[300];
    static char buf[8192];
    DWORD got = 0, w;
    for (i = 0; i < 3; i++) {
        if (GetFileAttributesA(paths[i]) != 0xFFFFFFFF) {
            exe = paths[i];
            break;
        }
    }
    if (!exe) {
        put("15 cscript.exe: not found in C:\\WINDOWS\\COMMAND, C:\\WINDOWS or "
            "C:\\WINDOWS\\SYSTEM");
        return;
    }
    put("15 cscript.exe: found at %s", exe);
    sa.nLength = sizeof(sa);
    sa.lpSecurityDescriptor = NULL;
    sa.bInheritHandle = TRUE;
    outf = CreateFileA(DIR "CS.TXT", GENERIC_WRITE, FILE_SHARE_READ, &sa, CREATE_ALWAYS,
        FILE_ATTRIBUTE_NORMAL, 0);
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
    si.wShowWindow = SW_SHOWMINNOACTIVE;
    si.hStdOutput = outf;
    si.hStdError = outf;
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    wsprintfA(cmd, "%s //nologo " DIR "JSDATES.JS", exe);
    if (!CreateProcessA(NULL, cmd, NULL, NULL, TRUE, 0, NULL, DIR, &si, &pi)) {
        put("15 cscript: CreateProcess failed err=%lu", GetLastError());
        CloseHandle(outf);
        return;
    }
    w = WaitForSingleObject(pi.hProcess, 60000);
    put("15 cscript: wait=%lu", w);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    CloseHandle(outf);
    in = CreateFileA(DIR "CS.TXT", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
        OPEN_EXISTING, 0, 0);
    if (in == INVALID_HANDLE_VALUE) {
        put("15 cscript: no output file");
        return;
    }
    ReadFile(in, buf, sizeof(buf) - 1, &got, 0);
    CloseHandle(in);
    buf[got] = 0;
    put("15 cscript: %lu bytes of output, line by line:", got);
    {
        DWORD from = 0, k;
        for (k = 0; k <= got; k++) {
            if (k == got || buf[k] == '\n') {
                DWORD e = k;
                if (e > from && buf[e - 1] == '\r')
                    e--;
                if (e > from || k < got) {
                    LB b;
                    lb_init(&b);
                    lb_raw(&b, "15 cscript: ", -1);
                    lb_raw(&b, buf + from, (int)(e - from));
                    lb_end(&b);
                }
                from = k + 1;
            }
        }
    }
}

void __stdcall start(void)
{
    HWND host;
    HostSite site;
    EventSink e2 = {&kSinkVtbl, 1, &kDiidEvents2, "E2"};

    probe_begin(DIR "WBJS.TXT", 300000);
    OleInitialize(NULL);
    write_file(DIR "dates.htm", kPage);

    host = make_host(640, 480);
    site_init(&site, host, 0);
    g_site_log = 0;
    if (!make_control(&site, host))
        probe_end();
    advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");
    nav("15 page with script", WDIR L"dates.htm", 15000);
    read_body();
    g_wb->lpVtbl->Release(g_wb);
    run_cscript();
    probe_end();
}
