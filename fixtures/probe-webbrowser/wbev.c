/* WBEV.EXE: the events of Windows 98 SE's WebBrowser control (SHDOCVW.DLL)
 * for navigations: every argument of BeforeNavigate2 for Navigate with
 * and without Flags, TargetFrameName, PostData and Headers; frames, new
 * windows and navNoHistory; the full sequence for pages with and without
 * a <title>; the state right after Navigate returns, before any message
 * is pumped; a DWebBrowserEvents (v1) sink and an IPropertyNotifySink
 * beside the v2 sink; two v2 sinks at once; fragment jumps and Refresh;
 * the v1 sink's events of frames and new windows; frame names in mixed
 * case; and navigations that a BeforeNavigate2 handler starts.
 * Writes C:\WBEV\WBEV.TXT. Built without the C runtime (build.cmd).
 *
 * In the log, {sync} marks a call made while the probe was inside a call
 * to the control, {msg} one made while the probe dispatched a message.
 */
#include "wbcom.h"

#define DIR "C:\\WBEV\\"
#define WDIR L"C:\\WBEV\\"

static void make_pages(void)
{
    int i;
    static char big[8192];
    int n = 0;
    write_file(DIR "plain.htm",
        "<html><head><title>Plain Title</title></head><body>Plain body</body></html>");
    write_file(DIR "notitle.htm", "<html><body>No title here</body></html>");
    write_file(DIR "page2.htm",
        "<html><head><title>Page Two</title></head><body>Two</body></html>");
    write_file(DIR "page3.htm",
        "<html><head><title>Page Three</title></head><body>Three</body></html>");
    write_file(DIR "frames.htm",
        "<html><head><title>Frameset</title></head>"
        "<frameset cols=\"50%,50%\"><frame name=\"left\" src=\"left.htm\">"
        "<frame name=\"right\" src=\"right.htm\"></frameset></html>");
    write_file(DIR "histp.htm", "<html><head><title>P</title></head><body>P</body></html>");
    write_file(DIR "hista.htm", "<html><head><title>A</title></head><body>A</body></html>");
    write_file(DIR "histb.htm", "<html><head><title>B</title></head><body>B</body></html>");
    write_file(DIR "histc.htm", "<html><head><title>C</title></head><body>C</body></html>");
    write_file(DIR "left.htm", "<html><head><title>Left</title></head><body>L</body></html>");
    write_file(DIR "right.htm", "<html><head><title>Right</title></head><body>R</body></html>");
    write_file(DIR "framesn.htm",
        "<html><head><title>Named</title></head>"
        "<frameset cols=\"50%,50%\"><frame name=\"Main\" src=\"left.htm\">"
        "<frame src=\"right.htm\"></frameset></html>");
    /* A long page with an anchor far below the first screen. */
    n += wsprintfA(big + n, "<html><head><title>Long</title></head><body><p>top</p>");
    for (i = 0; i < 120; i++)
        n += wsprintfA(big + n, "<p>line %d</p>", i);
    n += wsprintfA(big + n, "<a name=\"anchor\">anchor here</a>");
    for (i = 0; i < 60; i++)
        n += wsprintfA(big + n, "<p>tail %d</p>", i);
    wsprintfA(big + n, "</body></html>");
    write_file(DIR "long.htm", big);
}

static void log_scroll(const char *prefix)
{
    IDispatch *d = NULL;
    IHTMLDocument2 *doc = NULL;
    IHTMLElement *body = NULL;
    IHTMLTextContainer *tc = NULL;
    long top = (long)SENT;
    HRESULT hr = E_FAIL;
    if (SUCCEEDED(g_wb->lpVtbl->get_Document(g_wb, &d)) && d) {
        if (SUCCEEDED(d->lpVtbl->QueryInterface(d, &IID_IHTMLDocument2, (void **)&doc))) {
            if (SUCCEEDED(doc->lpVtbl->get_body(doc, &body)) && body) {
                if (SUCCEEDED(body->lpVtbl->QueryInterface(
                        body, &IID_IHTMLTextContainer, (void **)&tc))) {
                    hr = tc->lpVtbl->get_scrollTop(tc, &top);
                    tc->lpVtbl->Release(tc);
                }
                body->lpVtbl->Release(body);
            }
            doc->lpVtbl->Release(doc);
        }
        d->lpVtbl->Release(d);
    }
    put("%s body.scrollTop hr=0x%08lX %ld", prefix, (unsigned long)hr, top);
}

static void call_and_wait(const char *label, HRESULT hr, DWORD ms)
{
    put("%s returned hr=0x%08lX", label, (unsigned long)hr);
    log_state("before pump:");
    wait_nav(ms, 700);
    log_state("after:");
}

static int g_hook_armed;

/* 1p: the handler cancels the navigation and opens its own in a new
   window. */
static void hook_new_window(DISPPARAMS *dp)
{
    VARIANT *c = &dp->rgvarg[0];
    VARIANT u, f, e;
    HRESULT hr;
    if (!g_hook_armed)
        return;
    g_hook_armed = 0;
    if (c->vt == (VT_BYREF | VT_BOOL))
        *c->pboolVal = VARIANT_TRUE;
    put("  (handler: set Cancel=TRUE; calls Navigate2 page2.htm navOpenInNewWindow)");
    u.vt = VT_BSTR;
    u.bstrVal = SysAllocString(WDIR L"page2.htm");
    f.vt = VT_I4;
    f.lVal = 1;
    VariantInit(&e);
    hr = g_wb->lpVtbl->Navigate2(g_wb, &u, &f, &e, &e, &e);
    SysFreeString(u.bstrVal);
    put("  (handler: Navigate2 returned hr=0x%08lX; the handler returns)", (unsigned long)hr);
}

/* 1q: the handler of a frame's BeforeNavigate2 navigates another frame. */
static void hook_frame(DISPPARAMS *dp)
{
    VARIANT t, e;
    BSTR u;
    HRESULT hr;
    (void)dp;
    if (!g_hook_armed)
        return;
    g_hook_armed = 0;
    put("  (handler: calls Navigate page2.htm, TargetFrameName \"right\")");
    u = SysAllocString(WDIR L"page2.htm");
    t.vt = VT_BSTR;
    t.bstrVal = SysAllocString(L"right");
    VariantInit(&e);
    hr = g_wb->lpVtbl->Navigate(g_wb, u, &e, &t, &e, &e);
    SysFreeString(u);
    SysFreeString(t.bstrVal);
    put("  (handler: Navigate returned hr=0x%08lX; the handler returns)", (unsigned long)hr);
}

static void new_window_case(const char *label, const WCHAR *url, VARIANT *flags,
    VARIANT *target, int cancel)
{
    VARIANT e;
    VariantInit(&e);
    g_cancel_newwin = cancel;
    snapshot_top();
    nav_full(label, url, flags, target, &e, &e, 5000);
    pump_for(1500);
    list_new_top(1);
    pump_for(1500);
    g_cancel_newwin = 0;
}

void __stdcall start(void)
{
    HWND host;
    HostSite site;
    EventSink e2 = {&kSinkVtbl, 1, &kDiidEvents2, "E2"};
    EventSink e2b = {&kSinkVtbl, 1, &kDiidEvents2, "E2b"};
    EventSink e1 = {&kSinkVtbl, 1, &kDiidEvents1, "E1"};
    PropSink pn = {&kPropSinkVtbl, 1};
    DWORD c2, c2b, c1, cpn;
    VARIANT e, flags, target, post, hdrs, missing;
    HRESULT hr;

    probe_begin(DIR "WBEV.TXT", 420000);
    OleInitialize(NULL);
    make_pages();
    VariantInit(&e);

    host = make_host(640, 480);
    site_init(&site, host, 0);
    g_site_log = 0;
    if (!make_control(&site, host))
        probe_end();
    c2 = advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");
    log_state("fresh:");

    /* Item 1 and 3: a plain Navigate, all optional arguments VT_EMPTY. */
    nav("1a plain, optional args VT_EMPTY", WDIR L"plain.htm", 8000);

    /* Optional arguments missing as Visual Basic passes them. */
    missing.vt = VT_ERROR;
    missing.scode = DISP_E_PARAMNOTFOUND;
    nav_full("1b optional args VT_ERROR(DISP_E_PARAMNOTFOUND)", WDIR L"page2.htm", &missing,
        &missing, &missing, &missing, 8000);

    {
        VARIANT u;
        u.vt = VT_BSTR;
        u.bstrVal = SysAllocString(WDIR L"page3.htm");
        put("=== 1c Navigate2 page3.htm (URL as VT_BSTR, rest VT_EMPTY)");
        hr = g_wb->lpVtbl->Navigate2(g_wb, &u, &e, &e, &e, &e);
        SysFreeString(u.bstrVal);
        call_and_wait("Navigate2", hr, 8000);
    }

    /* Item 2 and 4: a v1 sink and an IPropertyNotifySink beside E2. */
    c1 = advise(g_self, &kDiidEvents1, (IUnknown *)&e1, "E1");
    cpn = advise(g_self, &IID_IPropertyNotifySink, (IUnknown *)&pn, "PN");
    nav("2a page without <title>", WDIR L"notitle.htm", 8000);
    nav("2b page with <title>", WDIR L"plain.htm", 8000);
    unadvise(g_self, &kDiidEvents1, c1, "E1");
    unadvise(g_self, &IID_IPropertyNotifySink, cpn, "PN");

    /* Item 5: two v2 sinks. */
    c2b = advise(g_self, &kDiidEvents2, (IUnknown *)&e2b, "E2b");
    nav("5 two DWebBrowserEvents2 sinks", WDIR L"page2.htm", 8000);
    unadvise(g_self, &kDiidEvents2, c2b, "E2b");

    /* Item 1: Flags navNoHistory, then GoBack. */
    /* Pages P, A, B (navNoHistory), C, then GoBack twice. B replacing A
       in the history gives B then P; B left out gives A then P; no
       effect gives B then A. */
    nav("1d history: P", WDIR L"histp.htm", 8000);
    nav("1d history: A", WDIR L"hista.htm", 8000);
    flags.vt = VT_I4;
    flags.lVal = 2; /* navNoHistory */
    nav_full("1d history: B with Flags=2 navNoHistory", WDIR L"histb.htm", &flags, &e, &e, &e,
        8000);
    nav("1d history: C", WDIR L"histc.htm", 8000);
    hr = g_wb->lpVtbl->GoBack(g_wb);
    put("=== 1d first GoBack from C");
    call_and_wait("GoBack", hr, 8000);
    hr = g_wb->lpVtbl->GoBack(g_wb);
    put("=== 1d second GoBack");
    call_and_wait("GoBack", hr, 8000);
    hr = g_wb->lpVtbl->GoForward(g_wb);
    put("=== 1d GoForward");
    call_and_wait("GoForward", hr, 8000);

    /* Item 1: Headers alone, PostData alone, then all four. */
    hdrs.vt = VT_BSTR;
    hdrs.bstrVal = SysAllocString(L"X-Probe: 1\r\n");
    nav_full("1e Headers only", WDIR L"page2.htm", &e, &e, &e, &hdrs, 8000);
    {
        SAFEARRAY *sa = SafeArrayCreateVector(VT_UI1, 0, 3);
        unsigned char *p = NULL;
        SafeArrayAccessData(sa, (void **)&p);
        p[0] = 'a';
        p[1] = '=';
        p[2] = '1';
        SafeArrayUnaccessData(sa);
        post.vt = VT_ARRAY | VT_UI1;
        post.parray = sa;
    }
    nav_full("1f PostData only (VT_ARRAY|VT_UI1 \"a=1\")", WDIR L"page3.htm", &e, &e, &post, &e,
        8000);
    target.vt = VT_BSTR;
    target.bstrVal = SysAllocString(L"_self");
    nav_full("1g Flags=2, TargetFrameName \"_self\", PostData, Headers", WDIR L"plain.htm",
        &flags, &target, &post, &hdrs, 8000);
    SysFreeString(target.bstrVal);

    /* Item 1: target frames, with a v1 sink beside E2 up to 1q. */
    c1 = advise(g_self, &kDiidEvents1, (IUnknown *)&e1, "E1");
    nav("1h frameset", WDIR L"frames.htm", 8000);
    target.vt = VT_BSTR;
    target.bstrVal = SysAllocString(L"right");
    nav_full("1i TargetFrameName \"right\" (an existing frame)", WDIR L"page2.htm", &e, &target,
        &e, &e, 8000);
    log_document("1i");
    SysFreeString(target.bstrVal);

    target.bstrVal = SysAllocString(L"nosuch");
    new_window_case("1j TargetFrameName \"nosuch\" (no such frame)", WDIR L"page3.htm", &e,
        &target, 0);
    log_state("1j state:");
    SysFreeString(target.bstrVal);

    target.bstrVal = SysAllocString(L"_blank");
    new_window_case("1k TargetFrameName \"_blank\"", WDIR L"page3.htm", &e, &target, 0);
    log_state("1k state:");
    new_window_case("1l TargetFrameName \"_blank\", NewWindow2 cancelled", WDIR L"page3.htm",
        &e, &target, 1);
    log_state("1l state:");
    SysFreeString(target.bstrVal);

    flags.lVal = 1; /* navOpenInNewWindow */
    new_window_case("1m Flags=1 navOpenInNewWindow", WDIR L"page2.htm", &flags, &e, 0);
    log_state("1m state:");

    /* Frame names: "Main" in mixed case, and a frame with no name. */
    nav("1o frameset with a frame \"Main\" and one with no name", WDIR L"framesn.htm", 8000);
    target.vt = VT_BSTR;
    target.bstrVal = SysAllocString(L"main");
    new_window_case("1o TargetFrameName \"main\"", WDIR L"page2.htm", &e, &target, 0);
    log_state("1o state:");
    SysFreeString(target.bstrVal);
    target.bstrVal = SysAllocString(L"MAIN");
    new_window_case("1o TargetFrameName \"MAIN\"", WDIR L"page3.htm", &e, &target, 0);
    log_state("1o state:");
    SysFreeString(target.bstrVal);

    /* Navigations that a BeforeNavigate2 handler starts. */
    nav("1p plain page", WDIR L"plain.htm", 8000);
    g_before_hook = hook_new_window;
    g_hook_armed = 1;
    new_window_case("1p the handler cancels and calls Navigate2 navOpenInNewWindow",
        WDIR L"page3.htm", &e, &e, 0);
    g_before_hook = NULL;
    log_state("1p state:");
    nav("1q frameset", WDIR L"frames.htm", 8000);
    g_before_hook = hook_frame;
    g_hook_armed = 1;
    target.bstrVal = SysAllocString(L"left");
    nav_full("1q Navigate page3.htm to frame \"left\"; the handler navigates \"right\"",
        WDIR L"page3.htm", &e, &target, &e, &e, 8000);
    SysFreeString(target.bstrVal);
    g_before_hook = NULL;
    log_document("1q");
    unadvise(g_self, &kDiidEvents1, c1, "E1");

    /* Item 1: an http URL with Flags and Headers; BeforeNavigate2 is
       cancelled, as the machine has no network. */
    flags.lVal = 2;
    g_cancel_before = 1;
    nav_full("1n http URL, Flags=2, Headers (the sink cancels BeforeNavigate2)",
        L"http://www.example.com/", &flags, &e, &post, &hdrs, 4000);
    g_cancel_before = 0;

    /* Item 6: fragments and Refresh. */
    nav("6a long page", WDIR L"long.htm", 8000);
    log_scroll("6a");
    nav("6b same page #anchor", WDIR L"long.htm#anchor", 4000);
    log_scroll("6b");
    nav("6c same page #", WDIR L"long.htm#", 4000);
    log_scroll("6c");
    put("=== 6d Refresh");
    hr = g_wb->lpVtbl->Refresh(g_wb);
    call_and_wait("Refresh", hr, 4000);
    log_scroll("6d");
    {
        VARIANT lv;
        lv.vt = VT_I4;
        lv.lVal = 3; /* REFRESH_COMPLETELY */
        put("=== 6e Refresh2(REFRESH_COMPLETELY)");
        hr = g_wb->lpVtbl->Refresh2(g_wb, &lv);
        call_and_wait("Refresh2", hr, 4000);
        log_scroll("6e");
    }

    unadvise(g_self, &kDiidEvents2, c2, "E2");
    g_wb->lpVtbl->Release(g_wb);
    probe_end();
}
