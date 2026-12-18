/* WBPROPS.EXE: Windows 98 SE's WebBrowser control (SHDOCVW.DLL): every
 * IWebBrowser2 property get through the vtable on a bare control, an
 * activated one before any navigation and after one; each put followed by
 * a get; the same through IDispatch (GetIDsOfNames and Invoke), with puts
 * of mismatched types and methods by dispid; QueryInterface for more
 * interfaces; type information; IProvideClassInfo(2); the connection
 * points; IViewObject::Draw; GetUserType; IPersistStreamInit and
 * IPersistPropertyBag; DllGetVersion with three sizes; the control's
 * registry keys; and the EXCEPINFO that Invoke fills for methods that
 * fail. Writes C:\WBPROPS\WBPROPS.TXT. Built without the C
 * runtime (build.cmd).
 */
#include "wbcom.h"

#define DIR "C:\\WBPROPS\\"
#define WDIR L"C:\\WBPROPS\\"

static IWebBrowser2 *W;
static const char *P;

static void g_bstr(const char *n, HRESULT hr, BSTR v)
{
    LB b;
    lb_init(&b);
    lb_f(&b, "%s get_%s hr=0x%08lX ", P, n, (unsigned long)hr);
    if (seq(n, "LocationName") || seq(n, "StatusText"))
        lb_ui_text(&b, v);
    else
        lb_bstr(&b, v);
    lb_end(&b);
    free_bstr(v);
}
static void g_long(const char *n, HRESULT hr, long v)
{
    if ((unsigned long)v == SENT)
        put("%s get_%s hr=0x%08lX unwritten", P, n, (unsigned long)hr);
    else
        put("%s get_%s hr=0x%08lX %ld", P, n, (unsigned long)hr, v);
}
static void g_bool(const char *n, HRESULT hr, VARIANT_BOOL v)
{
    if (v == SENT16)
        put("%s get_%s hr=0x%08lX unwritten", P, n, (unsigned long)hr);
    else
        put("%s get_%s hr=0x%08lX %d", P, n, (unsigned long)hr, (int)v);
}
static void g_disp(const char *n, HRESULT hr, IDispatch *d)
{
    LB b;
    lb_init(&b);
    lb_f(&b, "%s get_%s hr=0x%08lX ", P, n, (unsigned long)hr);
    lb_disp(&b, d);
    lb_end(&b);
    if (d && d != (IDispatch *)SENT_PTR)
        d->lpVtbl->Release(d);
}

#define GB(N) { BSTR v = (BSTR)SENT_PTR; HRESULT hr = W->lpVtbl->get_##N(W, &v); g_bstr(#N, hr, v); }
#define GL(N) { long v = (long)SENT; HRESULT hr = W->lpVtbl->get_##N(W, &v); g_long(#N, hr, v); }
#define GV(N) { VARIANT_BOOL v = SENT16; HRESULT hr = W->lpVtbl->get_##N(W, &v); g_bool(#N, hr, v); }
#define GD(N) { IDispatch *v = (IDispatch *)SENT_PTR; HRESULT hr = W->lpVtbl->get_##N(W, &v); g_disp(#N, hr, v); }

static void all_gets(const char *prefix)
{
    P = prefix;
    GB(Name)
    GB(Type)
    GL(Left)
    GL(Top)
    GL(Width)
    GL(Height)
    GB(LocationName)
    GB(LocationURL)
    GV(Busy)
    GD(Container)
    GD(Parent)
    GD(Application)
    GD(Document)
    GV(TopLevelContainer)
    {
        READYSTATE v = (READYSTATE)SENT;
        HRESULT hr = W->lpVtbl->get_ReadyState(W, &v);
        g_long("ReadyState", hr, (long)v);
    }
    GV(Offline)
    GV(Silent)
    GV(RegisterAsBrowser)
    GV(RegisterAsDropTarget)
    GV(TheaterMode)
    GV(AddressBar)
    GV(Resizable)
    GV(Visible)
    GV(StatusBar)
    GB(StatusText)
    {
        int v = (int)SENT;
        HRESULT hr = W->lpVtbl->get_ToolBar(W, &v);
        g_long("ToolBar", hr, (long)v);
    }
    GV(MenuBar)
    GV(FullScreen)
    GB(FullName)
    GB(Path)
    {
        SHANDLE_PTR v = (SHANDLE_PTR)SENT;
        HRESULT hr = W->lpVtbl->get_HWND(W, &v);
        if ((unsigned long)v == SENT)
            put("%s get_HWND hr=0x%08lX unwritten", P, (unsigned long)hr);
        else
            put("%s get_HWND hr=0x%08lX %s", P, (unsigned long)hr, v ? "nonzero" : "0");
    }
}

static void log_embed_rect(HWND host)
{
    HWND c = GetWindow(host, GW_CHILD);
    if (c) {
        LB b;
        lb_init(&b);
        lb_raw(&b, "  control window: ", -1);
        lb_hwnd_info(&b, c, host);
        lb_end(&b);
    }
}

#define PL(N, V) { HRESULT hr = W->lpVtbl->put_##N(W, V); put("%s put_%s(%ld) hr=0x%08lX", P, #N, (long)(V), (unsigned long)hr); pump_for(200); GL(N) }
#define PV(N, V) { HRESULT hr = W->lpVtbl->put_##N(W, V); put("%s put_%s(%d) hr=0x%08lX", P, #N, (int)(V), (unsigned long)hr); pump_for(200); GV(N) }

static void all_puts(HWND host)
{
    P = "10 put";
    PL(Left, 10)
    PL(Top, 20)
    PL(Width, 300)
    PL(Height, 200)
    log_embed_rect(host);
    PV(Visible, VARIANT_FALSE)
    log_embed_rect(host);
    PV(Visible, VARIANT_TRUE)
    log_embed_rect(host);
    PV(StatusBar, VARIANT_TRUE)
    PV(StatusBar, VARIANT_FALSE)
    {
        HRESULT hr = W->lpVtbl->put_ToolBar(W, 0);
        int v = (int)SENT;
        put("%s put_ToolBar(0) hr=0x%08lX", P, (unsigned long)hr);
        hr = W->lpVtbl->get_ToolBar(W, &v);
        g_long("ToolBar", hr, (long)v);
        hr = W->lpVtbl->put_ToolBar(W, 1);
        put("%s put_ToolBar(1) hr=0x%08lX", P, (unsigned long)hr);
        v = (int)SENT;
        hr = W->lpVtbl->get_ToolBar(W, &v);
        g_long("ToolBar", hr, (long)v);
    }
    PV(MenuBar, VARIANT_FALSE)
    PV(MenuBar, VARIANT_TRUE)
    PV(AddressBar, VARIANT_FALSE)
    PV(AddressBar, VARIANT_TRUE)
    PV(FullScreen, VARIANT_TRUE)
    log_embed_rect(host);
    PV(FullScreen, VARIANT_FALSE)
    log_embed_rect(host);
    PV(TheaterMode, VARIANT_TRUE)
    PV(TheaterMode, VARIANT_FALSE)
    PV(Resizable, VARIANT_FALSE)
    PV(Resizable, VARIANT_TRUE)
    {
        BSTR s = SysAllocString(L"probe status");
        HRESULT hr = W->lpVtbl->put_StatusText(W, s);
        SysFreeString(s);
        put("%s put_StatusText(\"probe status\") hr=0x%08lX", P, (unsigned long)hr);
        GB(StatusText)
    }
    PV(Silent, VARIANT_TRUE)
    PV(Silent, VARIANT_FALSE)
    PV(RegisterAsBrowser, VARIANT_TRUE)
    PV(RegisterAsBrowser, VARIANT_FALSE)
    PV(RegisterAsDropTarget, VARIANT_FALSE)
    PV(RegisterAsDropTarget, VARIANT_TRUE)
    PV(Offline, VARIANT_TRUE)
    PV(Offline, VARIANT_FALSE)
}

/* ---- IDispatch ---- */

static const WCHAR *kPropNames[] = {L"Name", L"Type", L"Left", L"Top", L"Width", L"Height",
    L"LocationName", L"LocationURL", L"Busy", L"Container", L"Parent", L"Application",
    L"Document", L"TopLevelContainer", L"ReadyState", L"Offline", L"Silent",
    L"RegisterAsBrowser", L"RegisterAsDropTarget", L"TheaterMode", L"AddressBar",
    L"Resizable", L"Visible", L"StatusBar", L"StatusText", L"ToolBar", L"MenuBar",
    L"FullScreen", L"FullName", L"Path", L"HWND"};

static DISPID dispid_of(IDispatch *d, const WCHAR *name)
{
    DISPID id = (DISPID)SENT;
    LPOLESTR n = (LPOLESTR)name;
    d->lpVtbl->GetIDsOfNames(d, &IID_NULL, &n, 1, LOCALE_USER_DEFAULT, &id);
    return id;
}

static void disp_getprop(IDispatch *d, const WCHAR *name)
{
    DISPID id = dispid_of(d, name);
    DISPPARAMS dp = {NULL, NULL, 0, 0};
    VARIANT r;
    UINT ae = SENT;
    HRESULT hr;
    LB b;
    var_sentinel(&r);
    hr = d->lpVtbl->Invoke(
        d, id, &IID_NULL, LOCALE_USER_DEFAULT, DISPATCH_PROPERTYGET, &dp, &r, NULL, &ae);
    lb_init(&b);
    lb_raw(&b, "10 Invoke GET ", -1);
    lb_wn(&b, name, -1, -1);
    lb_f(&b, " dispid=%ld hr=0x%08lX result ", (long)id, (unsigned long)hr);
    g_ui_args = id == 210 || id == 404;
    lb_var_value(&b, &r, 0);
    g_ui_args = 0;
    lb_end(&b);
    if (r.vt != (VARTYPE)0xCCCC)
        VariantClear(&r);
}

static void disp_putprop(IDispatch *d, const WCHAR *name, VARIANT *v, int named)
{
    DISPID id = dispid_of(d, name);
    DISPID put_id = DISPID_PROPERTYPUT;
    DISPPARAMS dp;
    UINT ae = SENT;
    EXCEPINFO ei;
    HRESULT hr;
    LB b;
    memset(&ei, 0, sizeof(ei));
    dp.rgvarg = v;
    dp.cArgs = 1;
    dp.rgdispidNamedArgs = named ? &put_id : NULL;
    dp.cNamedArgs = named ? 1 : 0;
    hr = d->lpVtbl->Invoke(
        d, id, &IID_NULL, LOCALE_USER_DEFAULT, DISPATCH_PROPERTYPUT, &dp, NULL, &ei, &ae);
    lb_init(&b);
    lb_raw(&b, "10 Invoke PUT ", -1);
    lb_wn(&b, name, -1, -1);
    lb_f(&b, "%s value ", named ? "" : " (no named DISPID_PROPERTYPUT)");
    lb_var_value(&b, v, 0);
    lb_f(&b, " hr=0x%08lX argErr=", (unsigned long)hr);
    if (ae == SENT)
        lb_raw(&b, "unwritten", -1);
    else
        lb_f(&b, "%u", ae);
    lb_end(&b);
    if (ei.bstrSource)
        SysFreeString(ei.bstrSource);
    if (ei.bstrDescription)
        SysFreeString(ei.bstrDescription);
    if (ei.bstrHelpFile)
        SysFreeString(ei.bstrHelpFile);
    pump_for(200);
    disp_getprop(d, name);
}

static void put_bstr(IDispatch *d, const WCHAR *name, const WCHAR *s)
{
    VARIANT v;
    v.vt = VT_BSTR;
    v.bstrVal = SysAllocString(s);
    disp_putprop(d, name, &v, 1);
    SysFreeString(v.bstrVal);
}
static void put_i2(IDispatch *d, const WCHAR *name, short s)
{
    VARIANT v;
    v.vt = VT_I2;
    v.iVal = s;
    disp_putprop(d, name, &v, 1);
}
static void put_bool(IDispatch *d, const WCHAR *name, VARIANT_BOOL s)
{
    VARIANT v;
    v.vt = VT_BOOL;
    v.boolVal = s;
    disp_putprop(d, name, &v, 1);
}

static void gion(IDispatch *d, const WCHAR *a, const WCHAR *b2, UINT n)
{
    LPOLESTR names[2];
    DISPID ids[2];
    HRESULT hr;
    LB b;
    names[0] = (LPOLESTR)a;
    names[1] = (LPOLESTR)b2;
    ids[0] = ids[1] = (DISPID)SENT;
    hr = d->lpVtbl->GetIDsOfNames(d, &IID_NULL, names, n, LOCALE_USER_DEFAULT, ids);
    lb_init(&b);
    lb_raw(&b, "10 GetIDsOfNames(", -1);
    lb_wn(&b, a, -1, -1);
    if (n > 1) {
        lb_raw(&b, ", ", -1);
        lb_wn(&b, b2, -1, -1);
    }
    lb_f(&b, ") hr=0x%08lX ids=", (unsigned long)hr);
    lb_f(&b, (unsigned long)ids[0] == SENT ? "unwritten" : "%ld", (long)ids[0]);
    if (n > 1)
        lb_f(&b, (unsigned long)ids[1] == SENT ? ",unwritten" : ",%ld", (long)ids[1]);
    lb_end(&b);
}

static void invoke_method(IDispatch *d, const char *label, DISPID id, VARIANT *arg)
{
    DISPPARAMS dp = {arg, NULL, arg ? 1u : 0u, 0};
    VARIANT r;
    UINT ae = SENT;
    HRESULT hr;
    LB b;
    var_sentinel(&r);
    put("=== 10 Invoke METHOD %s dispid=%ld", label, (long)id);
    hr = d->lpVtbl->Invoke(d, id, &IID_NULL, LOCALE_USER_DEFAULT, DISPATCH_METHOD, &dp, &r,
        NULL, &ae);
    lb_init(&b);
    lb_f(&b, "10 Invoke METHOD %s hr=0x%08lX result ", label, (unsigned long)hr);
    lb_var_value(&b, &r, 0);
    lb_end(&b);
    wait_nav(3000, 500);
    log_state("after:");
}

static void dispatch_part(void)
{
    IDispatch *d = NULL;
    int i;
    VARIANT v;
    W->lpVtbl->QueryInterface(W, &IID_IDispatch, (void **)&d);
    for (i = 0; i < (int)(sizeof(kPropNames) / sizeof(kPropNames[0])); i++)
        disp_getprop(d, kPropNames[i]);
    put_bstr(d, L"Silent", L"1");
    put_i2(d, L"Silent", 1);
    put_bool(d, L"Silent", VARIANT_TRUE);
    put_bstr(d, L"Silent", L"x");
    put_bool(d, L"Silent", VARIANT_FALSE);
    put_bstr(d, L"Left", L"1");
    put_i2(d, L"Left", 5);
    put_bool(d, L"Left", VARIANT_TRUE);
    put_bstr(d, L"Left", L"x");
    put_i2(d, L"Left", 0);
    put_i2(d, L"StatusText", 5);
    put_bool(d, L"StatusText", VARIANT_TRUE);
    put_bool(d, L"ToolBar", VARIANT_TRUE);
    put_bstr(d, L"ToolBar", L"x");
    put_bstr(d, L"Offline", L"1");
    put_bool(d, L"Offline", VARIANT_FALSE);
    put_bstr(d, L"Visible", L"1");
    v.vt = VT_BOOL;
    v.boolVal = VARIANT_TRUE;
    disp_putprop(d, L"Silent", &v, 0);
    put_bool(d, L"Silent", VARIANT_FALSE);
    put_bstr(d, L"LocationURL", L"x");

    gion(d, L"Refresh", NULL, 1);
    gion(d, L"Refresh2", NULL, 1);
    gion(d, L"Stop", NULL, 1);
    gion(d, L"Navigate", L"URL", 2);
    gion(d, L"Navigate", L"Bogus", 2);
    gion(d, L"NoSuchName", NULL, 1);
    gion(d, L"navigate", NULL, 1);

    invoke_method(d, "Refresh", -550, NULL);
    invoke_method(d, "Refresh2 (no argument)", 105, NULL);
    v.vt = VT_I4;
    v.lVal = 3;
    invoke_method(d, "Refresh2(VT_I4 3)", 105, &v);
    invoke_method(d, "Stop", 106, NULL);
    d->lpVtbl->Release(d);
}

/* A BSTR of EXCEPINFO: unwritten, NULL, or its length and hash. */
static void lb_ei_bstr(LB *b, const char *name, BSTR s)
{
    lb_f(b, " %s=", name);
    if (s == (BSTR)SENT_PTR || !s)
        lb_bstr(b, s);
    else
        lb_hashed(b, s, (int)SysStringLen(s));
}

static void lb_excepinfo(LB *b, EXCEPINFO *ei)
{
    if (ei->wCode == (WORD)0xCCCC)
        lb_raw(b, " wCode=unwritten", -1);
    else
        lb_f(b, " wCode=%u", ei->wCode);
    lb_ei_bstr(b, "source", ei->bstrSource);
    lb_ei_bstr(b, "description", ei->bstrDescription);
    lb_ei_bstr(b, "helpfile", ei->bstrHelpFile);
    if (ei->dwHelpContext == SENT)
        lb_raw(b, " helpcontext=unwritten", -1);
    else
        lb_f(b, " helpcontext=%lu", ei->dwHelpContext);
    lb_f(b, " deferred=%s",
        ei->pfnDeferredFillIn == SENT_PTR ? "unwritten" : (ei->pfnDeferredFillIn ? "set" : "NULL"));
    if (ei->scode == (SCODE)SENT)
        lb_raw(b, " scode=unwritten", -1);
    else
        lb_f(b, " scode=0x%08lX", (unsigned long)ei->scode);
}

/* Invoke of a method that fails, with an EXCEPINFO given. */
static void invoke_excep(IDispatch *d, const char *label, DISPID id, VARIANT *args, UINT n)
{
    DISPPARAMS dp;
    VARIANT r;
    EXCEPINFO ei;
    UINT ae = SENT;
    HRESULT hr;
    LB b;
    dp.rgvarg = args;
    dp.rgdispidNamedArgs = NULL;
    dp.cArgs = n;
    dp.cNamedArgs = 0;
    var_sentinel(&r);
    memset(&ei, 0xCC, sizeof(ei));
    hr = d->lpVtbl->Invoke(d, id, &IID_NULL, LOCALE_USER_DEFAULT, DISPATCH_METHOD, &dp, &r,
        &ei, &ae);
    lb_init(&b);
    lb_f(&b, "14 Invoke METHOD %s dispid=%ld hr=0x%08lX argErr=", label, (long)id,
        (unsigned long)hr);
    lb_f(&b, ae == SENT ? "unwritten" : "%u", ae);
    lb_raw(&b, " result ", -1);
    lb_var_value(&b, &r, 0);
    lb_end(&b);
    lb_init(&b);
    lb_raw(&b, "14   EXCEPINFO", -1);
    lb_excepinfo(&b, &ei);
    lb_end(&b);
    if (ei.pfnDeferredFillIn && ei.pfnDeferredFillIn != SENT_PTR) {
        HRESULT h2 = ei.pfnDeferredFillIn(&ei);
        lb_init(&b);
        lb_f(&b, "14   after pfnDeferredFillIn hr=0x%08lX:", (unsigned long)h2);
        lb_excepinfo(&b, &ei);
        lb_end(&b);
    }
    pump_for(300);
}

/* Item 14: GoBack and GoForward with no history, ClientToWindow,
   PutProperty, ExecWB with a command the control doesn't have, and Quit,
   through Invoke with an EXCEPINFO. */
static void excep_part(void)
{
    IDispatch *d = NULL;
    VARIANT a[4];
    long cx = 100, cy = 100;
    W->lpVtbl->QueryInterface(W, &IID_IDispatch, (void **)&d);
    invoke_excep(d, "GoBack", 100, NULL, 0);
    invoke_excep(d, "GoForward", 101, NULL, 0);
    /* ClientToWindow(pcx, pcy): rgvarg holds the last argument first. */
    a[0].vt = VT_BYREF | VT_I4;
    a[0].plVal = &cy;
    a[1].vt = VT_BYREF | VT_I4;
    a[1].plVal = &cx;
    invoke_excep(d, "ClientToWindow", 301, a, 2);
    put("14   cx=%ld cy=%ld", cx, cy);
    /* PutProperty("probe", 1) */
    a[0].vt = VT_I4;
    a[0].lVal = 1;
    a[1].vt = VT_BSTR;
    a[1].bstrVal = SysAllocString(L"probe");
    invoke_excep(d, "PutProperty", 302, a, 2);
    SysFreeString(a[1].bstrVal);
    /* ExecWB(9999, OLECMDEXECOPT_DODEFAULT, VT_EMPTY, VT_EMPTY) */
    VariantInit(&a[0]);
    VariantInit(&a[1]);
    a[2].vt = VT_I4;
    a[2].lVal = 0;
    a[3].vt = VT_I4;
    a[3].lVal = 9999;
    invoke_excep(d, "ExecWB(9999)", 502, a, 4);
    invoke_excep(d, "Quit", 300, NULL, 0);
    d->lpVtbl->Release(d);
}

/* ---- item 11 ---- */

static void log_typeinfo(const char *prefix, ITypeInfo *ti)
{
    TYPEATTR *ta = NULL;
    BSTR name = (BSTR)SENT_PTR;
    ITypeLib *tl = NULL;
    UINT idx = SENT;
    HRESULT hr = ti->lpVtbl->GetTypeAttr(ti, &ta);
    LB b;
    lb_init(&b);
    lb_f(&b, "%s GetTypeAttr hr=0x%08lX", prefix, (unsigned long)hr);
    if (SUCCEEDED(hr) && ta) {
        lb_raw(&b, " guid=", -1);
        lb_guid(&b, &ta->guid);
        lb_f(&b, " typekind=%d cFuncs=%u cVars=%u cImplTypes=%u flags=0x%X", ta->typekind,
            ta->cFuncs, ta->cVars, ta->cImplTypes, ta->wTypeFlags);
        ti->lpVtbl->ReleaseTypeAttr(ti, ta);
    }
    lb_end(&b);
    hr = ti->lpVtbl->GetDocumentation(ti, MEMBERID_NIL, &name, NULL, NULL, NULL);
    lb_init(&b);
    lb_f(&b, "%s GetDocumentation hr=0x%08lX name ", prefix, (unsigned long)hr);
    lb_bstr(&b, name);
    lb_end(&b);
    free_bstr(name);
    hr = ti->lpVtbl->GetContainingTypeLib(ti, &tl, &idx);
    if (SUCCEEDED(hr) && tl) {
        TLIBATTR *la = NULL;
        lb_init(&b);
        lb_f(&b, "%s GetContainingTypeLib hr=0x%08lX index=%u", prefix, (unsigned long)hr, idx);
        if (SUCCEEDED(tl->lpVtbl->GetLibAttr(tl, &la)) && la) {
            lb_raw(&b, " lib=", -1);
            lb_guid(&b, &la->guid);
            lb_f(&b, " version=%u.%u", la->wMajorVerNum, la->wMinorVerNum);
            tl->lpVtbl->ReleaseTLibAttr(tl, la);
        }
        lb_end(&b);
        tl->lpVtbl->Release(tl);
    } else {
        put("%s GetContainingTypeLib hr=0x%08lX", prefix, (unsigned long)hr);
    }
}

static const GUID kIidObjectSafety = {
    0xCB5BDC81, 0x93C1, 0x11CF, {0x8F, 0x20, 0x00, 0x80, 0x5F, 0x2C, 0xD0, 0x64}};

static void qi_list(IUnknown *u)
{
    const GUID *iids[] = {&IID_IOleCommandTarget, &IID_IServiceProvider, &IID_IObjectWithSite,
        &IID_IDataObject, &IID_IOleWindow, &IID_IOleInPlaceObjectWindowless,
        &IID_IViewObject, &IID_IViewObjectEx, &IID_IQuickActivate, &IID_IPersistStream,
        &kIidIPersistHistory, &IID_IHTMLDocument2, &IID_IProvideClassInfo,
        &IID_IPersistFile, &IID_IOleDocument, &IID_IOleContainer, &IID_IExternalConnection,
        &IID_IRunnableObject, &IID_IOleCache, &IID_ISpecifyPropertyPages,
        &IID_IPerPropertyBrowsing, &IID_IPointerInactive, &IID_IOleDocumentView,
        &kIidObjectSafety, &IID_ISupportErrorInfo};
    int i;
    for (i = 0; i < (int)(sizeof(iids) / sizeof(iids[0])); i++) {
        void *p = NULL;
        HRESULT hr = u->lpVtbl->QueryInterface(u, iids[i], &p);
        LB b;
        lb_init(&b);
        lb_raw(&b, "11 QI ", -1);
        lb_iid(&b, iids[i]);
        lb_f(&b, " -> 0x%08lX", (unsigned long)hr);
        lb_end(&b);
        if (SUCCEEDED(hr) && p)
            ((IUnknown *)p)->lpVtbl->Release((IUnknown *)p);
    }
}

static void draw_case(IUnknown *u, const char *prefix)
{
    IViewObject *vo = NULL;
    HDC screen = GetDC(NULL), mem = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 200, 150), old;
    RECT r = {0, 0, 200, 150};
    RECTL rl = {0, 0, 200, 150};
    HBRUSH br = CreateSolidBrush(RGB(255, 0, 255));
    HRESULT hr;
    int x, y, changed = 0;
    old = (HBITMAP)SelectObject(mem, bmp);
    FillRect(mem, &r, br);
    hr = u->lpVtbl->QueryInterface(u, &IID_IViewObject, (void **)&vo);
    if (SUCCEEDED(hr) && vo) {
        hr = vo->lpVtbl->Draw(vo, DVASPECT_CONTENT, -1, NULL, NULL, NULL, mem, &rl, NULL, NULL, 0);
        for (y = 2; y < 150; y += 10)
            for (x = 2; x < 200; x += 10)
                if (GetPixel(mem, x, y) != RGB(255, 0, 255))
                    changed++;
        put("%s IViewObject::Draw hr=0x%08lX; %d of 300 sampled pixels changed; "
            "pixel(5,5)=0x%06lX pixel(100,75)=0x%06lX",
            prefix, (unsigned long)hr, changed, GetPixel(mem, 5, 5), GetPixel(mem, 100, 75));
        vo->lpVtbl->Release(vo);
    } else {
        put("%s QI(IViewObject) hr=0x%08lX", prefix, (unsigned long)hr);
    }
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteObject(br);
    DeleteDC(mem);
    ReleaseDC(NULL, screen);
}

/* The size and first bytes of an HGLOBAL stream, read from its memory. */
static void log_stream(const char *prefix, IStream *st)
{
    HGLOBAL hg = NULL;
    HRESULT hr = GetHGlobalFromStream(st, &hg);
    static LB b;
    lb_init(&b);
    lb_f(&b, "%s stream: GetHGlobalFromStream hr=0x%08lX", prefix, (unsigned long)hr);
    if (SUCCEEDED(hr) && hg) {
        ULARGE_INTEGER pos;
        LARGE_INTEGER z;
        DWORD n, i;
        unsigned char *p;
        z.QuadPart = 0;
        pos.LowPart = SENT;
        hr = st->lpVtbl->Seek(st, z, STREAM_SEEK_CUR, &pos);
        n = pos.LowPart;
        lb_f(&b, " Seek(CUR) hr=0x%08lX written=%lu bytes:", (unsigned long)hr, n);
        p = (unsigned char *)GlobalLock(hg);
        if (p && n != SENT) {
            for (i = 0; i < n && i < 96; i++)
                lb_f(&b, " %02X", p[i]);
        }
        if (p)
            GlobalUnlock(hg);
    }
    lb_end(&b);
}

static IUnknown *fresh(void)
{
    IUnknown *u = NULL;
    CoCreateInstance(&kClsidWebBrowser, NULL, CLSCTX_INPROC_SERVER, &IID_IUnknown, (void **)&u);
    return u;
}

static void stream_case(const char *prefix, IUnknown *u, IStream **saved)
{
    IPersistStreamInit *ps = NULL;
    ULARGE_INTEGER sz;
    HRESULT hr;
    IStream *st = NULL;
    LB b;
    if (FAILED(u->lpVtbl->QueryInterface(u, &IID_IPersistStreamInit, (void **)&ps)))
        return;
    sz.LowPart = SENT;
    sz.HighPart = SENT;
    hr = ps->lpVtbl->GetSizeMax(ps, &sz);
    put("%s GetSizeMax hr=0x%08lX low=%lu high=%lu", prefix, (unsigned long)hr, sz.LowPart,
        sz.HighPart);
    hr = ps->lpVtbl->IsDirty(ps);
    put("%s IsDirty hr=0x%08lX", prefix, (unsigned long)hr);
    hr = CreateStreamOnHGlobal(NULL, TRUE, &st);
    put("%s CreateStreamOnHGlobal hr=0x%08lX; calling Save(fClearDirty=TRUE)", prefix,
        (unsigned long)hr);
    hr = ps->lpVtbl->Save(ps, st, TRUE);
    put("%s Save returned hr=0x%08lX", prefix, (unsigned long)hr);
    log_stream(prefix, st);
    hr = ps->lpVtbl->IsDirty(ps);
    put("%s IsDirty after Save hr=0x%08lX", prefix, (unsigned long)hr);
    if (saved)
        *saved = st;
    else
        st->lpVtbl->Release(st);
    ps->lpVtbl->Release(ps);
}

/* A property bag that logs what is read from or written to it. */
typedef struct {
    const IPropertyBagVtbl *lpVtbl;
    LONG refs;
} Bag;
static HRESULT STDMETHODCALLTYPE bag_qi(IPropertyBag *t, REFIID iid, void **p)
{
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IPropertyBag)) {
        *p = t;
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE bag_addref(IPropertyBag *t) { return ++((Bag *)t)->refs; }
static ULONG STDMETHODCALLTYPE bag_release(IPropertyBag *t) { return --((Bag *)t)->refs; }
static HRESULT STDMETHODCALLTYPE bag_read(IPropertyBag *t, LPCOLESTR n, VARIANT *v, IErrorLog *e)
{
    LB b;
    (void)t;
    lb_init(&b);
    lb_raw(&b, "11 bag Read ", -1);
    lb_wn(&b, n, -1, -1);
    lb_f(&b, " vt asked=0x%04X errlog=%s -> E_INVALIDARG", v ? v->vt : 0, e ? "obj" : "NULL");
    lb_end(&b);
    return E_INVALIDARG;
}
static HRESULT STDMETHODCALLTYPE bag_write(IPropertyBag *t, LPCOLESTR n, VARIANT *v)
{
    LB b;
    (void)t;
    lb_init(&b);
    lb_raw(&b, "11 bag Write ", -1);
    lb_wn(&b, n, -1, -1);
    lb_raw(&b, " ", 1);
    lb_var_value(&b, v, 0);
    lb_end(&b);
    return S_OK;
}
static const IPropertyBagVtbl kBagVtbl = {bag_qi, bag_addref, bag_release, bag_read, bag_write};

/* The persistence cases run each in a child process of the probe
   (WBPROPS.EXE CASE), which writes C:\WBPROPS\C_CASE.TXT: on Windows 98
   SE, IPersistStreamInit::Save on a control with no site ends the
   program with an illegal operation. The parent waits for the child, logs
   its exit code and copies its log. */

static void stream_load_into(const char *prefix, IUnknown *u, IStream *st)
{
    IPersistStreamInit *ps = NULL;
    LARGE_INTEGER z;
    HRESULT hr;
    z.QuadPart = 0;
    st->lpVtbl->Seek(st, z, STREAM_SEEK_SET, NULL);
    u->lpVtbl->QueryInterface(u, &IID_IPersistStreamInit, (void **)&ps);
    put("%s: Load ...", prefix);
    hr = ps->lpVtbl->Load(ps, st);
    put("%s: Load hr=0x%08lX", prefix, (unsigned long)hr);
    ps->lpVtbl->Release(ps);
}

static void init_new(const char *prefix, IUnknown *u)
{
    IPersistStreamInit *ps = NULL;
    HRESULT hr;
    u->lpVtbl->QueryInterface(u, &IID_IPersistStreamInit, (void **)&ps);
    hr = ps->lpVtbl->InitNew(ps);
    put("%s InitNew hr=0x%08lX", prefix, (unsigned long)hr);
    hr = ps->lpVtbl->InitNew(ps);
    put("%s second InitNew hr=0x%08lX", prefix, (unsigned long)hr);
    ps->lpVtbl->Release(ps);
}

static IUnknown *activated(void)
{
    static HostSite site;
    HWND host = make_host(640, 480);
    site_init(&site, host, 0);
    g_site_log = 0;
    if (!make_control(&site, host))
        return NULL;
    return g_self;
}

static void child_main(const char *c)
{
    IStream *st = NULL;
    HRESULT hr;
    if (seq(c, "s1")) {
        IUnknown *a = fresh();
        put("s1: a control with no site, after InitNew");
        init_new("s1", a);
        stream_case("s1", a, &st);
        stream_load_into("s1 into the same control", a, st);
        a = fresh();
        stream_load_into("s1 into a fresh control", a, st);
        stream_case("s1 after that Load", a, NULL);
    } else if (seq(c, "s2")) {
        IUnknown *a = fresh();
        put("s2: a control with no site, no InitNew");
        stream_case("s2", a, NULL);
    } else if (seq(c, "s3")) {
        IUnknown *a = activated();
        put("s3: an activated control, before any navigation");
        stream_case("s3", a, &st);
        stream_load_into("s3 into a fresh control", fresh(), st);
    } else if (seq(c, "s4")) {
        IUnknown *a = activated();
        write_file(DIR "plain.htm",
            "<html><head><title>Plain Title</title></head><body>Plain body</body></html>");
        put("s4: an activated control after a navigation");
        nav("s4 navigation", WDIR L"plain.htm", 8000);
        stream_case("s4", a, &st);
        stream_load_into("s4 into the same control", a, st);
        stream_load_into("s4 into a fresh control", fresh(), st);
    } else if (seq(c, "b1")) {
        IUnknown *a = fresh();
        IPersistPropertyBag *pb = NULL;
        Bag bag = {&kBagVtbl, 1};
        a->lpVtbl->QueryInterface(a, &IID_IPersistPropertyBag, (void **)&pb);
        put("b1: IPersistPropertyBag::Load on a control with no site:");
        hr = pb->lpVtbl->Load(pb, (IPropertyBag *)&bag, NULL);
        put("b1: Load hr=0x%08lX", (unsigned long)hr);
        put("b1: Save(fClearDirty=TRUE, fSaveAll=TRUE):");
        hr = pb->lpVtbl->Save(pb, (IPropertyBag *)&bag, TRUE, TRUE);
        put("b1: Save hr=0x%08lX", (unsigned long)hr);
        pb->lpVtbl->Release(pb);
    } else if (seq(c, "b2")) {
        IUnknown *a = fresh();
        IPersistPropertyBag *pb = NULL;
        Bag bag = {&kBagVtbl, 1};
        a->lpVtbl->QueryInterface(a, &IID_IPersistPropertyBag, (void **)&pb);
        hr = pb->lpVtbl->InitNew(pb);
        put("b2: IPersistPropertyBag::InitNew on a control with no site hr=0x%08lX",
            (unsigned long)hr);
        put("b2: Save(fClearDirty=TRUE, fSaveAll=FALSE):");
        hr = pb->lpVtbl->Save(pb, (IPropertyBag *)&bag, TRUE, FALSE);
        put("b2: Save hr=0x%08lX", (unsigned long)hr);
        pb->lpVtbl->Release(pb);
    } else if (seq(c, "b3")) {
        IUnknown *a = activated();
        IPersistPropertyBag *pb = NULL;
        Bag bag = {&kBagVtbl, 1};
        a->lpVtbl->QueryInterface(a, &IID_IPersistPropertyBag, (void **)&pb);
        put("b3: Save(fClearDirty=TRUE, fSaveAll=TRUE) on an activated control:");
        hr = pb->lpVtbl->Save(pb, (IPropertyBag *)&bag, TRUE, TRUE);
        put("b3: Save hr=0x%08lX", (unsigned long)hr);
        pb->lpVtbl->Release(pb);
    }
}

static void run_child(const char *c)
{
    char cmd[300], exe[260], path[160];
    static char buf[16384];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD w, code = SENT, got = 0, from = 0, k;
    HANDLE in;
    GetModuleFileNameA(NULL, exe, sizeof(exe));
    wsprintfA(cmd, "%s %s", exe, c);
    wsprintfA(path, DIR "C_%s.TXT", c);
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    put("11 persistence case %s, in a child process:", c);
    if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        put("11   CreateProcess failed err=%lu", GetLastError());
        return;
    }
    w = WaitForSingleObject(pi.hProcess, 40000);
    if (w != WAIT_OBJECT_0)
        TerminateProcess(pi.hProcess, 99);
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    in = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING,
        0, 0);
    if (in != INVALID_HANDLE_VALUE) {
        ReadFile(in, buf, sizeof(buf) - 1, &got, 0);
        CloseHandle(in);
    }
    buf[got] = 0;
    for (k = 0; k <= got; k++) {
        if (k == got || buf[k] == '\n') {
            DWORD e = k;
            if (e > from && buf[e - 1] == '\r')
                e--;
            if (e > from) {
                LB b;
                lb_init(&b);
                lb_raw(&b, "11   ", -1);
                lb_raw(&b, buf + from, (int)(e - from));
                lb_end(&b);
            }
            from = k + 1;
        }
    }
    put("11   child %s: wait=%lu exit code=0x%08lX (0 when it ended normally)", c, w, code);
}

static void persist_part(void)
{
    static const char *cases[] = {"s1", "s2", "s3", "s4", "b1", "b2", "b3"};
    int i;
    for (i = 0; i < 7; i++)
        run_child(cases[i]);
}

static void misc_part(IUnknown *u)
{
    IDispatch *d = NULL;
    IProvideClassInfo2 *pci = NULL;
    IConnectionPointContainer *cpc = NULL;
    IOleObject *ole = NULL;
    HRESULT hr;
    int k;

    qi_list(u);
    u->lpVtbl->QueryInterface(u, &IID_IDispatch, (void **)&d);
    {
        UINT n = SENT;
        ITypeInfo *ti = (ITypeInfo *)SENT_PTR;
        hr = d->lpVtbl->GetTypeInfoCount(d, &n);
        put("11 GetTypeInfoCount hr=0x%08lX %s%lu", (unsigned long)hr,
            n == SENT ? "unwritten " : "", (unsigned long)n);
        hr = d->lpVtbl->GetTypeInfo(d, 0, LOCALE_USER_DEFAULT, &ti);
        put("11 GetTypeInfo(0) hr=0x%08lX %s", (unsigned long)hr,
            ti == (ITypeInfo *)SENT_PTR ? "unwritten" : (ti ? "obj" : "NULL"));
        if (SUCCEEDED(hr) && ti && ti != (ITypeInfo *)SENT_PTR) {
            log_typeinfo("11 GetTypeInfo(0):", ti);
            ti->lpVtbl->Release(ti);
        }
        ti = (ITypeInfo *)SENT_PTR;
        hr = d->lpVtbl->GetTypeInfo(d, 1, LOCALE_USER_DEFAULT, &ti);
        put("11 GetTypeInfo(1) hr=0x%08lX", (unsigned long)hr);
        if (SUCCEEDED(hr) && ti && ti != (ITypeInfo *)SENT_PTR)
            ti->lpVtbl->Release(ti);
    }
    d->lpVtbl->Release(d);

    if (SUCCEEDED(u->lpVtbl->QueryInterface(u, &IID_IProvideClassInfo2, (void **)&pci))) {
        ITypeInfo *ti = (ITypeInfo *)SENT_PTR;
        hr = pci->lpVtbl->GetClassInfo(pci, &ti);
        put("11 GetClassInfo hr=0x%08lX", (unsigned long)hr);
        if (SUCCEEDED(hr) && ti && ti != (ITypeInfo *)SENT_PTR) {
            log_typeinfo("11 GetClassInfo:", ti);
            ti->lpVtbl->Release(ti);
        }
        for (k = 0; k < 3; k++) {
            GUID g;
            static LB b;
            memset(&g, 0xCC, sizeof(g));
            hr = pci->lpVtbl->GetGUID(pci, k, &g);
            lb_init(&b);
            lb_f(&b, "11 GetGUID(%d) hr=0x%08lX ", k, (unsigned long)hr);
            lb_guid(&b, &g);
            lb_end(&b);
        }
        pci->lpVtbl->Release(pci);
    }

    if (SUCCEEDED(u->lpVtbl->QueryInterface(u, &IID_IConnectionPointContainer, (void **)&cpc))) {
        IEnumConnectionPoints *en = NULL;
        hr = cpc->lpVtbl->EnumConnectionPoints(cpc, &en);
        put("11 EnumConnectionPoints hr=0x%08lX", (unsigned long)hr);
        if (SUCCEEDED(hr) && en) {
            IConnectionPoint *cp = NULL;
            ULONG got = 0;
            int count = 0;
            while (en->lpVtbl->Next(en, 1, &cp, &got) == S_OK && got == 1 && count < 20) {
                IID iid;
                static LB b;
                memset(&iid, 0xCC, sizeof(iid));
                hr = cp->lpVtbl->GetConnectionInterface(cp, &iid);
                lb_init(&b);
                lb_f(&b, "11   point %d GetConnectionInterface hr=0x%08lX ", count,
                    (unsigned long)hr);
                lb_iid(&b, &iid);
                lb_end(&b);
                cp->lpVtbl->Release(cp);
                count++;
            }
            put("11   %d points", count);
            en->lpVtbl->Release(en);
        }
        cpc->lpVtbl->Release(cpc);
    }

    if (SUCCEEDED(u->lpVtbl->QueryInterface(u, &IID_IOleObject, (void **)&ole))) {
        for (k = 1; k <= 3; k++) {
            LPOLESTR s = (LPOLESTR)SENT_PTR;
            static LB b;
            hr = ole->lpVtbl->GetUserType(ole, k, &s);
            lb_init(&b);
            lb_f(&b, "11 GetUserType(%d) hr=0x%08lX ", k, (unsigned long)hr);
            if (s == (LPOLESTR)SENT_PTR)
                lb_raw(&b, "unwritten", -1);
            else if (!s)
                lb_raw(&b, "NULL", -1);
            else {
                lb_wn(&b, s, -1, -1);
                CoTaskMemFree(s);
            }
            lb_end(&b);
        }
        ole->lpVtbl->Release(ole);
    }
}

static void dll_version(void)
{
    HMODULE h = LoadLibraryA("SHDOCVW.DLL");
    typedef HRESULT(CALLBACK * DGV)(void *);
    DGV dgv = h ? (DGV)GetProcAddress(h, "DllGetVersion") : NULL;
    DWORD buf[8];
    static const DWORD sizes[] = {20, 24, 32, 16};
    int i, k;
    if (!dgv) {
        put("11 no DllGetVersion");
        return;
    }
    for (i = 0; i < 4; i++) {
        LB b;
        HRESULT hr;
        memset(buf, 0xCC, sizeof(buf));
        buf[0] = sizes[i];
        hr = dgv(buf);
        lb_init(&b);
        lb_f(&b, "11 DllGetVersion(cbSize=%lu) hr=0x%08lX dwords:", sizes[i], (unsigned long)hr);
        for (k = 0; k < 8; k++)
            lb_f(&b, " %08lX", buf[k]);
        lb_end(&b);
    }
}

/* ---- item 14 ---- */

static void reg_dump(HKEY root, const char *path, int depth)
{
    HKEY k;
    LONG r = RegOpenKeyExA(root, path, 0, KEY_READ, &k);
    DWORD i;
    if (r != ERROR_SUCCESS) {
        put("14 [HKCR\\%s] open err=%ld", path, r);
        return;
    }
    put("14 [HKCR\\%s]", path);
    for (i = 0;; i++) {
        static char name[256];
        static unsigned char data[512];
        DWORD nl = sizeof(name), dl = sizeof(data), type = 0, j;
        static LB b;
        r = RegEnumValueA(k, i, name, &nl, NULL, &type, data, &dl);
        if (r == ERROR_NO_MORE_ITEMS)
            break;
        if (r != ERROR_SUCCESS) {
            put("14   value %lu err=%ld", i, r);
            break;
        }
        lb_init(&b);
        lb_f(&b, "14   \"%s\" type=%lu len=%lu ", nl ? name : "@", type, dl);
        if (type == REG_SZ || type == REG_EXPAND_SZ) {
            data[dl < sizeof(data) ? dl : sizeof(data) - 1] = 0;
            lb_raw(&b, "\"", 1);
            lb_raw(&b, (char *)data, -1);
            lb_raw(&b, "\"", 1);
        } else if (type == REG_DWORD && dl == 4) {
            lb_f(&b, "0x%08lX", *(DWORD *)data);
        } else {
            for (j = 0; j < dl && j < 128; j++)
                lb_f(&b, " %02X", data[j]);
        }
        lb_end(&b);
    }
    for (i = 0;; i++) {
        char sub[256], full[512];
        DWORD sl = sizeof(sub);
        FILETIME ft;
        r = RegEnumKeyExA(k, i, sub, &sl, NULL, NULL, NULL, &ft);
        if (r != ERROR_SUCCESS)
            break;
        wsprintfA(full, "%s\\%s", path, sub);
        reg_dump(root, full, depth + 1);
    }
    RegCloseKey(k);
}

void __stdcall start(void)
{
    HWND host;
    HostSite site;
    EventSink e2 = {&kSinkVtbl, 1, &kDiidEvents2, "E2"};
    IUnknown *bare;
    const char *cl = GetCommandLineA();
    const char *arg = cl + slen(cl);

    /* The title of Windows' dialogs about this program is its name. */
    our_text_a("Wbprops", -1);
    /* The last word of the command line names a child's case. */
    while (arg > cl && arg[-1] == ' ')
        arg--;
    {
        const char *e = arg;
        char name[8];
        int n;
        while (arg > cl && arg[-1] != ' ')
            arg--;
        n = (int)(e - arg);
        if (n == 2 && arg[0] >= 'a' && arg[0] <= 'z') {
            char path[64];
            name[0] = arg[0];
            name[1] = arg[1];
            name[2] = 0;
            wsprintfA(path, DIR "C_%s.TXT", name);
            probe_begin(path, 25000);
            OleInitialize(NULL);
            child_main(name);
            probe_end();
        }
    }

    probe_begin(DIR "WBPROPS.TXT", 700000);
    OleInitialize(NULL);
    write_file(DIR "plain.htm",
        "<html><head><title>Plain Title</title></head><body>Plain body</body></html>");

    dll_version();
    reg_dump(HKEY_CLASSES_ROOT, "CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}", 0);
    reg_dump(HKEY_CLASSES_ROOT, "CLSID\\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}", 0);
    reg_dump(HKEY_CLASSES_ROOT, "Shell.Explorer", 0);
    reg_dump(HKEY_CLASSES_ROOT, "Shell.Explorer.1", 0);
    reg_dump(HKEY_CLASSES_ROOT, "Shell.Explorer.2", 0);

    /* Item 10 and 11 on a bare control (no site). */
    bare = fresh();
    if (bare) {
        bare->lpVtbl->QueryInterface(bare, &kIidWebBrowser2, (void **)&W);
        g_self = bare;
        all_gets("10 bare");
        misc_part(bare);
        draw_case(bare, "11 bare");
        W->lpVtbl->Release(W);
        bare->lpVtbl->Release(bare);
    }
    persist_part();

    host = make_host(640, 480);
    site_init(&site, host, 0);
    g_site_log = 0;
    if (!make_control(&site, host))
        probe_end();
    W = g_wb;
    advise(g_self, &kDiidEvents2, (IUnknown *)&e2, "E2");
    all_gets("10 activated, before navigation");
    draw_case(g_self, "11 activated, before navigation");
    nav("10 navigation", WDIR L"plain.htm", 8000);
    all_gets("10 after navigation");
    draw_case(g_self, "11 after navigation");
    misc_part(g_self);
    dispatch_part();
    excep_part();
    all_puts(host);
    all_gets("10 after the puts");

    W->lpVtbl->Release(W);
    probe_end();
}
