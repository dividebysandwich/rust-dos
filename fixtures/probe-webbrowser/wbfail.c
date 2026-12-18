/* WBFAIL.EXE: Windows 98 SE's WebBrowser control (SHDOCVW.DLL) on a
 * machine with no network: Navigate to an http URL online and offline, to
 * a file that doesn't exist, GoHome and GoSearch; how LocationURL escapes
 * file names with a space and with bytes 0x80, 0x8C, 0x9F and 0xE9 of the
 * ANSI code page, and whether that URL navigates back to the file; which
 * of %C3%A9 and %E9 opens a file named with 0xE9; and get_Document before
 * and after a navigation; GoHome and GoSearch with the Start Page and Search
 * Page values of HKCU set to the probe's pages and deleted; about:blank on a
 * fresh control and after a page, mailto:, https: and ftp:. Writes
 * C:\WBFAIL\WBFAIL.TXT. Built without the C runtime (build.cmd).
 */
#include "wbcom.h"

#define DIR "C:\\WBFAIL\\"
#define WDIR L"C:\\WBFAIL\\"

static void doc_qis(void)
{
    IDispatch *d = NULL;
    static const GUID kIidHtmlDoc3 = {
        0x3050F485, 0x98B5, 0x11CF, {0xBB, 0x82, 0x00, 0xAA, 0x00, 0xBD, 0xCE, 0x0B}};
    static const GUID kIidHtmlDoc = {
        0x626FC520, 0xA41E, 0x11CF, {0xA7, 0x31, 0x00, 0xA0, 0xC9, 0x08, 0x26, 0x37}};
    const GUID *iids[] = {&IID_IHTMLDocument2, &kIidHtmlDoc3, &kIidHtmlDoc, &IID_IOleObject,
        &IID_IOleCommandTarget, &IID_IPersistStreamInit, &IID_IPersistFile,
        &IID_IPersistMoniker, &IID_IOleDocument, &IID_IConnectionPointContainer,
        &IID_IServiceProvider, &kIidWebBrowser2, &IID_IOleInPlaceObject};
    int i;
    if (FAILED(g_wb->lpVtbl->get_Document(g_wb, &d)) || !d)
        return;
    for (i = 0; i < (int)(sizeof(iids) / sizeof(iids[0])); i++) {
        void *p = NULL;
        HRESULT hr = d->lpVtbl->QueryInterface(d, iids[i], &p);
        LB b;
        lb_init(&b);
        lb_raw(&b, "12 document QI ", -1);
        lb_iid(&b, iids[i]);
        lb_f(&b, " -> 0x%08lX", (unsigned long)hr);
        lb_end(&b);
        if (SUCCEEDED(hr) && p)
            ((IUnknown *)p)->lpVtbl->Release((IUnknown *)p);
    }
    d->lpVtbl->Release(d);
}

/* LocationURL with each UTF-16 unit in hex; returns it (caller frees). */
static BSTR url_hex(const char *prefix)
{
    BSTR u = (BSTR)SENT_PTR;
    HRESULT hr = g_wb->lpVtbl->get_LocationURL(g_wb, &u);
    LB b;
    UINT i;
    lb_init(&b);
    lb_f(&b, "%s LocationURL hr=0x%08lX ", prefix, (unsigned long)hr);
    lb_bstr(&b, u);
    if (u && u != (BSTR)SENT_PTR) {
        lb_raw(&b, " units:", -1);
        for (i = 0; i < SysStringLen(u); i++)
            lb_f(&b, " %04X", (unsigned)u[i]);
    }
    lb_end(&b);
    return u;
}

static void path_case(const char *label, const char *ansi_name, const char *title)
{
    char path[160], html[256];
    WCHAR wpath[160];
    BSTR u;
    wsprintfA(path, DIR "%s", ansi_name);
    wsprintfA(html, "<html><head><title>%s</title></head><body>%s</body></html>", title, title);
    write_file(path, html);
    MultiByteToWideChar(CP_ACP, 0, path, -1, wpath, 160);
    nav(label, wpath, 8000);
    u = url_hex(label);
    if (u && u != (BSTR)SENT_PTR) {
        WCHAR again[400];
        char l2[96];
        if (SysStringLen(u) < 390) {
            wcopy(again, u);
            wsprintfA(l2, "%s again by its LocationURL", label);
            nav(l2, again, 8000);
            url_hex(l2);
            log_document(l2);
        }
        SysFreeString(u);
    }
}

static void after_failure(const char *label)
{
    url_hex(label);
    log_document(label);
}

#define IE_MAIN "Software\\Microsoft\\Internet Explorer\\Main"

/* A value of Internet Explorer's Main key: its type and text. */
static void log_ie_value(const char *label, HKEY root, const char *rname, const char *name)
{
    HKEY k;
    char v[300];
    DWORD type = SENT, size = sizeof(v);
    LONG r = RegOpenKeyExA(root, IE_MAIN, 0, KEY_READ, &k);
    LB b;
    lb_init(&b);
    lb_f(&b, "%s %s\\...\\Main \"%s\": ", label, rname, name);
    if (r != ERROR_SUCCESS) {
        lb_f(&b, "open error %ld", r);
    } else {
        r = RegQueryValueExA(k, name, NULL, &type, (BYTE *)v, &size);
        if (r != ERROR_SUCCESS) {
            lb_f(&b, "query error %ld", r);
        } else {
            v[sizeof(v) - 1] = 0;
            lb_f(&b, "type=%lu ", type);
            lb_ui_ansi(&b, v);
        }
        RegCloseKey(k);
    }
    lb_end(&b);
}

static void log_ie_values(const char *label)
{
    log_ie_value(label, HKEY_CURRENT_USER, "HKCU", "Start Page");
    log_ie_value(label, HKEY_CURRENT_USER, "HKCU", "Search Page");
    log_ie_value(label, HKEY_LOCAL_MACHINE, "HKLM", "Start Page");
    log_ie_value(label, HKEY_LOCAL_MACHINE, "HKLM", "Search Page");
    log_ie_value(label, HKEY_LOCAL_MACHINE, "HKLM", "Default_Page_URL");
    log_ie_value(label, HKEY_LOCAL_MACHINE, "HKLM", "Default_Search_URL");
}

/* Sets a value of HKCU's Main key, or deletes it for NULL. */
static void set_ie_value(const char *name, const char *value)
{
    HKEY k;
    LONG r = RegCreateKeyExA(HKEY_CURRENT_USER, IE_MAIN, 0, NULL, 0, KEY_ALL_ACCESS, NULL, &k,
        NULL);
    if (r != ERROR_SUCCESS) {
        put("RegCreateKeyEx error %ld", r);
        return;
    }
    if (value)
        r = RegSetValueExA(k, name, 0, REG_SZ, (const BYTE *)value, slen(value) + 1);
    else
        r = RegDeleteValueA(k, name);
    put("%s \"%s\" -> %ld", value ? "set" : "delete", name, r);
    RegCloseKey(k);
}

static void go_case(const char *label, int search)
{
    HRESULT hr;
    put("=== %s %s", label, search ? "GoSearch" : "GoHome");
    hr = search ? g_wb->lpVtbl->GoSearch(g_wb) : g_wb->lpVtbl->GoHome(g_wb);
    put("%s returned hr=0x%08lX", search ? "GoSearch" : "GoHome", (unsigned long)hr);
    log_state("before pump:");
    wait_nav(30000, 1000);
    log_state("after:");
    after_failure(label);
}

/* A navigation that may open something besides the control. */
static void other_case(const char *label, const WCHAR *url, DWORD ms)
{
    snapshot_top();
    nav(label, url, ms);
    pump_for(3000);
    list_new_top(1);
    pump_for(1000);
    after_failure(label);
}

void __stdcall start(void)
{
    HWND host;
    HostSite site;
    EventSink e2 = {&kSinkVtbl, 1, &kDiidEvents2, "E2"};
    HRESULT hr;
    VARIANT_BOOL vb;

    probe_begin(DIR "WBFAIL.TXT", 900000);
    OleInitialize(NULL);
    CreateDirectoryA(DIR "E", NULL);

    host = make_host(640, 480);
    site_init(&site, host, 0);
    g_site_log = 0;
    if (!make_control(&site, host))
        probe_end();
    advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");

    /* Item 12. */
    log_document("12 before any navigation");
    write_file(DIR "plain.htm",
        "<html><head><title>Plain Title</title></head><body>Plain body</body></html>");
    nav("12 plain page", WDIR L"plain.htm", 8000);
    log_document("12 after navigation");
    doc_qis();

    /* Item 9. */
    path_case("9a \"a b.htm\"", "a b.htm", "Space");
    path_case("9b 0x80", "\x80.htm", "Byte80");
    path_case("9c 0x8C", "\x8C.htm", "Byte8C");
    path_case("9d 0x9F", "\x9F.htm", "Byte9F");
    path_case("9e 0xE9", "\xE9.htm", "ByteE9");
    write_file(DIR "x.htm", "<html><head><title>X</title></head><body>X</body></html>");
    nav("9f x.htm#frag by path", WDIR L"x.htm#frag", 8000);
    url_hex("9f");
    write_file(DIR "E\\\xE9.htm",
        "<html><head><title>Only E9</title></head><body>OnlyE9</body></html>");
    nav("9g UTF-8 escape %C3%A9", L"file:///C:/WBFAIL/E/%C3%A9.htm", 8000);
    url_hex("9g");
    log_document("9g");
    nav("9h cp1252 escape %E9", L"file:///C:/WBFAIL/E/%E9.htm", 8000);
    url_hex("9h");
    log_document("9h");

    /* Item 8. */
    vb = SENT16;
    hr = g_wb->lpVtbl->get_Offline(g_wb, &vb);
    put("8 get_Offline hr=0x%08lX %d", (unsigned long)hr, (int)vb);
    nav("8a http, Offline FALSE", L"http://www.example.com/", 30000);
    after_failure("8a");
    hr = g_wb->lpVtbl->put_Offline(g_wb, VARIANT_TRUE);
    vb = SENT16;
    g_wb->lpVtbl->get_Offline(g_wb, &vb);
    put("8 put_Offline(TRUE) hr=0x%08lX, get -> %d", (unsigned long)hr, (int)vb);
    nav("8b http, Offline TRUE", L"http://www.example.com/", 30000);
    after_failure("8b");
    hr = g_wb->lpVtbl->put_Offline(g_wb, VARIANT_FALSE);
    put("8 put_Offline(FALSE) hr=0x%08lX", (unsigned long)hr);
    nav("8c file that doesn't exist", WDIR L"nosuch.htm", 15000);
    after_failure("8c");
    put("=== 8d GoHome");
    hr = g_wb->lpVtbl->GoHome(g_wb);
    put("GoHome returned hr=0x%08lX", (unsigned long)hr);
    log_state("before pump:");
    wait_nav(30000, 1000);
    log_state("after:");
    after_failure("8d");
    put("=== 8e GoSearch");
    hr = g_wb->lpVtbl->GoSearch(g_wb);
    put("GoSearch returned hr=0x%08lX", (unsigned long)hr);
    log_state("before pump:");
    wait_nav(30000, 1000);
    log_state("after:");
    after_failure("8e");

    /* GoHome and GoSearch with the values of HKCU set to the probe's pages,
       then deleted. */
    write_file(DIR "home.htm", "<html><head><title>Home</title></head><body>H</body></html>");
    write_file(DIR "search.htm", "<html><head><title>Search</title></head><body>S</body></html>");
    log_ie_values("8f before");
    set_ie_value("Start Page", "file:///C:/WBFAIL/home.htm");
    set_ie_value("Search Page", "file:///C:/WBFAIL/search.htm");
    go_case("8f", 0);
    go_case("8f", 1);
    set_ie_value("Start Page", NULL);
    set_ie_value("Search Page", NULL);
    log_ie_values("8g after deleting");
    go_case("8g", 0);
    go_case("8g", 1);
    g_wb->lpVtbl->Release(g_wb);

    /* Item 10: about:blank, mailto:, https: and ftp:, on a fresh control. */
    {
        HostSite site2;
        HWND host2 = make_host(640, 480);
        site_init(&site2, host2, 0);
        if (!make_control(&site2, host2))
            probe_end();
        advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");
        log_state("10 fresh:");
        other_case("10a about:blank on a fresh control", L"about:blank", 8000);
        nav("10b plain page", WDIR L"plain.htm", 8000);
        other_case("10b about:blank after a page", L"about:blank", 8000);
        other_case("10c mailto:", L"mailto:someone@example.com", 15000);
        other_case("10d https:", L"https://www.example.com/", 30000);
        other_case("10e ftp:", L"ftp://ftp.example.com/", 30000);
    }

    g_wb->lpVtbl->Release(g_wb);
    probe_end();
}
