/* Shared code of the WebBrowser control probes (wbev.c, wbclick.c,
 * wbfail.c, wbprops.c, wbjs.c): a log written without the C runtime, an
 * event sink that logs every argument of every event, a host site that
 * logs what the control asks of it, a message pump, and a watchdog
 * thread that logs and closes any dialog box and ends the run at a
 * deadline, so that no run waits for input.
 *
 * Each program defines LOG_PATH and PROBE_DEADLINE_MS before including
 * this file, and calls probe_begin() first and probe_end() last.
 */
#define COBJMACROS
#define CINTERFACE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ole2.h>
#include <olectl.h>
#include <ocidl.h>
#include <exdisp.h>
#include <mshtml.h>
#include <mshtmhst.h>
#include <docobj.h>
#include <servprov.h>

#pragma function(memset)
#pragma function(memcpy)
#pragma function(memcmp)
int __cdecl memcmp(const void *a, const void *b, size_t n)
{
    const unsigned char *p = (const unsigned char *)a, *q = (const unsigned char *)b;
    for (; n; n--, p++, q++)
        if (*p != *q)
            return *p < *q ? -1 : 1;
    return 0;
}
void *__cdecl memset(void *d, int c, size_t n)
{
    unsigned char *p = (unsigned char *)d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}
void *__cdecl memcpy(void *d, const void *s, size_t n)
{
    unsigned char *p = (unsigned char *)d;
    const unsigned char *q = (const unsigned char *)s;
    while (n--)
        *p++ = *q++;
    return d;
}

#define SENT 0xCCCCCCCCUL
#define SENT16 ((short)0xCCCC)
#define SENT_PTR ((void *)(UINT_PTR)0xCCCCCCCCUL)

static const GUID kClsidWebBrowser = {
    0x8856F961, 0x340A, 0x11D0, {0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2}};
static const GUID kIidWebBrowser2 = {
    0xD30C1661, 0xCDAF, 0x11D0, {0x8A, 0x3E, 0x00, 0xC0, 0x4F, 0xC9, 0xE2, 0x6E}};
static const GUID kDiidEvents2 = {
    0x34A715A0, 0x6587, 0x11D0, {0x92, 0x4A, 0x00, 0x20, 0xAF, 0xC7, 0xAC, 0x4D}};
static const GUID kDiidEvents1 = {
    0xEAB22AC2, 0x30C1, 0x11CF, {0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B}};

/* ---- log ---- */

static HANDLE g_log;
static CRITICAL_SECTION g_log_cs;

typedef struct {
    char s[2048];
    int n;
} LB;

static void lb_init(LB *b) { b->n = 0; b->s[0] = 0; }

static void lb_raw(LB *b, const char *s, int n)
{
    if (n < 0) {
        n = 0;
        while (s[n])
            n++;
    }
    if (b->n + n > (int)sizeof(b->s) - 8)
        n = (int)sizeof(b->s) - 8 - b->n;
    if (n > 0) {
        memcpy(b->s + b->n, s, n);
        b->n += n;
    }
    b->s[b->n] = 0;
}

static void lb_f(LB *b, const char *fmt, ...)
{
    char t[1100];
    va_list ap;
    int n;
    va_start(ap, fmt);
    n = wvsprintfA(t, fmt, ap);
    va_end(ap);
    lb_raw(b, t, n);
}

/* A UTF-16 string, quoted: printable ASCII as is, anything else, CR and
   LF included, as \uXXXX. len < 0: up to the terminating zero. */
static void lb_wn(LB *b, const WCHAR *w, int len, int maxlen)
{
    int i;
    if (len < 0) {
        len = 0;
        while (w[len])
            len++;
    }
    lb_raw(b, "\"", 1);
    for (i = 0; i < len; i++) {
        WCHAR c = w[i];
        if (maxlen >= 0 && i >= maxlen) {
            lb_f(b, "...(%d units)", len);
            break;
        }
        if (c >= 0x20 && c < 0x7F && c != '\\' && c != '"') {
            char ch = (char)c;
            lb_raw(b, &ch, 1);
        } else {
            lb_f(b, "\\u%04X", (unsigned)c);
        }
    }
    lb_raw(b, "\"", 1);
}

/* A BSTR out-parameter: tells apart unwritten, NULL and empty. */
static void lb_bstr(LB *b, BSTR s)
{
    if (s == (BSTR)SENT_PTR)
        lb_raw(b, "unwritten", -1);
    else if (!s)
        lb_raw(b, "bstr(NULL)", -1);
    else
        lb_wn(b, s, (int)SysStringLen(s), 600);
}

static void lb_guid(LB *b, const GUID *g)
{
    lb_f(b, "{%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}", g->Data1, g->Data2,
        g->Data3, g->Data4[0], g->Data4[1], g->Data4[2], g->Data4[3], g->Data4[4],
        g->Data4[5], g->Data4[6], g->Data4[7]);
}

static void lb_end(LB *b)
{
    DWORD w;
    lb_raw(b, "\r\n", 2);
    EnterCriticalSection(&g_log_cs);
    SetFilePointer(g_log, 0, 0, FILE_END);
    WriteFile(g_log, b->s, b->n, &w, 0);
    FlushFileBuffers(g_log);
    LeaveCriticalSection(&g_log_cs);
}

static void put(const char *fmt, ...)
{
    LB b;
    char t[1100];
    va_list ap;
    int n;
    va_start(ap, fmt);
    n = wvsprintfA(t, fmt, ap);
    va_end(ap);
    lb_init(&b);
    lb_raw(&b, t, n);
    lb_end(&b);
}

static void free_bstr(BSTR s)
{
    if (s && s != (BSTR)SENT_PTR)
        SysFreeString(s);
}

static void wcopy(WCHAR *d, const WCHAR *s)
{
    while ((*d++ = *s++) != 0) {
    }
}

static int wlen(const WCHAR *s)
{
    int n = 0;
    while (s[n])
        n++;
    return n;
}

static int slen(const char *s)
{
    int n = 0;
    while (s[n])
        n++;
    return n;
}

static int seq(const char *a, const char *b)
{
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

/* ---- texts of the probe and of Windows ---- */

/* The texts that the probe made: its pages' titles, their paths and file
   names. A status text, title or window title that isn't one of them, and
   doesn't hold an address the probe made, is Windows' own wording: the
   log keeps only its length and hash (lb_ui_wn). */
#define MAX_OURS 160
static WCHAR g_ours[MAX_OURS][100];
static int g_ours_n;

static void our_text_w(const WCHAR *s, int n)
{
    int i;
    if (n <= 0 || n >= 100 || g_ours_n >= MAX_OURS)
        return;
    for (i = 0; i < n; i++)
        g_ours[g_ours_n][i] = s[i];
    g_ours[g_ours_n][n] = 0;
    g_ours_n++;
}

static void our_text_a(const char *s, int n)
{
    WCHAR w[100];
    int m;
    if (n < 0) {
        n = 0;
        while (s[n])
            n++;
    }
    m = MultiByteToWideChar(CP_ACP, 0, s, n, w, 99);
    our_text_w(w, m);
}

/* Registers a page that the probe writes: its path, its file name
   without extension and its <title>. */
static void our_page(const char *path, const char *html)
{
    const char *name = path, *dot = 0, *p, *t;
    our_text_a(path, -1);
    for (p = path; *p; p++)
        if (*p == '\\' || *p == '/')
            name = p + 1;
    for (p = name; *p; p++)
        if (*p == '.')
            dot = p;
    our_text_a(name, dot ? (int)(dot - name) : -1);
    for (p = html; *p; p++) {
        if (p[0] == '<' && p[1] == 't' && p[2] == 'i' && p[3] == 't' && p[4] == 'l' &&
            p[5] == 'e' && p[6] == '>') {
            p += 7;
            for (t = p; *t && *t != '<'; t++)
                ;
            our_text_a(p, (int)(t - p));
            return;
        }
    }
}

/* The starts of the addresses and host names that the probes use. */
static const WCHAR *const kOurUrls[] = {L"file:", L"C:\\WB", L"http://www.example.com",
    L"https://www.example.com", L"ftp://ftp.example.com", L"mailto:someone@example.com",
    L"about:blank", L"www.example.com", L"ftp.example.com", 0};

static int wmatch(const WCHAR *s, int n, const WCHAR *t)
{
    int j;
    for (j = 0; t[j]; j++)
        if (j >= n || s[j] != t[j])
            return 0;
    return j;
}

static void lb_hashed(LB *b, const WCHAR *s, int n)
{
    DWORD h = 2166136261u;
    int i;
    for (i = 0; i < n; i++) {
        h = (h ^ (s[i] & 0xFF)) * 16777619u;
        h = (h ^ (s[i] >> 8)) * 16777619u;
    }
    lb_f(b, "text(%d units, fnv1a=%08lX)", n, (unsigned long)h);
}

/* A status text, title or window title: "", "Done" and the probe's own
   texts as they are; an address the probe made as it is, with the words
   around it as length and hash, joined by "+"; any other text as its
   length in UTF-16 units and the FNV-1a hash (32 bits) of those units,
   each low byte first. */
static void lb_ui_wn(LB *b, const WCHAR *s, int n)
{
    int i, p, best = 0;
    if (n == 0 || (n == 4 && wmatch(s, n, L"Done") == 4)) {
        lb_wn(b, s, n, -1);
        return;
    }
    for (i = 0; i < g_ours_n; i++) {
        int m = wmatch(s, n, g_ours[i]);
        if (m == n) {
            lb_wn(b, s, n, -1);
            return;
        }
        /* A window's title: the page's title, then Windows' words. */
        if (m > best && m < n && s[m] == ' ')
            best = m;
    }
    if (best) {
        lb_wn(b, s, best, -1);
        lb_raw(b, "+", 1);
        lb_hashed(b, s + best, n - best);
        return;
    }
    for (p = 0; p < n; p++) {
        for (i = 0; kOurUrls[i]; i++) {
            if (wmatch(s + p, n - p, kOurUrls[i])) {
                int end = n;
                if (p > 0) {
                    lb_hashed(b, s, p);
                    lb_raw(b, "+", 1);
                }
                if (end - p > 3 && s[end - 1] == '.' && s[end - 2] == '.' && s[end - 3] == '.')
                    end -= 3;
                lb_wn(b, s + p, end - p, -1);
                if (end < n) {
                    lb_raw(b, "+", 1);
                    lb_hashed(b, s + end, n - end);
                }
                return;
            }
        }
    }
    lb_hashed(b, s, n);
}

static void lb_ui_text(LB *b, BSTR s)
{
    if (s == (BSTR)SENT_PTR || !s)
        lb_bstr(b, s);
    else
        lb_ui_wn(b, s, (int)SysStringLen(s));
}

static void lb_ui_ansi(LB *b, const char *s)
{
    WCHAR w[200];
    int n = MultiByteToWideChar(CP_ACP, 0, s, -1, w, 199);
    lb_ui_wn(b, w, n > 0 ? n - 1 : 0);
}

/* Writes an ANSI file (name in the ANSI code page) with the given text. */
static void write_file(const char *path, const char *text)
{
    DWORD w;
    HANDLE h;
    our_page(path, text);
    h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    if (h == INVALID_HANDLE_VALUE) {
        put("write_file failed err=%lu", GetLastError());
        return;
    }
    WriteFile(h, text, slen(text), &w, 0);
    CloseHandle(h);
}

/* ---- names ---- */

static const char *event_name(DISPID id)
{
    switch (id) {
    case 100: return "BeforeNavigate";
    case 101: return "NavigateComplete";
    case 102: return "StatusTextChange";
    case 103: return "Quit";
    case 104: return "DownloadComplete";
    case 105: return "CommandStateChange";
    case 106: return "DownloadBegin";
    case 107: return "NewWindow";
    case 108: return "ProgressChange";
    case 109: return "WindowMove";
    case 110: return "WindowResize";
    case 111: return "WindowActivate";
    case 112: return "PropertyChange";
    case 113: return "TitleChange";
    case 200: return "FrameBeforeNavigate";
    case 201: return "FrameNavigateComplete";
    case 204: return "FrameNewWindow";
    case 250: return "BeforeNavigate2";
    case 251: return "NewWindow2";
    case 252: return "NavigateComplete2";
    case 253: return "OnQuit";
    case 254: return "OnVisible";
    case 255: return "OnToolBar";
    case 256: return "OnMenuBar";
    case 257: return "OnStatusBar";
    case 258: return "OnFullScreen";
    case 259: return "DocumentComplete";
    case 260: return "OnTheaterMode";
    case 262: return "WindowSetResizable";
    case 263: return "WindowClosing";
    case 264: return "WindowSetLeft";
    case 265: return "WindowSetTop";
    case 266: return "WindowSetWidth";
    case 267: return "WindowSetHeight";
    case 268: return "ClientToHostWindow";
    case 269: return "SetSecureLockIcon";
    case 270: return "FileDownload";
    case 271: return "NavigateError";
    default: return "?";
    }
}

typedef struct {
    const GUID *iid;
    const char *name;
} IidName;

static const GUID kIidIPersistHistory = {
    0x91A565C1, 0xE38F, 0x11D0, {0x94, 0xBF, 0x00, 0xA0, 0xC9, 0x05, 0x5C, 0xBF}};
static const GUID kIidIDocHostUIHandler2 = {
    0x3050F6D0, 0x98B5, 0x11CF, {0xBB, 0x82, 0x00, 0xAA, 0x00, 0xBD, 0xCE, 0x0B}};

static const IidName kIidNames[] = {
    {&IID_IUnknown, "IUnknown"},
    {&IID_IDispatch, "IDispatch"},
    {&IID_IOleClientSite, "IOleClientSite"},
    {&IID_IOleWindow, "IOleWindow"},
    {&IID_IOleInPlaceSite, "IOleInPlaceSite"},
    {&IID_IOleInPlaceSiteEx, "IOleInPlaceSiteEx"},
    {&IID_IOleInPlaceSiteWindowless, "IOleInPlaceSiteWindowless"},
    {&IID_IOleControlSite, "IOleControlSite"},
    {&IID_IServiceProvider, "IServiceProvider"},
    {&IID_IDocHostUIHandler, "IDocHostUIHandler"},
    {&kIidIDocHostUIHandler2, "IDocHostUIHandler2"},
    {&IID_IDocHostShowUI, "IDocHostShowUI"},
    {&IID_IOleCommandTarget, "IOleCommandTarget"},
    {&IID_IOleContainer, "IOleContainer"},
    {&IID_IOleDocumentSite, "IOleDocumentSite"},
    {&IID_IAdviseSink, "IAdviseSink"},
    {&IID_IOleInPlaceFrame, "IOleInPlaceFrame"},
    {&IID_IOleInPlaceUIWindow, "IOleInPlaceUIWindow"},
    {&IID_ISimpleFrameSite, "ISimpleFrameSite"},
    {&IID_IPropertyNotifySink, "IPropertyNotifySink"},
    {&IID_IBindHost, "IBindHost"},
    {&IID_IObjectWithSite, "IObjectWithSite"},
    {&IID_IOleObject, "IOleObject"},
    {&IID_IOleInPlaceObject, "IOleInPlaceObject"},
    {&IID_IOleInPlaceObjectWindowless, "IOleInPlaceObjectWindowless"},
    {&IID_IOleInPlaceActiveObject, "IOleInPlaceActiveObject"},
    {&IID_IOleControl, "IOleControl"},
    {&IID_IDataObject, "IDataObject"},
    {&IID_IViewObject, "IViewObject"},
    {&IID_IViewObject2, "IViewObject2"},
    {&IID_IViewObjectEx, "IViewObjectEx"},
    {&IID_IQuickActivate, "IQuickActivate"},
    {&IID_IPersist, "IPersist"},
    {&IID_IPersistStream, "IPersistStream"},
    {&IID_IPersistStreamInit, "IPersistStreamInit"},
    {&IID_IPersistStorage, "IPersistStorage"},
    {&IID_IPersistPropertyBag, "IPersistPropertyBag"},
    {&kIidIPersistHistory, "IPersistHistory"},
    {&IID_IProvideClassInfo, "IProvideClassInfo"},
    {&IID_IProvideClassInfo2, "IProvideClassInfo2"},
    {&IID_IConnectionPointContainer, "IConnectionPointContainer"},
    {&IID_IHTMLDocument2, "IHTMLDocument2"},
    {&kIidWebBrowser2, "IWebBrowser2"},
    {&kDiidEvents2, "DWebBrowserEvents2"},
    {&kDiidEvents1, "DWebBrowserEvents"},
    {&IID_IOleDocumentView, "IOleDocumentView"},
    {&IID_IOleDocument, "IOleDocument"},
};

static void lb_iid(LB *b, const GUID *g)
{
    int i;
    lb_guid(b, g);
    for (i = 0; i < (int)(sizeof(kIidNames) / sizeof(kIidNames[0])); i++) {
        if (IsEqualGUID(g, kIidNames[i].iid)) {
            lb_f(b, " %s", kIidNames[i].name);
            return;
        }
    }
}

/* ---- variants ---- */

static IUnknown *g_self; /* the control's IUnknown, to recognise pDisp */

static void lb_disp(LB *b, IDispatch *d)
{
    IUnknown *u = NULL;
    if (!d) {
        lb_raw(b, "disp(NULL)", -1);
        return;
    }
    if (d == (IDispatch *)SENT_PTR) {
        lb_raw(b, "unwritten", -1);
        return;
    }
    if (SUCCEEDED(d->lpVtbl->QueryInterface(d, &IID_IUnknown, (void **)&u)) && u) {
        lb_raw(b, u == g_self ? "disp(self)" : "disp(other)", -1);
        u->lpVtbl->Release(u);
    } else {
        lb_raw(b, "disp(noQI)", -1);
    }
}

static void lb_var_value(LB *b, VARIANT *v, int depth);

/* Set while the arguments of StatusTextChange and TitleChange are logged:
   their BSTRs go through lb_ui_text. */
static int g_ui_args;

static void lb_array(LB *b, SAFEARRAY *sa)
{
    LONG lo = 0, hi = -1, i;
    if (!sa) {
        lb_raw(b, "array(NULL)", -1);
        return;
    }
    SafeArrayGetLBound(sa, 1, &lo);
    SafeArrayGetUBound(sa, 1, &hi);
    lb_f(b, "array(dims=%u lo=%ld hi=%ld elem=%lu)", SafeArrayGetDim(sa), lo, hi,
        SafeArrayGetElemsize(sa));
    if (SafeArrayGetElemsize(sa) == 1) {
        unsigned char *p = NULL;
        if (SUCCEEDED(SafeArrayAccessData(sa, (void **)&p)) && p) {
            lb_raw(b, " bytes", -1);
            for (i = 0; i <= hi - lo && i < 64; i++)
                lb_f(b, " %02X", p[i]);
            SafeArrayUnaccessData(sa);
        }
    }
}

/* Logs a VARIANT: its vt, then its value; a VT_BYREF one is followed. */
static void lb_var_value(LB *b, VARIANT *v, int depth)
{
    VARTYPE vt = v->vt;
    lb_f(b, "vt=0x%04X", vt);
    if (vt == (VARTYPE)0xCCCC) {
        lb_raw(b, " unwritten", -1);
        return;
    }
    if (vt & VT_BYREF) {
        VARTYPE base = vt & ~VT_BYREF;
        if (!v->byref) {
            lb_raw(b, " ref(NULL)", -1);
            return;
        }
        if (base == VT_VARIANT) {
            lb_raw(b, " -> ", -1);
            if (depth < 3)
                lb_var_value(b, v->pvarVal, depth + 1);
        } else if (base == VT_BOOL) {
            lb_f(b, " -> bool(%d)", (int)*v->pboolVal);
        } else if (base == VT_I4) {
            lb_f(b, " -> %ld", *v->plVal);
        } else if (base == VT_I2) {
            lb_f(b, " -> i2(%d)", (int)*v->piVal);
        } else if (base == VT_BSTR) {
            lb_raw(b, " -> ", -1);
            if (g_ui_args)
                lb_ui_text(b, *v->pbstrVal);
            else
                lb_bstr(b, *v->pbstrVal);
        } else if (base == VT_DISPATCH) {
            lb_raw(b, " -> ", -1);
            lb_disp(b, *v->ppdispVal);
        } else if (base & VT_ARRAY) {
            lb_raw(b, " -> ", -1);
            lb_array(b, *v->pparray);
        } else {
            lb_raw(b, " -> ?", -1);
        }
        return;
    }
    switch (vt) {
    case VT_EMPTY: lb_raw(b, " empty", -1); break;
    case VT_NULL: lb_raw(b, " null", -1); break;
    case VT_I4: lb_f(b, " %ld", v->lVal); break;
    case VT_UI4: lb_f(b, " ui4(%lu)", v->ulVal); break;
    case VT_I2: lb_f(b, " i2(%d)", (int)v->iVal); break;
    case VT_BOOL: lb_f(b, " bool(%d)", (int)v->boolVal); break;
    case VT_ERROR: lb_f(b, " error(0x%08lX)", (unsigned long)v->scode); break;
    case VT_BSTR:
        lb_raw(b, " ", 1);
        if (g_ui_args)
            lb_ui_text(b, v->bstrVal);
        else
            lb_bstr(b, v->bstrVal);
        break;
    case VT_DISPATCH: lb_raw(b, " ", 1); lb_disp(b, v->pdispVal); break;
    case VT_UNKNOWN: lb_raw(b, v->punkVal ? " unk(obj)" : " unk(NULL)", -1); break;
    default:
        if (vt & VT_ARRAY) {
            lb_raw(b, " ", 1);
            lb_array(b, v->parray);
        } else {
            lb_raw(b, " ?", -1);
        }
    }
}

static void var_sentinel(VARIANT *v)
{
    memset(v, 0xCC, sizeof(*v));
}

/* ---- message pump ---- */

static int g_in_dispatch;

static void pump_for(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    for (;;) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            g_in_dispatch++;
            DispatchMessageA(&m);
            g_in_dispatch--;
        }
        if (GetTickCount() - start >= ms)
            break;
        MsgWaitForMultipleObjects(0, NULL, FALSE, 20, QS_ALLINPUT);
    }
}

/* ---- event sink ---- */

static IWebBrowser2 *g_wb;
static int g_dc_self, g_dc_any, g_nc_self, g_nav_err, g_newwin, g_events;
static int g_cancel_newwin;  /* set Cancel in NewWindow2/NewWindow */
static int g_cancel_before;  /* set Cancel in BeforeNavigate2 */
static int g_state_at_events = 1;
/* Called by the first DWebBrowserEvents2 sink ("E2") in BeforeNavigate2,
   after the event is logged, with its arguments; NULL for none. */
static void (*g_before_hook)(DISPPARAMS *dp);

static void log_state(const char *prefix);

typedef struct {
    const IDispatchVtbl *lpVtbl;
    LONG refs;
    const GUID *iid;
    const char *tag;
} EventSink;

static HRESULT STDMETHODCALLTYPE sink_qi(IDispatch *t, REFIID iid, void **p)
{
    EventSink *s = (EventSink *)t;
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IDispatch) ||
        IsEqualIID(iid, s->iid)) {
        *p = t;
        s->refs++;
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE sink_addref(IDispatch *t) { return ++((EventSink *)t)->refs; }
static ULONG STDMETHODCALLTYPE sink_release(IDispatch *t) { return --((EventSink *)t)->refs; }
static HRESULT STDMETHODCALLTYPE sink_gtic(IDispatch *t, UINT *p)
{
    (void)t;
    *p = 0;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE sink_gti(IDispatch *t, UINT i, LCID l, ITypeInfo **p)
{
    (void)t; (void)i; (void)l;
    *p = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE sink_gion(
    IDispatch *t, REFIID r, LPOLESTR *n, UINT c, LCID l, DISPID *d)
{
    (void)t; (void)r; (void)n; (void)c; (void)l; (void)d;
    return DISP_E_UNKNOWNNAME;
}

static int arg_is_self(DISPPARAMS *dp, int idx)
{
    VARIANT *v;
    IUnknown *u = NULL;
    int r = 0;
    if (!dp || idx >= (int)dp->cArgs)
        return 0;
    v = &dp->rgvarg[dp->cArgs - 1 - idx];
    if (v->vt != VT_DISPATCH || !v->pdispVal)
        return 0;
    if (SUCCEEDED(v->pdispVal->lpVtbl->QueryInterface(v->pdispVal, &IID_IUnknown, (void **)&u))) {
        r = u == g_self;
        u->lpVtbl->Release(u);
    }
    return r;
}

static HRESULT STDMETHODCALLTYPE sink_invoke(IDispatch *t, DISPID id, REFIID r, LCID l,
    WORD f, DISPPARAMS *dp, VARIANT *vr, EXCEPINFO *ei, UINT *ae)
{
    EventSink *s = (EventSink *)t;
    LB b;
    int i, self = 0;
    (void)r; (void)l; (void)vr; (void)ei; (void)ae;
    g_events++;
    lb_init(&b);
    lb_f(&b, "%s %s %ld %s flags=%u cArgs=%u named=%u:", s->tag,
        g_in_dispatch ? "{msg}" : "{sync}", (long)id, event_name(id), f,
        dp ? dp->cArgs : 0, dp ? dp->cNamedArgs : 0);
    g_ui_args = id == 102 || id == 113;
    if (dp) {
        for (i = 0; i < (int)dp->cArgs; i++) {
            lb_f(&b, " [%d]", i);
            lb_var_value(&b, &dp->rgvarg[dp->cArgs - 1 - i], 0);
        }
    }
    g_ui_args = 0;
    lb_end(&b);
    if (id == 259 || id == 252 || id == 271)
        self = arg_is_self(dp, 0);
    if (id == 259) {
        g_dc_any++;
        if (self)
            g_dc_self++;
    }
    if (id == 252 && self)
        g_nc_self++;
    if (id == 271)
        g_nav_err++;
    if ((id == 251 || id == 107) && dp && dp->cArgs >= 1) {
        VARIANT *c = &dp->rgvarg[0]; /* Cancel is the last argument */
        g_newwin++;
        if (g_cancel_newwin && c->vt == (VT_BYREF | VT_BOOL)) {
            *c->pboolVal = VARIANT_TRUE;
            put("  (sink set Cancel=TRUE)");
        }
    }
    if (id == 250 && g_cancel_before && dp && dp->cArgs == 7) {
        VARIANT *c = &dp->rgvarg[0];
        if (c->vt == (VT_BYREF | VT_BOOL)) {
            *c->pboolVal = VARIANT_TRUE;
            put("  (sink set Cancel=TRUE)");
        }
    }
    if (id == 250 && g_before_hook && s->iid == &kDiidEvents2 && s->tag[2] == 0 && dp &&
        dp->cArgs == 7)
        g_before_hook(dp);
    if (g_state_at_events && self && (id == 259 || id == 252) && g_wb &&
        s->iid == &kDiidEvents2 && s->tag[2] == 0)
        log_state("  at event:");
    return S_OK;
}
static const IDispatchVtbl kSinkVtbl = {
    sink_qi, sink_addref, sink_release, sink_gtic, sink_gti, sink_gion, sink_invoke};

/* IPropertyNotifySink */
typedef struct {
    const IPropertyNotifySinkVtbl *lpVtbl;
    LONG refs;
} PropSink;
static HRESULT STDMETHODCALLTYPE pn_qi(IPropertyNotifySink *t, REFIID iid, void **p)
{
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IPropertyNotifySink)) {
        *p = t;
        ((PropSink *)t)->refs++;
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE pn_addref(IPropertyNotifySink *t) { return ++((PropSink *)t)->refs; }
static ULONG STDMETHODCALLTYPE pn_release(IPropertyNotifySink *t) { return --((PropSink *)t)->refs; }
static HRESULT STDMETHODCALLTYPE pn_changed(IPropertyNotifySink *t, DISPID id)
{
    (void)t;
    put("PN %s OnChanged dispid=%ld", g_in_dispatch ? "{msg}" : "{sync}", (long)id);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE pn_reqedit(IPropertyNotifySink *t, DISPID id)
{
    (void)t;
    put("PN %s OnRequestEdit dispid=%ld", g_in_dispatch ? "{msg}" : "{sync}", (long)id);
    return S_OK;
}
static const IPropertyNotifySinkVtbl kPropSinkVtbl = {
    pn_qi, pn_addref, pn_release, pn_changed, pn_reqedit};

/* Advises a sink on the connection point `iid`; returns the cookie. */
static DWORD advise(IUnknown *ctl, const GUID *iid, IUnknown *sink, const char *what)
{
    IConnectionPointContainer *cpc = NULL;
    IConnectionPoint *cp = NULL;
    DWORD cookie = SENT;
    HRESULT hr = ctl->lpVtbl->QueryInterface(ctl, &IID_IConnectionPointContainer, (void **)&cpc);
    if (FAILED(hr)) {
        put("advise %s: QI(CPC) hr=0x%08lX", what, (unsigned long)hr);
        return 0;
    }
    hr = cpc->lpVtbl->FindConnectionPoint(cpc, iid, &cp);
    if (SUCCEEDED(hr)) {
        hr = cp->lpVtbl->Advise(cp, sink, &cookie);
        put("advise %s: hr=0x%08lX cookie=%lu", what, (unsigned long)hr, cookie);
        cp->lpVtbl->Release(cp);
    } else {
        put("advise %s: FindConnectionPoint hr=0x%08lX", what, (unsigned long)hr);
    }
    cpc->lpVtbl->Release(cpc);
    return SUCCEEDED(hr) ? cookie : 0;
}

static void unadvise(IUnknown *ctl, const GUID *iid, DWORD cookie, const char *what)
{
    IConnectionPointContainer *cpc = NULL;
    IConnectionPoint *cp = NULL;
    if (FAILED(ctl->lpVtbl->QueryInterface(ctl, &IID_IConnectionPointContainer, (void **)&cpc)))
        return;
    if (SUCCEEDED(cpc->lpVtbl->FindConnectionPoint(cpc, iid, &cp))) {
        HRESULT hr = cp->lpVtbl->Unadvise(cp, cookie);
        put("unadvise %s: hr=0x%08lX", what, (unsigned long)hr);
        cp->lpVtbl->Release(cp);
    }
    cpc->lpVtbl->Release(cpc);
}

/* ---- state of the control ---- */

static void log_state(const char *prefix)
{
    LB b;
    READYSTATE rs = (READYSTATE)SENT;
    VARIANT_BOOL busy = SENT16;
    BSTR url = (BSTR)SENT_PTR, name = (BSTR)SENT_PTR;
    HRESULT h1, h2, h3, h4;
    h1 = g_wb->lpVtbl->get_ReadyState(g_wb, &rs);
    h2 = g_wb->lpVtbl->get_Busy(g_wb, &busy);
    h3 = g_wb->lpVtbl->get_LocationURL(g_wb, &url);
    h4 = g_wb->lpVtbl->get_LocationName(g_wb, &name);
    lb_init(&b);
    lb_f(&b, "%s RS hr=0x%08lX %ld Busy hr=0x%08lX %d URL hr=0x%08lX ", prefix,
        (unsigned long)h1, (long)rs, (unsigned long)h2, (int)busy, (unsigned long)h3);
    lb_bstr(&b, url);
    lb_f(&b, " Name hr=0x%08lX ", (unsigned long)h4);
    lb_ui_text(&b, name);
    lb_end(&b);
    free_bstr(url);
    free_bstr(name);
}

/* Pumps until a DocumentComplete for the control itself or a
   NavigateError comes after the call, or `ms` pass; then pumps `settle`
   ms more for the events that follow. */
static void wait_nav(DWORD ms, DWORD settle)
{
    int dc0 = g_dc_self, ne0 = g_nav_err;
    DWORD start = GetTickCount();
    put("-- pump");
    while (g_dc_self == dc0 && g_nav_err == ne0 && GetTickCount() - start < ms)
        pump_for(20);
    if (g_dc_self != dc0)
        put("-- DocumentComplete(self) seen; settling");
    else if (g_nav_err != ne0)
        put("-- NavigateError seen; settling");
    else
        put("-- no DocumentComplete(self) within %lu ms", ms);
    pump_for(settle);
    put("-- pump end");
}

static void wait_quiet(DWORD ms)
{
    put("-- pump %lu ms", ms);
    pump_for(ms);
    put("-- pump end");
}

/* Navigate with logging of the call, the state before any message is
   pumped, the events, and the state after. */
static void nav_full(const char *label, const WCHAR *url, VARIANT *flags, VARIANT *target,
    VARIANT *post, VARIANT *hdrs, DWORD ms)
{
    BSTR u = SysAllocString(url);
    HRESULT hr;
    LB b;
    lb_init(&b);
    lb_f(&b, "=== %s: Navigate ", label);
    lb_wn(&b, url, -1, -1);
    lb_end(&b);
    hr = g_wb->lpVtbl->Navigate(g_wb, u, flags, target, post, hdrs);
    SysFreeString(u);
    put("Navigate returned hr=0x%08lX", (unsigned long)hr);
    log_state("before pump:");
    wait_nav(ms, 700);
    log_state("after:");
}

static void nav(const char *label, const WCHAR *url, DWORD ms)
{
    VARIANT e;
    VariantInit(&e);
    nav_full(label, url, &e, &e, &e, &e, ms);
}

/* ---- host window and site ---- */

static int g_site_log = 1;

typedef struct HostSite HostSite;
typedef struct {
    const IOleInPlaceSiteVtbl *lpVtbl;
    HostSite *h;
} InPlaceSub;
typedef struct {
    const IDocHostUIHandlerVtbl *lpVtbl;
    HostSite *h;
} UiSub;
struct HostSite {
    const IOleClientSiteVtbl *lpVtbl;
    InPlaceSub ip;
    UiSub ui;
    HWND hwnd;
    LONG refs;
    int dochost; /* answer IDocHostUIHandler */
};

static void site_note(const char *what)
{
    if (g_site_log)
        put("site %s %s", g_in_dispatch ? "{msg}" : "{sync}", what);
}

static HRESULT STDMETHODCALLTYPE cs_qi(IOleClientSite *t, REFIID iid, void **p)
{
    HostSite *h = (HostSite *)t;
    HRESULT hr = E_NOINTERFACE;
    *p = NULL;
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IOleClientSite)) {
        *p = h;
        hr = S_OK;
    } else if (IsEqualIID(iid, &IID_IOleWindow) || IsEqualIID(iid, &IID_IOleInPlaceSite)) {
        *p = &h->ip;
        hr = S_OK;
    } else if (h->dochost && IsEqualIID(iid, &IID_IDocHostUIHandler)) {
        *p = &h->ui;
        hr = S_OK;
    }
    if (hr == S_OK)
        h->refs++;
    if (g_site_log) {
        LB b;
        lb_init(&b);
        lb_f(&b, "site %s QI ", g_in_dispatch ? "{msg}" : "{sync}");
        lb_iid(&b, iid);
        lb_f(&b, " -> 0x%08lX", (unsigned long)hr);
        lb_end(&b);
    }
    return hr;
}
static ULONG STDMETHODCALLTYPE cs_addref(IOleClientSite *t) { return ++((HostSite *)t)->refs; }
static ULONG STDMETHODCALLTYPE cs_release(IOleClientSite *t) { return --((HostSite *)t)->refs; }
static HRESULT STDMETHODCALLTYPE cs_save(IOleClientSite *t)
{
    (void)t;
    site_note("ClientSite.SaveObject");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE cs_getmon(IOleClientSite *t, DWORD a, DWORD w, IMoniker **c)
{
    char s[80];
    (void)t;
    wsprintfA(s, "ClientSite.GetMoniker(assign=%lu which=%lu)", a, w);
    site_note(s);
    *c = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE cs_getcont(IOleClientSite *t, IOleContainer **c)
{
    (void)t;
    site_note("ClientSite.GetContainer");
    *c = NULL;
    return E_NOINTERFACE;
}
static HRESULT STDMETHODCALLTYPE cs_show(IOleClientSite *t)
{
    (void)t;
    site_note("ClientSite.ShowObject");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE cs_onshow(IOleClientSite *t, BOOL f)
{
    (void)t;
    site_note(f ? "ClientSite.OnShowWindow(TRUE)" : "ClientSite.OnShowWindow(FALSE)");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE cs_layout(IOleClientSite *t)
{
    (void)t;
    site_note("ClientSite.RequestNewObjectLayout");
    return E_NOTIMPL;
}
static const IOleClientSiteVtbl kClientVtbl = {
    cs_qi, cs_addref, cs_release, cs_save, cs_getmon, cs_getcont, cs_show, cs_onshow, cs_layout};

#define IPH(t) (((InPlaceSub *)(t))->h)
static HRESULT STDMETHODCALLTYPE ip_qi(IOleInPlaceSite *t, REFIID iid, void **p)
{
    return cs_qi((IOleClientSite *)IPH(t), iid, p);
}
static ULONG STDMETHODCALLTYPE ip_addref(IOleInPlaceSite *t) { return ++IPH(t)->refs; }
static ULONG STDMETHODCALLTYPE ip_release(IOleInPlaceSite *t) { return --IPH(t)->refs; }
static HRESULT STDMETHODCALLTYPE ip_getwin(IOleInPlaceSite *t, HWND *w)
{
    site_note("InPlaceSite.GetWindow");
    *w = IPH(t)->hwnd;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_csh(IOleInPlaceSite *t, BOOL f)
{
    (void)t; (void)f;
    site_note("InPlaceSite.ContextSensitiveHelp");
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE ip_can(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.CanInPlaceActivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_onact(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.OnInPlaceActivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_onui(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.OnUIActivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_getctx(IOleInPlaceSite *t, IOleInPlaceFrame **f,
    IOleInPlaceUIWindow **d, LPRECT pr, LPRECT cr, LPOLEINPLACEFRAMEINFO fi)
{
    char s[120];
    wsprintfA(s, "InPlaceSite.GetWindowContext(frameinfo.cb=%u)", fi ? fi->cb : 0);
    site_note(s);
    *f = NULL;
    *d = NULL;
    GetClientRect(IPH(t)->hwnd, pr);
    *cr = *pr;
    if (fi) {
        fi->fMDIApp = FALSE;
        fi->hwndFrame = IPH(t)->hwnd;
        fi->haccel = NULL;
        fi->cAccelEntries = 0;
    }
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_scroll(IOleInPlaceSite *t, SIZE s)
{
    (void)t; (void)s;
    site_note("InPlaceSite.Scroll");
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE ip_uideact(IOleInPlaceSite *t, BOOL f)
{
    (void)t; (void)f;
    site_note("InPlaceSite.OnUIDeactivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_ipdeact(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.OnInPlaceDeactivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_discard(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.DiscardUndoState");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_deactundo(IOleInPlaceSite *t)
{
    (void)t;
    site_note("InPlaceSite.DeactivateAndUndo");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ip_pos(IOleInPlaceSite *t, LPCRECT r)
{
    char s[120];
    (void)t;
    wsprintfA(s, "InPlaceSite.OnPosRectChange(%ld,%ld,%ld,%ld)", r->left, r->top, r->right,
        r->bottom);
    site_note(s);
    return S_OK;
}
static const IOleInPlaceSiteVtbl kInPlaceVtbl = {ip_qi, ip_addref, ip_release, ip_getwin,
    ip_csh, ip_can, ip_onact, ip_onui, ip_getctx, ip_scroll, ip_uideact, ip_ipdeact,
    ip_discard, ip_deactundo, ip_pos};

#define UIH(t) (((UiSub *)(t))->h)
static HRESULT STDMETHODCALLTYPE ui_qi(IDocHostUIHandler *t, REFIID iid, void **p)
{
    return cs_qi((IOleClientSite *)UIH(t), iid, p);
}
static ULONG STDMETHODCALLTYPE ui_addref(IDocHostUIHandler *t) { return ++UIH(t)->refs; }
static ULONG STDMETHODCALLTYPE ui_release(IDocHostUIHandler *t) { return --UIH(t)->refs; }
static HRESULT STDMETHODCALLTYPE ui_ctxmenu(
    IDocHostUIHandler *t, DWORD id, POINT *pt, IUnknown *c, IDispatch *r)
{
    (void)t; (void)id; (void)pt; (void)c; (void)r;
    site_note("UIHandler.ShowContextMenu");
    return S_FALSE;
}
static HRESULT STDMETHODCALLTYPE ui_hostinfo(IDocHostUIHandler *t, DOCHOSTUIINFO *i)
{
    char s[120];
    (void)t;
    wsprintfA(s, "UIHandler.GetHostInfo(cbSize=%lu flags_in=0x%lX dbl_in=%lu)", i->cbSize,
        i->dwFlags, i->dwDoubleClick);
    site_note(s);
    i->dwFlags = DOCHOSTUIFLAG_NO3DBORDER;
    i->dwDoubleClick = DOCHOSTUIDBLCLK_DEFAULT;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_showui(IDocHostUIHandler *t, DWORD id,
    IOleInPlaceActiveObject *a, IOleCommandTarget *c, IOleInPlaceFrame *f,
    IOleInPlaceUIWindow *d)
{
    char s[80];
    (void)t; (void)a; (void)c; (void)f; (void)d;
    wsprintfA(s, "UIHandler.ShowUI(id=%lu)", id);
    site_note(s);
    return S_FALSE;
}
static HRESULT STDMETHODCALLTYPE ui_hideui(IDocHostUIHandler *t)
{
    (void)t;
    site_note("UIHandler.HideUI");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_updateui(IDocHostUIHandler *t)
{
    (void)t;
    site_note("UIHandler.UpdateUI");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_modeless(IDocHostUIHandler *t, BOOL f)
{
    (void)t; (void)f;
    site_note("UIHandler.EnableModeless");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_docact(IDocHostUIHandler *t, BOOL f)
{
    (void)t; (void)f;
    site_note("UIHandler.OnDocWindowActivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_frameact(IDocHostUIHandler *t, BOOL f)
{
    (void)t; (void)f;
    site_note("UIHandler.OnFrameWindowActivate");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_resize(
    IDocHostUIHandler *t, LPCRECT r, IOleInPlaceUIWindow *w, BOOL f)
{
    (void)t; (void)r; (void)w; (void)f;
    site_note("UIHandler.ResizeBorder");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE ui_accel(IDocHostUIHandler *t, LPMSG m, const GUID *g, DWORD id)
{
    char s[80];
    (void)t; (void)g; (void)id;
    wsprintfA(s, "UIHandler.TranslateAccelerator(msg=0x%04X)", m ? m->message : 0);
    site_note(s);
    return S_FALSE;
}
static HRESULT STDMETHODCALLTYPE ui_optkey(IDocHostUIHandler *t, LPOLESTR *k, DWORD r)
{
    (void)t; (void)r;
    site_note("UIHandler.GetOptionKeyPath");
    *k = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE ui_drop(IDocHostUIHandler *t, IDropTarget *d, IDropTarget **o)
{
    (void)t; (void)d;
    site_note("UIHandler.GetDropTarget");
    *o = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE ui_ext(IDocHostUIHandler *t, IDispatch **d)
{
    (void)t;
    site_note("UIHandler.GetExternal");
    *d = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE ui_url(IDocHostUIHandler *t, DWORD tr, OLECHAR *in, OLECHAR **o)
{
    LB b;
    (void)t; (void)tr;
    if (g_site_log) {
        lb_init(&b);
        lb_f(&b, "site %s UIHandler.TranslateUrl ", g_in_dispatch ? "{msg}" : "{sync}");
        if (in)
            lb_wn(&b, in, -1, 200);
        lb_end(&b);
    }
    *o = NULL;
    return S_FALSE;
}
static HRESULT STDMETHODCALLTYPE ui_filter(IDocHostUIHandler *t, IDataObject *d, IDataObject **o)
{
    (void)t; (void)d;
    site_note("UIHandler.FilterDataObject");
    *o = NULL;
    return S_FALSE;
}
static const IDocHostUIHandlerVtbl kUiVtbl = {ui_qi, ui_addref, ui_release, ui_ctxmenu,
    ui_hostinfo, ui_showui, ui_hideui, ui_updateui, ui_modeless, ui_docact, ui_frameact,
    ui_resize, ui_accel, ui_optkey, ui_drop, ui_ext, ui_url, ui_filter};

static void site_init(HostSite *s, HWND hwnd, int dochost)
{
    s->lpVtbl = &kClientVtbl;
    s->ip.lpVtbl = &kInPlaceVtbl;
    s->ip.h = s;
    s->ui.lpVtbl = &kUiVtbl;
    s->ui.h = s;
    s->hwnd = hwnd;
    s->refs = 1;
    s->dochost = dochost;
}

static LRESULT CALLBACK host_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcA(h, m, w, l);
}

static HWND make_host(int w, int h)
{
    static int registered;
    if (!registered) {
        WNDCLASSA wc;
        memset(&wc, 0, sizeof(wc));
        wc.lpfnWndProc = host_proc;
        wc.hInstance = GetModuleHandleA(NULL);
        wc.hCursor = LoadCursorA(NULL, (LPCSTR)IDC_ARROW);
        wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
        wc.lpszClassName = "WBPROBEHOST";
        RegisterClassA(&wc);
        registered = 1;
    }
    return CreateWindowExA(0, "WBPROBEHOST", "WB probe host",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE, 0, 0, w, h, NULL, NULL,
        GetModuleHandleA(NULL), NULL);
}

/* Creates the control, sets the site, in-place activates it in the host
   window, and returns its IWebBrowser2 (also g_wb and g_self). */
static IWebBrowser2 *make_control(HostSite *site, HWND host)
{
    IWebBrowser2 *wb = NULL;
    IOleObject *ole = NULL;
    HRESULT hr = CoCreateInstance(&kClsidWebBrowser, NULL, CLSCTX_INPROC_SERVER,
        &kIidWebBrowser2, (void **)&wb);
    put("CoCreateInstance(WebBrowser, IWebBrowser2) hr=0x%08lX", (unsigned long)hr);
    if (FAILED(hr) || !wb)
        return NULL;
    g_wb = wb;
    wb->lpVtbl->QueryInterface(wb, &IID_IUnknown, (void **)&g_self);
    g_self->lpVtbl->Release(g_self);
    if (site && SUCCEEDED(wb->lpVtbl->QueryInterface(wb, &IID_IOleObject, (void **)&ole))) {
        RECT rc;
        hr = ole->lpVtbl->SetClientSite(ole, (IOleClientSite *)site);
        put("SetClientSite hr=0x%08lX", (unsigned long)hr);
        GetClientRect(host, &rc);
        hr = ole->lpVtbl->DoVerb(
            ole, OLEIVERB_INPLACEACTIVATE, NULL, (IOleClientSite *)site, 0, host, &rc);
        put("DoVerb(INPLACEACTIVATE) hr=0x%08lX", (unsigned long)hr);
        ole->lpVtbl->Release(ole);
    }
    return wb;
}

/* ---- windows ---- */

static void lb_hwnd_info(LB *b, HWND w, HWND rel)
{
    char cls[96], title[96];
    RECT r;
    cls[0] = title[0] = 0;
    GetClassNameA(w, cls, sizeof(cls));
    GetWindowTextA(w, title, sizeof(title));
    GetWindowRect(w, &r);
    if (rel)
        MapWindowPoints(NULL, rel, (POINT *)&r, 2);
    lb_f(b, "class=\"%s\" title=", cls);
    lb_ui_ansi(b, title);
    lb_f(b, " style=0x%08lX exstyle=0x%08lX rect=(%ld,%ld)-(%ld,%ld) visible=%d id=%ld",
        GetWindowLongA(w, GWL_STYLE), GetWindowLongA(w, GWL_EXSTYLE), r.left,
        r.top, r.right, r.bottom, IsWindowVisible(w) ? 1 : 0, GetWindowLongA(w, GWL_ID));
}

static void list_children_rec(HWND parent, HWND rel, int depth)
{
    HWND c = GetWindow(parent, GW_CHILD);
    while (c) {
        LB b;
        lb_init(&b);
        lb_f(&b, "  win depth=%d ", depth);
        lb_hwnd_info(&b, c, rel);
        lb_end(&b);
        list_children_rec(c, rel, depth + 1);
        c = GetWindow(c, GW_HWNDNEXT);
    }
}

static void list_children(HWND host)
{
    put("windows under the host (rects in the host's client coordinates):");
    list_children_rec(host, host, 1);
}

static HWND find_class_rec(HWND parent, const char *cls)
{
    HWND c = GetWindow(parent, GW_CHILD);
    while (c) {
        char n[96];
        HWND r;
        n[0] = 0;
        GetClassNameA(c, n, sizeof(n));
        if (seq(n, cls))
            return c;
        r = find_class_rec(c, cls);
        if (r)
            return r;
        c = GetWindow(c, GW_HWNDNEXT);
    }
    return NULL;
}

/* Top-level windows: a snapshot, then a listing of the new ones. */
#define MAX_TOP 256
static HWND g_top_before[MAX_TOP];
static int g_top_n;

static BOOL CALLBACK snap_proc(HWND w, LPARAM l)
{
    (void)l;
    if (g_top_n < MAX_TOP)
        g_top_before[g_top_n++] = w;
    return TRUE;
}

static void snapshot_top(void)
{
    g_top_n = 0;
    EnumWindows(snap_proc, 0);
}

static int g_close_new;
static BOOL CALLBACK newtop_proc(HWND w, LPARAM l)
{
    int i;
    DWORD pid = 0;
    LB b;
    (void)l;
    for (i = 0; i < g_top_n; i++)
        if (g_top_before[i] == w)
            return TRUE;
    if (!IsWindowVisible(w))
        return TRUE;
    GetWindowThreadProcessId(w, &pid);
    lb_init(&b);
    lb_f(&b, "  new top-level window: process=%s ",
        pid == GetCurrentProcessId() ? "probe" : "other");
    lb_hwnd_info(&b, w, NULL);
    lb_end(&b);
    if (g_close_new && IsWindowVisible(w)) {
        PostMessageA(w, WM_CLOSE, 0, 0);
        put("  (posted WM_CLOSE to it)");
    }
    return TRUE;
}

static void list_new_top(int close_them)
{
    put("new visible top-level windows since the snapshot:");
    g_close_new = close_them;
    EnumWindows(newtop_proc, 0);
    put("(end of list)");
}

/* ---- DOM ---- */

/* The body texts of the pages that the probes write. Only these are
   logged as they are: a page's text that isn't one of them comes from
   Windows (its error page), and the log keeps only its length and hash. */
static const char *const g_our_texts[] = {"Plain body", "Space", "Byte80", "Byte8C",
    "Byte9F", "ByteE9", "X", "OnlyE9", 0};

static int is_our_text(BSTR s)
{
    int i, j, n = (int)SysStringLen(s);
    for (i = 0; g_our_texts[i]; i++) {
        const char *t = g_our_texts[i];
        for (j = 0; j < n && t[j] && s[j] == (WCHAR)(unsigned char)t[j]; j++)
            ;
        if (j == n && !t[j])
            return 1;
    }
    return 0;
}

/* A page's text: ours as it is, any other as its length in UTF-16 units
   and the FNV-1a hash (32 bits) of those units, low byte first. */
static void lb_page_text(LB *b, BSTR s)
{
    DWORD h = 2166136261u;
    UINT i, n;
    if (s == (BSTR)SENT_PTR || !s || is_our_text(s)) {
        lb_bstr(b, s);
        return;
    }
    n = SysStringLen(s);
    for (i = 0; i < n; i++) {
        h = (h ^ (s[i] & 0xFF)) * 16777619u;
        h = (h ^ (s[i] >> 8)) * 16777619u;
    }
    lb_f(b, "text(%u units, fnv1a=%08lX)", n, (unsigned long)h);
}

static void log_document(const char *prefix)
{
    IDispatch *d = (IDispatch *)SENT_PTR;
    IHTMLDocument2 *doc = NULL;
    HRESULT hr = g_wb->lpVtbl->get_Document(g_wb, &d);
    LB b;
    lb_init(&b);
    lb_f(&b, "%s get_Document hr=0x%08lX ", prefix, (unsigned long)hr);
    lb_disp(&b, d);
    lb_end(&b);
    if (FAILED(hr) || !d || d == (IDispatch *)SENT_PTR)
        return;
    hr = d->lpVtbl->QueryInterface(d, &IID_IHTMLDocument2, (void **)&doc);
    put("%s   QI(IHTMLDocument2) hr=0x%08lX", prefix, (unsigned long)hr);
    if (SUCCEEDED(hr) && doc) {
        BSTR t = (BSTR)SENT_PTR, u = (BSTR)SENT_PTR, txt = (BSTR)SENT_PTR;
        IHTMLElement *body = (IHTMLElement *)SENT_PTR;
        HRESULT h1 = doc->lpVtbl->get_title(doc, &t);
        HRESULT h2 = doc->lpVtbl->get_URL(doc, &u);
        HRESULT h3 = doc->lpVtbl->get_body(doc, &body), h4 = 0;
        if (SUCCEEDED(h3) && body && body != (IHTMLElement *)SENT_PTR) {
            h4 = body->lpVtbl->get_innerText(body, &txt);
            body->lpVtbl->Release(body);
        }
        lb_init(&b);
        lb_f(&b, "%s   title hr=0x%08lX ", prefix, (unsigned long)h1);
        lb_ui_text(&b, t);
        lb_f(&b, " URL hr=0x%08lX ", (unsigned long)h2);
        lb_bstr(&b, u);
        lb_end(&b);
        lb_init(&b);
        lb_f(&b, "%s   body hr=0x%08lX %s innerText hr=0x%08lX ", prefix, (unsigned long)h3,
            body == NULL ? "NULL" : (body == (IHTMLElement *)SENT_PTR ? "unwritten" : "obj"),
            (unsigned long)h4);
        lb_page_text(&b, txt);
        lb_end(&b);
        free_bstr(t);
        free_bstr(u);
        free_bstr(txt);
        doc->lpVtbl->Release(doc);
    }
    d->lpVtbl->Release(d);
}

/* ---- watchdog ---- */

#define MAX_SEEN 64
static HWND g_seen[MAX_SEEN];
static int g_seen_n;
static volatile LONG g_finished;

/* Counts a dialog's controls. Their texts are Windows' and stay out of
   the log. */
static BOOL CALLBACK wd_child_proc(HWND w, LPARAM l)
{
    (void)w;
    (*(int *)l)++;
    return TRUE;
}

static BOOL CALLBACK wd_top_proc(HWND w, LPARAM l)
{
    char cls[64];
    int i;
    (void)l;
    if (!IsWindowVisible(w))
        return TRUE;
    cls[0] = 0;
    GetClassNameA(w, cls, sizeof(cls));
    if (!seq(cls, "#32770") && !seq(cls, "Internet Explorer_TridentDlgFrame"))
        return TRUE;
    for (i = 0; i < g_seen_n; i++)
        if (g_seen[i] == w)
            return TRUE;
    if (g_seen_n < MAX_SEEN)
        g_seen[g_seen_n++] = w;
    {
        LB b;
        DWORD pid = 0;
        int controls = 0;
        char title[128];
        title[0] = 0;
        GetWindowTextA(w, title, sizeof(title));
        GetWindowThreadProcessId(w, &pid);
        EnumChildWindows(w, wd_child_proc, (LPARAM)&controls);
        lb_init(&b);
        lb_f(&b, "watchdog: dialog class=\"%s\" title=", cls);
        lb_ui_ansi(&b, title);
        lb_f(&b, " process=%s controls=%d", pid == GetCurrentProcessId() ? "probe" : "other",
            controls);
        lb_raw(&b, "; closing it", -1);
        lb_end(&b);
    }
    if (seq(cls, "#32770"))
        PostMessageA(w, WM_COMMAND, IDCANCEL, 0);
    else
        PostMessageA(w, WM_CLOSE, 0, 0);
    return TRUE;
}

static DWORD WINAPI watchdog(LPVOID p)
{
    DWORD start = GetTickCount(), deadline = (DWORD)(UINT_PTR)p;
    for (;;) {
        Sleep(500);
        if (g_finished)
            return 0;
        EnumWindows(wd_top_proc, 0);
        if (GetTickCount() - start > deadline) {
            put("watchdog: deadline of %lu ms passed; ending the run", deadline);
            put("done");
            CloseHandle(g_log);
            ExitProcess(3);
        }
    }
}

static void probe_begin(const char *path, DWORD deadline_ms)
{
    DWORD tid;
    InitializeCriticalSection(&g_log_cs);
    g_log = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
        FILE_ATTRIBUTE_NORMAL, 0);
    if (g_log == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    CreateThread(NULL, 0, watchdog, (LPVOID)(UINT_PTR)deadline_ms, 0, &tid);
}

static void probe_end(void)
{
    g_finished = 1;
    put("done");
    CloseHandle(g_log);
    ExitProcess(0);
}
