/* WBCLICK.EXE: Windows 98 SE's WebBrowser control (SHDOCVW.DLL) in a host
 * window: what it asks of its client site and calls on it during in-place
 * activation and a navigation, with and without IDocHostUIHandler on the
 * site, every window it makes under the host, and the events of link
 * clicks (WM_LBUTTONDOWN/UP posted to its innermost window) on a link to
 * another file, to "#anchor" on the same page, and with target="_blank",
 * and on links in a frame, to another file and with target="_blank",
 * and in a frame named "Main" with the targets "main" and "MAIN";
 * a DWebBrowserEvents (v1) sink beside the v2 sink in the clicks.
 * Writes C:\WBCLICK\WBCLICK.TXT. Built without the C runtime (build.cmd).
 */
#include "wbcom.h"

#define DIR "C:\\WBCLICK\\"
#define WDIR L"C:\\WBCLICK\\"

static void make_pages(void)
{
    int i, n = 0;
    static char big[8192];
    write_file(DIR "plain.htm",
        "<html><head><title>Plain Title</title></head><body>Plain body</body></html>");
    write_file(DIR "t2.htm",
        "<html><head><title>Target Two</title></head><body>Target</body></html>");
    write_file(DIR "clicka.htm",
        "<html><head><title>Click A</title></head><body topmargin=0 leftmargin=0>"
        "<a href=\"t2.htm\"><font size=7>LINKLINK</font></a></body></html>");
    write_file(DIR "clickf.htm",
        "<html><head><title>Click F</title></head>"
        "<frameset rows=\"100%,*\" frameborder=\"0\" border=\"0\">"
        "<frame name=\"Main\" src=\"clicka.htm\" marginwidth=\"0\" marginheight=\"0\">"
        "<frame src=\"t2.htm\"></frameset></html>");
    write_file(DIR "clickg.htm",
        "<html><head><title>Click G</title></head>"
        "<frameset rows=\"100%,*\" frameborder=\"0\" border=\"0\">"
        "<frame name=\"Main\" src=\"clickc.htm\" marginwidth=\"0\" marginheight=\"0\">"
        "<frame src=\"t2.htm\"></frameset></html>");
    write_file(DIR "clickc.htm",
        "<html><head><title>Click C</title></head><body topmargin=0 leftmargin=0>"
        "<a href=\"t2.htm\" target=\"_blank\"><font size=7>LINKLINK</font></a>"
        "</body></html>");
    /* A frame "Main" whose link targets "main" (7f) or "MAIN" (7g). */
    write_file(DIR "clickh.htm",
        "<html><head><title>Click H</title></head>"
        "<frameset rows=\"100%,*\" frameborder=\"0\" border=\"0\">"
        "<frame name=\"Main\" src=\"clicki.htm\" marginwidth=\"0\" marginheight=\"0\">"
        "<frame src=\"t2.htm\"></frameset></html>");
    write_file(DIR "clicki.htm",
        "<html><head><title>Click I</title></head><body topmargin=0 leftmargin=0>"
        "<a href=\"t2.htm\" target=\"main\"><font size=7>LINKLINK</font></a>"
        "</body></html>");
    write_file(DIR "clickj.htm",
        "<html><head><title>Click J</title></head>"
        "<frameset rows=\"100%,*\" frameborder=\"0\" border=\"0\">"
        "<frame name=\"Main\" src=\"clickk.htm\" marginwidth=\"0\" marginheight=\"0\">"
        "<frame src=\"t2.htm\"></frameset></html>");
    write_file(DIR "clickk.htm",
        "<html><head><title>Click K</title></head><body topmargin=0 leftmargin=0>"
        "<a href=\"t2.htm\" target=\"MAIN\"><font size=7>LINKLINK</font></a>"
        "</body></html>");
    n += wsprintfA(big + n,
        "<html><head><title>Click B</title></head><body topmargin=0 leftmargin=0>"
        "<a href=\"#anchor\"><font size=7>LINKLINK</font></a>");
    for (i = 0; i < 120; i++)
        n += wsprintfA(big + n, "<p>line %d</p>", i);
    n += wsprintfA(big + n, "<a name=\"anchor\">anchor here</a>");
    for (i = 0; i < 60; i++)
        n += wsprintfA(big + n, "<p>tail %d</p>", i);
    wsprintfA(big + n, "</body></html>");
    write_file(DIR "clickb.htm", big);
}

static IHTMLDocument2 *get_doc2(void)
{
    IDispatch *d = NULL;
    IHTMLDocument2 *doc = NULL;
    if (SUCCEEDED(g_wb->lpVtbl->get_Document(g_wb, &d)) && d) {
        d->lpVtbl->QueryInterface(d, &IID_IHTMLDocument2, (void **)&doc);
        d->lpVtbl->Release(d);
    }
    return doc;
}

static void log_scroll(const char *prefix)
{
    IHTMLDocument2 *doc = get_doc2();
    IHTMLElement *body = NULL;
    IHTMLTextContainer *tc = NULL;
    long top = (long)SENT;
    HRESULT hr = E_FAIL;
    if (doc) {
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
    put("%s body.scrollTop hr=0x%08lX %ld", prefix, (unsigned long)hr, top);
}

/* The first link's box in the document, from the DOM. */
static int link_box(long *x, long *y, long *w, long *h)
{
    IHTMLDocument2 *doc = get_doc2();
    IHTMLElementCollection *links = NULL;
    IDispatch *item = NULL;
    IHTMLElement *el = NULL;
    VARIANT i0, empty;
    int ok = 0;
    if (!doc)
        return 0;
    i0.vt = VT_I4;
    i0.lVal = 0;
    VariantInit(&empty);
    if (SUCCEEDED(doc->lpVtbl->get_links(doc, &links)) && links) {
        if (SUCCEEDED(links->lpVtbl->item(links, i0, empty, &item)) && item) {
            if (SUCCEEDED(item->lpVtbl->QueryInterface(item, &IID_IHTMLElement, (void **)&el))) {
                el->lpVtbl->get_offsetLeft(el, x);
                el->lpVtbl->get_offsetTop(el, y);
                el->lpVtbl->get_offsetWidth(el, w);
                el->lpVtbl->get_offsetHeight(el, h);
                ok = 1;
                el->lpVtbl->Release(el);
            }
            item->lpVtbl->Release(item);
        }
        links->lpVtbl->Release(links);
    }
    doc->lpVtbl->Release(doc);
    return ok;
}

/* The innermost Internet Explorer_Server window with the largest area: a
   frame's own, in a frameset, and not one of a frame with no height. */
static HWND g_best;
static long g_best_area;

static void find_ies(HWND parent)
{
    HWND c = GetWindow(parent, GW_CHILD);
    while (c) {
        char n[96];
        RECT r;
        n[0] = 0;
        GetClassNameA(c, n, sizeof(n));
        if (seq(n, "Internet Explorer_Server") && !find_class_rec(c, "Internet Explorer_Server")) {
            long area;
            GetWindowRect(c, &r);
            area = (r.right - r.left) * (r.bottom - r.top);
            if (!g_best || area > g_best_area) {
                g_best = c;
                g_best_area = area;
            }
        }
        find_ies(c);
        c = GetWindow(c, GW_HWNDNEXT);
    }
}

static HWND innermost_ies(HWND parent)
{
    g_best = NULL;
    g_best_area = 0;
    find_ies(parent);
    return g_best;
}

static void click_case(const char *label, HWND host, const WCHAR *page, int new_window)
{
    long x = 0, y = 0, w = 0, h = 0;
    HWND ies;
    LPARAM pos;
    nav(label, page, 8000);
    ies = innermost_ies(host);
    if (!ies) {
        /* Another implementation: the innermost window, first child at
           each level. */
        HWND c = GetWindow(host, GW_CHILD);
        ies = c;
        while (c) {
            ies = c;
            c = GetWindow(c, GW_CHILD);
        }
        put("%s: no Internet Explorer_Server window; using the innermost window", label);
        if (!ies)
            return;
    }
    if (!link_box(&x, &y, &w, &h)) {
        /* The box Windows 98 SE's DOM gives for this link. */
        put("%s: no link box from the DOM; using 0,0 228x55", label);
        x = 0;
        y = 0;
        w = 228;
        h = 55;
    }
    put("%s: link box x=%ld y=%ld w=%ld h=%ld; clicking at (%ld,%ld) of that window",
        label, x, y, w, h, x + w / 4, y + h / 2);
    pos = MAKELPARAM(x + w / 4, y + h / 2);
    if (new_window)
        snapshot_top();
    put("=== %s: post WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP", label);
    PostMessageA(ies, WM_MOUSEMOVE, 0, pos);
    PostMessageA(ies, WM_LBUTTONDOWN, MK_LBUTTON, pos);
    PostMessageA(ies, WM_LBUTTONUP, 0, pos);
    wait_nav(6000, 1000);
    log_state("after click:");
    log_scroll(label);
    if (new_window) {
        pump_for(1500);
        list_new_top(1);
        pump_for(1500);
    }
}

static void teardown(HWND host)
{
    IOleObject *ole = NULL;
    if (SUCCEEDED(g_wb->lpVtbl->QueryInterface(g_wb, &IID_IOleObject, (void **)&ole))) {
        HRESULT hr = ole->lpVtbl->Close(ole, OLECLOSE_NOSAVE);
        put("IOleObject::Close hr=0x%08lX", (unsigned long)hr);
        hr = ole->lpVtbl->SetClientSite(ole, NULL);
        put("SetClientSite(NULL) hr=0x%08lX", (unsigned long)hr);
        ole->lpVtbl->Release(ole);
    }
    g_wb->lpVtbl->Release(g_wb);
    g_wb = NULL;
    pump_for(300);
    DestroyWindow(host);
    pump_for(300);
}

void __stdcall start(void)
{
    HWND host;
    HostSite site;
    EventSink e2 = {&kSinkVtbl, 1, &kDiidEvents2, "E2"};
    EventSink e1 = {&kSinkVtbl, 1, &kDiidEvents1, "E1"};
    int pass;

    probe_begin(DIR "WBCLICK.TXT", 300000);
    OleInitialize(NULL);
    make_pages();

    /* Item 13: in-place activation, with and without IDocHostUIHandler. */
    for (pass = 0; pass < 2; pass++) {
        put("##### 13 site %s IDocHostUIHandler", pass == 0 ? "with" : "without");
        host = make_host(640, 480);
        site_init(&site, host, pass == 0);
        g_site_log = 1;
        if (!make_control(&site, host))
            probe_end();
        put("after DoVerb:");
        list_children(host);
        advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");
        nav("13 navigation", WDIR L"plain.htm", 8000);
        list_children(host);
        if (pass == 0) {
            teardown(host);
            continue;
        }
        /* Item 7: link clicks, in the site without IDocHostUIHandler,
           with a v1 sink beside E2. */
        advise(g_self, &kDiidEvents1, (IUnknown *)&e1, "E1");
        click_case("7a link to another file", host, WDIR L"clicka.htm", 0);
        click_case("7b link to #anchor on the same page", host, WDIR L"clickb.htm", 0);
        click_case("7c link with target=_blank", host, WDIR L"clickc.htm", 1);
        click_case("7d link in a frame to another file", host, WDIR L"clickf.htm", 0);
        list_children(host);
        log_document("7d");
        click_case("7e link in a frame with target=_blank", host, WDIR L"clickg.htm", 1);
        click_case("7f link in frame Main with target=main", host, WDIR L"clickh.htm", 1);
        log_document("7f");
        click_case("7g link in frame Main with target=MAIN", host, WDIR L"clickj.htm", 1);
        log_document("7g");
        teardown(host);
    }
    probe_end();
}
