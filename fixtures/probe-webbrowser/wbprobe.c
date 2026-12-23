/* Probe Windows 98 SE's SHDOCVW.DLL WebBrowser ActiveX control:
 * DllGetVersion, registry keys, QueryInterface, GetMiscStatus, GetExtent,
 * GetControlInfo, IWebBrowser2 defaults/methods, IConnectionPointContainer,
 * and in-place activation window styles/border.
 */
#define COBJMACROS
#define CINTERFACE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ole2.h>
#include <olectl.h>
#include <exdisp.h>
#include <shlwapi.h>
#include <stdio.h>

static FILE *out;

static const GUID kClsidWebBrowser = {
    0x8856F961, 0x340A, 0x11D0, {0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2}
};
static const GUID kClsidWebBrowserV1 = {
    0xEAB22AC3, 0x30C1, 0x11CF, {0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B}
};
static const GUID kIidWebBrowser = {
    0xEAB22AC1, 0x30C1, 0x11CF, {0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B}
};
static const GUID kIidWebBrowserApp = {
    0x0002DF05, 0x0000, 0x0000, {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
};
static const GUID kIidWebBrowser2 = {
    0xD30C1661, 0xCDAF, 0x11D0, {0x8A, 0x3E, 0x00, 0xC0, 0x4F, 0xC9, 0xE2, 0x6E}
};
static const GUID kDiidEvents2 = {
    0x34A715A0, 0x6587, 0x11D0, {0x92, 0x4A, 0x00, 0x20, 0xAF, 0xC7, 0xAC, 0x4D}
};
static const GUID kDiidEvents1 = {
    0xEAB22AC2, 0x30C1, 0x11CF, {0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B}
};

static void print_guid(const char *label, const GUID *g) {
    fprintf(out, "%s={%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}\n",
        label, g->Data1, g->Data2, g->Data3,
        g->Data4[0], g->Data4[1], g->Data4[2], g->Data4[3],
        g->Data4[4], g->Data4[5], g->Data4[6], g->Data4[7]);
}

static void print_reg(const char *subkey, const char *valname) {
    HKEY hk = NULL;
    char buf[256] = {0};
    DWORD len = sizeof(buf), type = 0;
    LONG r = RegOpenKeyExA(HKEY_CLASSES_ROOT, subkey, 0, KEY_READ, &hk);
    if (r != ERROR_SUCCESS) {
        fprintf(out, "reg %s [%s]: err=%ld\n", subkey, valname ? valname : "@", r);
        return;
    }
    r = RegQueryValueExA(hk, valname, NULL, &type, (LPBYTE)buf, &len);
    RegCloseKey(hk);
    if (r != ERROR_SUCCESS) {
        fprintf(out, "reg %s [%s]: qerr=%ld\n", subkey, valname ? valname : "@", r);
    } else {
        fprintf(out, "reg %s [%s]: type=%lu val=%s\n", subkey, valname ? valname : "@", type, buf);
    }
}

static void probe_qi(const char *prefix, IUnknown *unk, const char *name, const GUID *iid) {
    void *p = NULL;
    HRESULT hr = unk->lpVtbl->QueryInterface(unk, iid, &p);
    fprintf(out, "%s.QI(%s)=0x%08lX\n", prefix, name, (unsigned long)hr);
    if (SUCCEEDED(hr) && p) {
        ((IUnknown *)p)->lpVtbl->Release((IUnknown *)p);
    }
}

static void probe_bstr(const char *label, HRESULT hr, BSTR b) {
    if (FAILED(hr)) {
        fprintf(out, "%s: hr=0x%08lX\n", label, (unsigned long)hr);
    } else if (!b) {
        fprintf(out, "%s: hr=0x%08lX <NULL>\n", label, (unsigned long)hr);
    } else {
        char buf[256];
        int n = WideCharToMultiByte(CP_ACP, 0, b, -1, buf, sizeof(buf), NULL, NULL);
        fprintf(out, "%s: hr=0x%08lX \"%s\"\n", label, (unsigned long)hr, n > 0 ? buf : "");
        SysFreeString(b);
    }
}

static void probe_class(const char *tag, const GUID *clsid) {
    IUnknown *unk = NULL;
    HRESULT hr = CoCreateInstance(clsid, NULL, CLSCTX_INPROC_SERVER, &IID_IUnknown, (void **)&unk);
    fprintf(out, "%s.CoCreateInstance=0x%08lX\n", tag, (unsigned long)hr);
    if (FAILED(hr) || !unk) return;

    probe_qi(tag, unk, "IDispatch", &IID_IDispatch);
    probe_qi(tag, unk, "IWebBrowser", &kIidWebBrowser);
    probe_qi(tag, unk, "IWebBrowserApp", &kIidWebBrowserApp);
    probe_qi(tag, unk, "IWebBrowser2", &kIidWebBrowser2);
    probe_qi(tag, unk, "IOleObject", &IID_IOleObject);
    probe_qi(tag, unk, "IOleInPlaceObject", &IID_IOleInPlaceObject);
    probe_qi(tag, unk, "IOleInPlaceActiveObject", &IID_IOleInPlaceActiveObject);
    probe_qi(tag, unk, "IOleControl", &IID_IOleControl);
    probe_qi(tag, unk, "IPersistStreamInit", &IID_IPersistStreamInit);
    probe_qi(tag, unk, "IPersistStorage", &IID_IPersistStorage);
    probe_qi(tag, unk, "IPersistPropertyBag", &IID_IPersistPropertyBag);
    probe_qi(tag, unk, "IViewObject2", &IID_IViewObject2);
    probe_qi(tag, unk, "IProvideClassInfo2", &IID_IProvideClassInfo2);
    probe_qi(tag, unk, "IConnectionPointContainer", &IID_IConnectionPointContainer);

    IPersist *per = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &IID_IPersist, (void **)&per))) {
        CLSID cid = {0};
        hr = per->lpVtbl->GetClassID(per, &cid);
        fprintf(out, "%s.GetClassID=0x%08lX ", tag, (unsigned long)hr);
        print_guid("cid", &cid);
        per->lpVtbl->Release(per);
    }

    IProvideClassInfo2 *pci = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &IID_IProvideClassInfo2, (void **)&pci))) {
        GUID g = {0};
        hr = pci->lpVtbl->GetGUID(pci, 1, &g);
        fprintf(out, "%s.GetGUID(1)=0x%08lX ", tag, (unsigned long)hr);
        print_guid("guid", &g);
        pci->lpVtbl->Release(pci);
    }

    IOleObject *ole = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &IID_IOleObject, (void **)&ole))) {
        DWORD misc = 0;
        hr = ole->lpVtbl->GetMiscStatus(ole, DVASPECT_CONTENT, &misc);
        fprintf(out, "%s.GetMiscStatus=0x%08lX val=0x%08lX\n", tag, (unsigned long)hr, (unsigned long)misc);
        SIZEL sz = {0, 0};
        hr = ole->lpVtbl->GetExtent(ole, DVASPECT_CONTENT, &sz);
        fprintf(out, "%s.GetExtent=0x%08lX cx=%ld cy=%ld\n", tag, (unsigned long)hr, sz.cx, sz.cy);
        ole->lpVtbl->Release(ole);
    }

    IOleControl *ctrl = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &IID_IOleControl, (void **)&ctrl))) {
        CONTROLINFO ci;
        memset(&ci, 0, sizeof(ci));
        ci.cb = sizeof(ci);
        hr = ctrl->lpVtbl->GetControlInfo(ctrl, &ci);
        fprintf(out, "%s.GetControlInfo=0x%08lX cb=%lu cAccel=%u flags=0x%lX\n",
            tag, (unsigned long)hr, ci.cb, ci.cAccel, (unsigned long)ci.dwFlags);
        ctrl->lpVtbl->Release(ctrl);
    }

    IConnectionPointContainer *cpc = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &IID_IConnectionPointContainer, (void **)&cpc))) {
        IConnectionPoint *cp = NULL;
        hr = cpc->lpVtbl->FindConnectionPoint(cpc, &kDiidEvents2, &cp);
        fprintf(out, "%s.FindCP(Events2)=0x%08lX\n", tag, (unsigned long)hr);
        if (cp) { cp->lpVtbl->Release(cp); cp = NULL; }
        hr = cpc->lpVtbl->FindConnectionPoint(cpc, &kDiidEvents1, &cp);
        fprintf(out, "%s.FindCP(Events1)=0x%08lX\n", tag, (unsigned long)hr);
        if (cp) { cp->lpVtbl->Release(cp); cp = NULL; }
        hr = cpc->lpVtbl->FindConnectionPoint(cpc, &IID_IPropertyNotifySink, &cp);
        fprintf(out, "%s.FindCP(PropNotify)=0x%08lX\n", tag, (unsigned long)hr);
        if (cp) { cp->lpVtbl->Release(cp); cp = NULL; }
        hr = cpc->lpVtbl->FindConnectionPoint(cpc, &IID_IUnknown, &cp);
        fprintf(out, "%s.FindCP(IUnknown)=0x%08lX\n", tag, (unsigned long)hr);
        if (cp) { cp->lpVtbl->Release(cp); cp = NULL; }
        cpc->lpVtbl->Release(cpc);
    }

    IWebBrowser2 *wb = NULL;
    if (SUCCEEDED(unk->lpVtbl->QueryInterface(unk, &kIidWebBrowser2, (void **)&wb))) {
        READYSTATE rs = 0;
        VARIANT_BOOL vb = 0;
        long lv = 0;
        int tb = 0;
        BSTR bs = NULL;
        hr = wb->lpVtbl->get_ReadyState(wb, &rs);
        fprintf(out, "%s.ReadyState=0x%08lX val=%d\n", tag, (unsigned long)hr, (int)rs);
        hr = wb->lpVtbl->get_Busy(wb, &vb);
        fprintf(out, "%s.Busy=0x%08lX val=%d\n", tag, (unsigned long)hr, (int)vb);
        hr = wb->lpVtbl->get_Visible(wb, &vb);
        fprintf(out, "%s.Visible=0x%08lX val=%d\n", tag, (unsigned long)hr, (int)vb);
        hr = wb->lpVtbl->get_Offline(wb, &vb);
        fprintf(out, "%s.Offline=0x%08lX val=%d\n", tag, (unsigned long)hr, (int)vb);
        hr = wb->lpVtbl->get_Silent(wb, &vb);
        fprintf(out, "%s.Silent=0x%08lX val=%d\n", tag, (unsigned long)hr, (int)vb);
        hr = wb->lpVtbl->get_ToolBar(wb, &tb);
        fprintf(out, "%s.ToolBar=0x%08lX val=%d\n", tag, (unsigned long)hr, tb);
        hr = wb->lpVtbl->get_HWND(wb, &lv);
        fprintf(out, "%s.HWND=0x%08lX val=0x%lX\n", tag, (unsigned long)hr, (unsigned long)lv);
        hr = wb->lpVtbl->Quit(wb);
        fprintf(out, "%s.Quit=0x%08lX\n", tag, (unsigned long)hr);
        hr = wb->lpVtbl->GoBack(wb);
        fprintf(out, "%s.GoBack=0x%08lX\n", tag, (unsigned long)hr);
        hr = wb->lpVtbl->GoForward(wb);
        fprintf(out, "%s.GoForward=0x%08lX\n", tag, (unsigned long)hr);
        hr = wb->lpVtbl->get_Type(wb, &bs);
        probe_bstr("Type", hr, bs);
        bs = NULL;
        hr = wb->lpVtbl->get_Name(wb, &bs);
        probe_bstr("Name", hr, bs);
        bs = NULL;
        hr = wb->lpVtbl->get_LocationURL(wb, &bs);
        probe_bstr("LocationURL", hr, bs);
        wb->lpVtbl->Release(wb);
    }

    unk->lpVtbl->Release(unk);
}

static void probe_bstr_hex(const char *label, HRESULT hr, BSTR b) {
    if (FAILED(hr)) {
        fprintf(out, "%s: hr=0x%08lX\n", label, (unsigned long)hr);
        return;
    }
    if (!b) {
        fprintf(out, "%s: hr=0x%08lX <NULL>\n", label, (unsigned long)hr);
        return;
    }
    fprintf(out, "%s: hr=0x%08lX \"", label, (unsigned long)hr);
    for (UINT i = 0; i < SysStringLen(b); ++i) {
        WCHAR ch = b[i];
        if (ch >= 0x20 && ch < 0x7F) {
            fputc((char)ch, out);
        } else {
            fprintf(out, "\\u%04X", (unsigned)ch);
        }
    }
    fprintf(out, "\"\n");
    SysFreeString(b);
}

/* Minimal IDispatch helper to read a property by name from an IDispatch*. */
static HRESULT disp_get(IDispatch *disp, const WCHAR *name, VARIANT *res) {
    DISPID id = 0;
    LPOLESTR nm = (LPOLESTR)name;
    HRESULT hr = disp->lpVtbl->GetIDsOfNames(disp, &IID_NULL, &nm, 1, 0, &id);
    if (FAILED(hr)) return hr;
    DISPPARAMS dp = {NULL, NULL, 0, 0};
    VariantInit(res);
    return disp->lpVtbl->Invoke(disp, id, &IID_NULL, 0, DISPATCH_PROPERTYGET, &dp, res, NULL, NULL);
}

static IDispatch *disp_get_obj(IDispatch *disp, const WCHAR *name) {
    VARIANT v;
    if (FAILED(disp_get(disp, name, &v))) return NULL;
    if (v.vt == VT_DISPATCH && v.pdispVal) return v.pdispVal;
    VariantClear(&v);
    return NULL;
}

static void log_disp_prop(const char *label, IDispatch *disp, const WCHAR *name) {
    VARIANT v;
    HRESULT hr = disp_get(disp, name, &v);
    if (FAILED(hr)) {
        fprintf(out, "dom.%s: hr=0x%08lX\n", label, (unsigned long)hr);
        return;
    }
    if (v.vt == VT_I4) {
        fprintf(out, "dom.%s=%ld\n", label, v.lVal);
    } else if (v.vt == VT_BSTR && v.bstrVal) {
        char buf[128] = {0};
        WideCharToMultiByte(CP_ACP, 0, v.bstrVal, -1, buf, sizeof(buf), NULL, NULL);
        fprintf(out, "dom.%s=\"%s\"\n", label, buf);
    } else {
        fprintf(out, "dom.%s: vt=%u\n", label, v.vt);
    }
    VariantClear(&v);
}

/* Minimal DWebBrowserEvents2 sink recording event order and arguments. */
typedef struct {
    const IDispatchVtbl *lpVtbl;
    LONG refs;
    int doc_complete;
} EventSink;

static HRESULT STDMETHODCALLTYPE sink_qi(IDispatch *this, REFIID iid, void **outp) {
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IDispatch) ||
        IsEqualIID(iid, &kDiidEvents2)) {
        *outp = this;
        ((EventSink *)this)->refs++;
        return S_OK;
    }
    *outp = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE sink_addref(IDispatch *this) { return ++((EventSink *)this)->refs; }
static ULONG STDMETHODCALLTYPE sink_release(IDispatch *this) { return --((EventSink *)this)->refs; }
static HRESULT STDMETHODCALLTYPE sink_gtic(IDispatch *t, UINT *p) { (void)t; *p = 0; return S_OK; }
static HRESULT STDMETHODCALLTYPE sink_gti(IDispatch *t, UINT i, LCID l, ITypeInfo **p) {
    (void)t; (void)i; (void)l; (void)p; return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE sink_gion(IDispatch *t, REFIID r, LPOLESTR *n, UINT c, LCID l, DISPID *d) {
    (void)t; (void)r; (void)n; (void)c; (void)l; (void)d; return DISP_E_UNKNOWNNAME;
}
/* FNV-1a of a BSTR's UTF-16 units, each low byte first. */
static unsigned long fnv1a(BSTR b) {
    unsigned long h = 0x811C9DC5UL;
    for (UINT k = 0; k < SysStringLen(b); ++k) {
        h = ((h ^ (b[k] & 0xFF)) * 0x01000193UL) & 0xFFFFFFFFUL;
        h = ((h ^ (b[k] >> 8)) * 0x01000193UL) & 0xFFFFFFFFUL;
    }
    return h;
}

/* A status text that isn't Windows' wording: empty, or "Done". */
static int our_status(BSTR b) {
    /* Not lstrcmpW, which Windows 98 doesn't implement. */
    static const WCHAR done[] = L"Done";
    UINT n = SysStringLen(b);
    if (n == 0) return 1;
    if (n != 4) return 0;
    for (UINT k = 0; k < n; ++k)
        if (b[k] != done[k]) return 0;
    return 1;
}

static HRESULT STDMETHODCALLTYPE sink_invoke(
    IDispatch *this, DISPID id, REFIID r, LCID l, WORD f,
    DISPPARAMS *dp, VARIANT *vr, EXCEPINFO *ei, UINT *ae) {
    (void)r; (void)l; (void)f; (void)vr; (void)ei; (void)ae;
    EventSink *s = (EventSink *)this;
    fprintf(out, "event dispid=%ld cArgs=%u", (long)id, dp ? dp->cArgs : 0);
    if (dp) {
        for (int i = (int)dp->cArgs - 1; i >= 0; --i) {
            VARIANT *v = &dp->rgvarg[i];
            VARIANT *u = (v->vt == (VT_BYREF | VT_VARIANT) && v->pvarVal) ? v->pvarVal : v;
            if (u->vt == VT_BSTR && u->bstrVal && id == 102 && !our_status(u->bstrVal)) {
                /* Windows' own status texts: their length and FNV-1a
                   hash, as wbcom.h logs them. */
                fprintf(out, " arg[%d]=text(%u units, fnv1a=%08lX)",
                        (int)dp->cArgs - 1 - i, SysStringLen(u->bstrVal),
                        fnv1a(u->bstrVal));
            } else if (u->vt == VT_BSTR && u->bstrVal) {
                fprintf(out, " arg[%d]=\"", (int)dp->cArgs - 1 - i);
                for (UINT k = 0; k < SysStringLen(u->bstrVal); ++k) {
                    WCHAR ch = u->bstrVal[k];
                    if (ch >= 0x20 && ch < 0x7F) fputc((char)ch, out);
                    else fprintf(out, "\\u%04X", (unsigned)ch);
                }
                fprintf(out, "\"");
            } else if (u->vt == VT_I4) {
                fprintf(out, " arg[%d]=%ld", (int)dp->cArgs - 1 - i, u->lVal);
            } else if (u->vt == VT_BOOL) {
                fprintf(out, " arg[%d]=bool(%d)", (int)dp->cArgs - 1 - i, (int)u->boolVal);
            }
        }
    }
    fprintf(out, "\n");
    if (id == 259) s->doc_complete++;
    return S_OK;
}
static const IDispatchVtbl kSinkVtbl = {
    sink_qi, sink_addref, sink_release, sink_gtic, sink_gti, sink_gion, sink_invoke
};

/* Minimal IOleClientSite + IOleInPlaceSite for activating WebBrowser. */
typedef struct HostSite HostSite;
typedef struct {
    const IOleInPlaceSiteVtbl *lpVtbl;
    HostSite *parent;
} InPlaceSub;
struct HostSite {
    const IOleClientSiteVtbl *lpVtbl;
    InPlaceSub ip;
    HWND hwnd;
    LONG refs;
};
static HRESULT STDMETHODCALLTYPE cs_qi(IOleClientSite *t, REFIID iid, void **p) {
    HostSite *h = (HostSite *)t;
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IOleClientSite)) {
        *p = h; h->refs++; return S_OK;
    }
    if (IsEqualIID(iid, &IID_IOleWindow) || IsEqualIID(iid, &IID_IOleInPlaceSite)) {
        *p = &h->ip; h->refs++; return S_OK;
    }
    *p = NULL; return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE cs_addref(IOleClientSite *t) { return ++((HostSite *)t)->refs; }
static ULONG STDMETHODCALLTYPE cs_release(IOleClientSite *t) { return --((HostSite *)t)->refs; }
static HRESULT STDMETHODCALLTYPE cs_ok(IOleClientSite *t) { (void)t; return S_OK; }
static HRESULT STDMETHODCALLTYPE cs_notimpl1(IOleClientSite *t, void *a) { (void)t; (void)a; return E_NOTIMPL; }
static HRESULT STDMETHODCALLTYPE cs_getmon(IOleClientSite *t, DWORD a, DWORD b, IMoniker **c) {
    (void)t; (void)a; (void)b; *c = NULL; return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE cs_onshow(IOleClientSite *t, BOOL b) { (void)t; (void)b; return S_OK; }
static const IOleClientSiteVtbl kClientVtbl = {
    cs_qi, cs_addref, cs_release, cs_ok, cs_getmon, (void *)cs_notimpl1, cs_ok, cs_onshow, cs_ok
};

static HRESULT STDMETHODCALLTYPE ip_qi(IOleInPlaceSite *t, REFIID iid, void **p) {
    return cs_qi((IOleClientSite *)((InPlaceSub *)t)->parent, iid, p);
}
static ULONG STDMETHODCALLTYPE ip_addref(IOleInPlaceSite *t) { return ++((InPlaceSub *)t)->parent->refs; }
static ULONG STDMETHODCALLTYPE ip_release(IOleInPlaceSite *t) { return --((InPlaceSub *)t)->parent->refs; }
static HRESULT STDMETHODCALLTYPE ip_getwin(IOleInPlaceSite *t, HWND *w) {
    *w = ((InPlaceSub *)t)->parent->hwnd; return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_csh(IOleInPlaceSite *t, BOOL b) { (void)t; (void)b; return S_OK; }
static HRESULT STDMETHODCALLTYPE ip_ok(IOleInPlaceSite *t) { (void)t; return S_OK; }
static HRESULT STDMETHODCALLTYPE ip_getctx(
    IOleInPlaceSite *t, IOleInPlaceFrame **f, IOleInPlaceUIWindow **d,
    LPRECT pr, LPRECT cr, LPOLEINPLACEFRAMEINFO fi) {
    *f = NULL; *d = NULL;
    GetClientRect(((InPlaceSub *)t)->parent->hwnd, pr);
    *cr = *pr;
    if (fi) { fi->cb = sizeof(*fi); fi->fMDIApp = FALSE; fi->hwndFrame = ((InPlaceSub *)t)->parent->hwnd; fi->haccel = NULL; fi->cAccelEntries = 0; }
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_scroll(IOleInPlaceSite *t, SIZE s) { (void)t; (void)s; return E_NOTIMPL; }
static HRESULT STDMETHODCALLTYPE ip_uideact(IOleInPlaceSite *t, BOOL b) { (void)t; (void)b; return S_OK; }
static HRESULT STDMETHODCALLTYPE ip_pos(IOleInPlaceSite *t, LPCRECT r) { (void)t; (void)r; return S_OK; }
static const IOleInPlaceSiteVtbl kInPlaceVtbl = {
    ip_qi, ip_addref, ip_release, ip_getwin, ip_csh, ip_ok, ip_ok, ip_ok,
    ip_getctx, ip_scroll, ip_uideact, ip_ok, ip_ok, ip_ok, ip_pos
};

static void pump_until(EventSink *sink, int target, DWORD timeout_ms) {
    DWORD start = GetTickCount();
    MSG msg;
    while (sink->doc_complete < target && (GetTickCount() - start) < timeout_ms) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(20);
    }
}

static void probe_navigation_and_dom(void) {
    /* Write two local test pages: ASCII + German ß (CP1252 0xDF). */
    FILE *f = fopen("C:\\WBPROBE\\test.htm", "wb");
    if (f) {
        fputs("<html><head><title>Probe Title</title></head><body>"
              "<span id=\"p\">Plain</span><font size=3 id=\"f3\">Size3</font>"
              "<a id=\"lnk\" href=\"x.htm\">Link</a>"
              "<table id=\"t\"><tr><td id=\"c1\">A</td><td id=\"c2\">B</td></tr></table>"
              "</body></html>", f);
        fclose(f);
    }
    f = fopen("C:\\WBPROBE\\Stra\xDF" "e.htm", "wb");
    if (f) {
        fputs("<html><head><title>Umlaut</title></head><body>OK</body></html>", f);
        fclose(f);
    }

    HWND hwnd = CreateWindowExA(0, "STATIC", "WBHost", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        0, 0, 420, 320, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HostSite site;
    site.lpVtbl = &kClientVtbl;
    site.ip.lpVtbl = &kInPlaceVtbl;
    site.ip.parent = &site;
    site.hwnd = hwnd;
    site.refs = 1;

    IWebBrowser2 *wb = NULL;
    HRESULT hr = CoCreateInstance(&kClsidWebBrowser, NULL, CLSCTX_INPROC_SERVER,
        &kIidWebBrowser2, (void **)&wb);
    if (FAILED(hr) || !wb) return;

    IOleObject *ole = NULL;
    if (SUCCEEDED(wb->lpVtbl->QueryInterface(wb, &IID_IOleObject, (void **)&ole))) {
        ole->lpVtbl->SetClientSite(ole, (IOleClientSite *)&site);
        RECT rc;
        GetClientRect(hwnd, &rc);
        ole->lpVtbl->DoVerb(ole, OLEIVERB_INPLACEACTIVATE, NULL, (IOleClientSite *)&site, 0, hwnd, &rc);
        ole->lpVtbl->Release(ole);
    }

    EventSink sink = { &kSinkVtbl, 1, 0 };
    DWORD cookie = 0;
    IConnectionPointContainer *cpc = NULL;
    IConnectionPoint *cp = NULL;
    if (SUCCEEDED(wb->lpVtbl->QueryInterface(wb, &IID_IConnectionPointContainer, (void **)&cpc))) {
        if (SUCCEEDED(cpc->lpVtbl->FindConnectionPoint(cpc, &kDiidEvents2, &cp))) {
            cp->lpVtbl->Advise(cp, (IUnknown *)&sink, &cookie);
        }
        cpc->lpVtbl->Release(cpc);
    }

    fprintf(out, "--- nav1: C:\\WBPROBE\\test.htm ---\n");
    BSTR u1 = SysAllocString(L"C:\\WBPROBE\\test.htm");
    VARIANT empty;
    VariantInit(&empty);
    wb->lpVtbl->Navigate(wb, u1, &empty, &empty, &empty, &empty);
    SysFreeString(u1);
    pump_until(&sink, 1, 5000);

    BSTR loc = NULL;
    hr = wb->lpVtbl->get_LocationURL(wb, &loc);
    probe_bstr_hex("nav1.LocationURL", hr, loc);

    /* Probe rendered IE5 defaults via document DOM IDispatch. */
    IDispatch *doc = NULL;
    if (SUCCEEDED(wb->lpVtbl->get_Document(wb, &doc)) && doc) {
        log_disp_prop("linkColor", doc, L"linkColor");
        IDispatch *body = disp_get_obj(doc, L"body");
        if (body) {
            IDispatch *cs = disp_get_obj(body, L"currentStyle");
            if (cs) {
                log_disp_prop("body.fontSize", cs, L"fontSize");
                log_disp_prop("body.fontFamily", cs, L"fontFamily");
                log_disp_prop("body.marginTop", cs, L"marginTop");
                log_disp_prop("body.marginLeft", cs, L"marginLeft");
                cs->lpVtbl->Release(cs);
            }
            body->lpVtbl->Release(body);
        }
        IDispatch *all = disp_get_obj(doc, L"all");
        if (all) {
            IDispatch *p = disp_get_obj(all, L"p");
            if (p) {
                log_disp_prop("p.offsetLeft", p, L"offsetLeft");
                log_disp_prop("p.offsetTop", p, L"offsetTop");
                log_disp_prop("p.offsetHeight", p, L"offsetHeight");
                p->lpVtbl->Release(p);
            }
            IDispatch *f3 = disp_get_obj(all, L"f3");
            if (f3) {
                log_disp_prop("f3.offsetHeight", f3, L"offsetHeight");
                f3->lpVtbl->Release(f3);
            }
            IDispatch *c1 = disp_get_obj(all, L"c1");
            if (c1) {
                log_disp_prop("c1.offsetLeft", c1, L"offsetLeft");
                log_disp_prop("c1.offsetWidth", c1, L"offsetWidth");
                log_disp_prop("c1.clientWidth", c1, L"clientWidth");
                c1->lpVtbl->Release(c1);
            }
            IDispatch *c2 = disp_get_obj(all, L"c2");
            if (c2) {
                log_disp_prop("c2.offsetLeft", c2, L"offsetLeft");
                c2->lpVtbl->Release(c2);
            }
            all->lpVtbl->Release(all);
        }
        doc->lpVtbl->Release(doc);
    }

    fprintf(out, "--- nav2: C:\\WBPROBE\\Stra\\u00DFe.htm ---\n");
    WCHAR wpath[64] = L"C:\\WBPROBE\\Stra\x00DF" L"e.htm";
    BSTR u2 = SysAllocString(wpath);
    wb->lpVtbl->Navigate(wb, u2, &empty, &empty, &empty, &empty);
    SysFreeString(u2);
    pump_until(&sink, 2, 5000);

    loc = NULL;
    hr = wb->lpVtbl->get_LocationURL(wb, &loc);
    probe_bstr_hex("nav2.LocationURL", hr, loc);

    if (cp) {
        if (cookie) cp->lpVtbl->Unadvise(cp, cookie);
        cp->lpVtbl->Release(cp);
    }
    wb->lpVtbl->Release(wb);
    DestroyWindow(hwnd);
}

int WINAPI WinMain(HINSTANCE hi, HINSTANCE hp, LPSTR cmd, int show) {
    (void)hi; (void)hp; (void)cmd; (void)show;
    out = fopen("C:\\WBPROBE\\WBPROBE.TXT", "wb");
    if (!out) return 1;

    HMODULE h = LoadLibraryA("SHDOCVW.DLL");
    fprintf(out, "LoadLibrary(SHDOCVW)=%d\n", h != NULL);
    if (h) {
        typedef HRESULT (CALLBACK *DGV)(DLLVERSIONINFO *);
        DGV dgv = (DGV)GetProcAddress(h, "DllGetVersion");
        if (dgv) {
            DLLVERSIONINFO dvi;
            memset(&dvi, 0, sizeof(dvi));
            dvi.cbSize = sizeof(dvi);
            HRESULT hr = dgv(&dvi);
            fprintf(out, "DllGetVersion(20)=0x%08lX ver=%lu.%lu.%lu plat=%lu\n",
                (unsigned long)hr, dvi.dwMajorVersion, dvi.dwMinorVersion,
                dvi.dwBuildNumber, dvi.dwPlatformID);
            dvi.cbSize = 16;
            hr = dgv(&dvi);
            fprintf(out, "DllGetVersion(16)=0x%08lX\n", (unsigned long)hr);
        }
    }

    print_reg("CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}", NULL);
    print_reg("CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}\\InProcServer32", NULL);
    print_reg("CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}\\InProcServer32", "ThreadingModel");
    print_reg("CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}\\ProgID", NULL);
    print_reg("CLSID\\{8856F961-340A-11D0-A96B-00C04FD705A2}\\VersionIndependentProgID", NULL);
    print_reg("Shell.Explorer\\CLSID", NULL);
    print_reg("Shell.Explorer.1\\CLSID", NULL);
    print_reg("Shell.Explorer.2\\CLSID", NULL);
    print_reg("CLSID\\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}", NULL);
    print_reg("CLSID\\{EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B}\\ProgID", NULL);

    OleInitialize(NULL);
    probe_class("WB2", &kClsidWebBrowser);
    probe_class("WB1", &kClsidWebBrowserV1);
    probe_navigation_and_dom();
    OleUninitialize();

    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
