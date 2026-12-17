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
    OleUninitialize();

    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
