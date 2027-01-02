/* More of URLMON's URL monikers on Windows 98 SE: what urlmk.c, whose
 * helpers this takes, left open. C:\PRB\URLMK2.EXE writes
 * C:\PRB\URLMK2.TXT. Each section runs in a process of its own. */
#define WinMain first_main
#include "urlmk.c"
#undef WinMain
#include <shellapi.h>
#include <tlhelp32.h>

static const char LOG[] = "C:\\PRB\\URLMK2.TXT";

/* An object that says which interfaces and calls it is asked for. `iid` is
 * the one it has besides IUnknown. */
typedef struct {
    const void *v;
    const char *name;
    const IID *iid;
    LONG refs;
} OBJ;
static HRESULT WINAPI o_qi(OBJ *o, REFIID iid, void **p)
{
    put("    %s: QueryInterface %s", o->name, iid_name(iid));
    *p = NULL;
    if (!IsEqualGUID(iid, &IID_IUnknown) && !(o->iid && IsEqualGUID(iid, o->iid)))
        return E_NOINTERFACE;
    *p = o;
    ++o->refs;
    return S_OK;
}
static ULONG WINAPI o_addref(OBJ *o)
{
    return ++o->refs;
}
static ULONG WINAPI o_release(OBJ *o)
{
    return --o->refs;
}
static const void *const unknown_vtbl[] = {o_qi, o_addref, o_release};

static HRESULT WINAPI p_service(OBJ *o, REFGUID service, REFIID iid, void **p)
{
    put("    %s: QueryService %s %s", o->name, iid_name(service), iid_name(iid));
    *p = NULL;
    return E_NOINTERFACE;
}
static const void *const service_vtbl[] = {o_qi, o_addref, o_release, p_service};

/* IInternetProtocol: every call is logged and fails. */
#define CALL(n, what, args)                                                                        \
    static HRESULT WINAPI i_##n args                                                               \
    {                                                                                              \
        put("    %s: " what, o->name);                                                             \
        return E_FAIL;                                                                             \
    }
CALL(start, "Start", (OBJ *o, LPCWSTR u, void *s, void *b, DWORD f, DWORD r))
CALL(cont, "Continue", (OBJ *o, void *d))
CALL(abort, "Abort", (OBJ *o, HRESULT h, DWORD f))
CALL(end, "Terminate", (OBJ *o, DWORD f))
CALL(suspend, "Suspend", (OBJ *o))
CALL(resume, "Resume", (OBJ *o))
CALL(read, "Read", (OBJ *o, void *p, ULONG n, ULONG *r))
CALL(seek, "Seek", (OBJ *o, LARGE_INTEGER m, DWORD w, void *p))
CALL(lock, "LockRequest", (OBJ *o, DWORD f))
CALL(unlock, "UnlockRequest", (OBJ *o))
static const void *const protocol_vtbl[] = {o_qi,  o_addref,  o_release, i_start, i_cont, i_abort, i_end,
                                            i_suspend, i_resume, i_read,    i_seek,  i_lock, i_unlock};

/* IOleObject, of which only GetClientSite is there to be called. */
static OBJ site = {unknown_vtbl, "the site", NULL, 1};
static HRESULT WINAPI ole_set_site(OBJ *o, void *s)
{
    put("    %s: SetClientSite", o->name);
    return E_FAIL;
}
static HRESULT WINAPI ole_get_site(OBJ *o, void **s)
{
    put("    %s: GetClientSite", o->name);
    *s = &site;
    ++site.refs;
    return S_OK;
}
static const void *const ole_vtbl[30] = {o_qi, o_addref, o_release, ole_set_site, ole_get_site};

/* The callback of urlmk.c with more in some of its methods. */
static IBindStatusCallbackVtbl more_vtbl;
static int ask_result; /* GetBindResult in OnStartBinding and OnStopBinding */
static int medium;     /* ReleaseStgMedium in OnDataAvailable */
static OBJ *also;      /* an interface that the callback has */
static int storage;    /* look into the storage of OnDataAvailable */
static BINDINFO *info; /* GetBindInfo's */
static HRESULT info_result;

static void bind_result(IBinding *b)
{
    CLSID clsid;
    DWORD result = 0x4242;
    WCHAR *text = (WCHAR *)1;
    HRESULT hr;
    memset(&clsid, 0x55, sizeof clsid);
    hr = IBinding_GetBindResult(b, &clsid, &result, &text, NULL);
    put("    GetBindResult %08lX %s %08lX %s", hr, iid_name(&clsid), result,
        text == (WCHAR *)1 ? "text untouched" : text ? "text" : "no text");
}
static HRESULT WINAPI m_qi(IBindStatusCallback *self, REFIID iid, void **p)
{
    if (also && IsEqualGUID(iid, also->iid)) {
        put("  %c %s QueryInterface %s: yes", ((BSC *)self)->name, place(), iid_name(iid));
        *p = also;
        ++also->refs;
        return S_OK;
    }
    return b_qi(self, iid, p);
}
static HRESULT WINAPI m_start(IBindStatusCallback *self, DWORD reserved, IBinding *pib)
{
    HRESULT hr = b_start(self, reserved, pib);
    if (ask_result && pib)
        bind_result(pib);
    return hr;
}
static HRESULT WINAPI m_stop(IBindStatusCallback *self, HRESULT hr, LPCWSTR text)
{
    if (ask_result && ((BSC *)self)->binding) {
        put("  before OnStopBinding's end");
        bind_result(((BSC *)self)->binding);
    }
    return b_stop(self, hr, text);
}
static HRESULT WINAPI m_info(IBindStatusCallback *self, DWORD *flags, BINDINFO *to)
{
    HRESULT hr = b_info(self, flags, to);
    if (info) {
        DWORD size = to->cbSize;
        memcpy(to, info, size);
        to->cbSize = size;
    }
    return info_result ? info_result : hr;
}
static ULONG count(void *u)
{
    IUnknown_AddRef((IUnknown *)u);
    return IUnknown_Release((IUnknown *)u);
}
static void look_into(IStorage *s)
{
    STATSTG st;
    IStream *in = NULL;
    char c[8] = "";
    ULONG n = 77;
    HRESULT hr;
    memset(&st, 0x55, sizeof st);
    hr = IStorage_Stat(s, &st, STATFLAG_DEFAULT);
    put("    the storage: Stat %08lX", hr);
    if (hr == S_OK)
        put("      name \"%ls\" type %lu mode %08lX", st.pwcsName ? st.pwcsName : L"(null)", st.type,
            st.grfMode);
    hr = IStorage_OpenStream(s, L"Inside", NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &in);
    put("      OpenStream %08lX", hr);
    if (hr == S_OK) {
        hr = IStream_Read(in, c, 5, &n);
        put("      Read %08lX %lu \"%.5s\"", hr, n, c);
        IStream_Release(in);
    }
}
static HRESULT WINAPI m_data(IBindStatusCallback *self, DWORD bscf, DWORD size, FORMATETC *f,
                             STGMEDIUM *m)
{
    BSC *b = (BSC *)self;
    HRESULT hr = b_data(self, bscf, size, f, m);
    if (storage && m->tymed == TYMED_ISTORAGE)
        look_into(m->pstg);
    if (medium) {
        IStream *s = m->tymed == TYMED_ISTREAM ? m->pstm : NULL;
        if (s) {
            IStream_AddRef(s);
            put("    the stream has %lu", count(s));
        }
        if (b->binding)
            put("    the binding has %lu", count(b->binding));
        ReleaseStgMedium(m);
        put("    ReleaseStgMedium: tymed %lX, %s, release %s", m->tymed,
            m->pstm ? "something" : "nothing", m->pUnkForRelease ? "yes" : "no");
        if (s)
            put("    the stream has %lu", IStream_Release(s) + 1);
        if (b->binding)
            put("    the binding has %lu", count(b->binding));
    }
    return hr;
}
static void more_bsc(BSC *b, DWORD flags)
{
    new_bsc(b, 'b', flags);
    more_vtbl = b_vtbl;
    more_vtbl.QueryInterface = m_qi;
    more_vtbl.OnStartBinding = m_start;
    more_vtbl.OnStopBinding = m_stop;
    more_vtbl.GetBindInfo = m_info;
    more_vtbl.OnDataAvailable = m_data;
    b->v = &more_vtbl;
}

static void bound(const WCHAR *url, const IID *iid, DWORD flags)
{
    char title[200];
    BSC b;
    sprintf(title, "%ls, %s, flags %lX", url, iid_name(iid), flags);
    more_bsc(&b, flags);
    open_url(title, url, iid, &b, 0);
}

static void results(void)
{
    BSC b;
    put("GetBindResult without the reserved argument");
    ask_result = 1;
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    bound(L"C:\\PRB\\U\\missing.txt", &IID_IStream, 0);
    bound(L"C:\\PRB\\U\\missing.txt", &IID_IStream, 3);
    bound(L"about:blank", &IID_IStream, 0);
    more_bsc(&b, 3);
    b.start = E_ABORT;
    open_url("OnStartBinding gives E_ABORT", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 0);
    bound(L"http://127.0.0.1:81/a.txt", &IID_IStream, 0);
    bound(L"http://127.0.0.1:81/a.txt", &IID_IStream, 3);
}

static void storages(void)
{
    IStorage *s;
    IStream *in;
    IMoniker *m;
    IBindCtx *bc;
    HRESULT hr;
    hr = StgCreateDocfile(L"C:\\PRB\\U\\doc.stg", STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE, 0,
                          &s);
    put("A compound file: %08lX", hr);
    if (hr != S_OK)
        return;
    hr = IStorage_CreateStream(s, L"Inside", STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE, 0, 0, &in);
    if (hr == S_OK) {
        IStream_Write(in, "hello", 5, NULL);
        IStream_Release(in);
    }
    IStorage_Release(s);
    create(NULL, L"C:\\PRB\\U\\doc.stg", &m);
    CreateBindCtx(0, &bc);
    s = NULL;
    hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStorage, (void **)&s);
    put("  no callback: BindToStorage %08lX %s", hr, s ? "object" : "null");
    if (s) {
        look_into(s);
        put("  its last Release %lu", IStorage_Release(s));
    }
    IBindCtx_Release(bc);
    IMoniker_Release(m);
    storage = 1;
    bound(L"C:\\PRB\\U\\doc.stg", &IID_IStorage, 0);
    bound(L"C:\\PRB\\U\\doc.stg", &IID_IStorage, 3);
    bound(L"C:\\PRB\\U\\doc.stg", &IID_IStorage, 0x83);
}

static void releasing(void)
{
    medium = 1;
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 3);
    bound(L"C:\\PRB\\U\\a.txt", &IID_IUnknown, 0);
    bound(L"C:\\PRB\\U\\a.txt", &IID_IUnknown, 3);
}

static void processes(void)
{
    PROCESSENTRY32 p = {sizeof p};
    HANDLE h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    BOOL ok;
    for (ok = Process32First(h, &p); ok; ok = Process32Next(h, &p)) {
        const char *name = strrchr(p.szExeFile, '\\');
        put("    running: %s", name ? name + 1 : p.szExeFile);
    }
    CloseHandle(h);
}

/* One navigation, and what is there after it. */
static void go(const WCHAR *url, const WCHAR *place, OBJ *object, int callback)
{
    IMoniker *m;
    IBindCtx *bc;
    BSC b;
    HRESULT hr;
    int i;
    put("HlinkSimpleNavigateToMoniker %ls, %ls, %s, %s", url, place ? place : L"no place",
        object ? "an object" : "no object", callback ? "a callback" : "no callback");
    create(NULL, url, &m);
    CreateBindCtx(0, &bc);
    more_bsc(&b, 3);
    hr = navigate(m, place, NULL, (IUnknown *)object, callback ? bc : NULL,
                  callback ? (IBindStatusCallback *)&b : NULL, 0, 0);
    put("  %08lX", hr);
    for (i = 0; i < 15; i++)
        pump(NULL, 1000);
    EnumWindows(see, 0);
    processes();
    IBindCtx_Release(bc);
    IMoniker_Release(m);
}
static void navigate_page(void)
{
    go(L"C:\\PRB\\U\\page.htm", L"part", NULL, 1);
}
static void navigate_text(void)
{
    go(L"C:\\PRB\\U\\small.txt", NULL, NULL, 0);
}
static void navigate_program(void)
{
    go(L"C:\\PRB\\U\\prog.exe", NULL, NULL, 0);
}
static void navigate_missing(void)
{
    go(L"C:\\PRB\\U\\missing.htm", NULL, NULL, 0);
}
static void navigate_unknown(void)
{
    go(L"nowhere://a/b", NULL, NULL, 0);
}
static void navigate_object(void)
{
    OBJ o = {ole_vtbl, "the object", &IID_IOleObject, 1};
    go(L"C:\\PRB\\U\\page.htm", NULL, &o, 0);
}

static void navigate_part(void)
{
    go(L"file:///C:/PRB/U/page.htm#part", NULL, NULL, 0);
}
static void navigate_missing_part(void)
{
    go(L"file:///C:/PRB/U/missing.htm#part", NULL, NULL, 0);
}

static void navigate_folder(void)
{
    go(L"C:\\PRB\\U\\sub#2\\missing.htm", NULL, NULL, 0);
}
static void navigate_slash(void)
{
    go(L"file:///C:/PRB/U/page.htm#a/b", NULL, NULL, 0);
}
static void navigate_folder_part(void)
{
    go(L"file:///C:/PRB/U/sub#part", NULL, NULL, 0);
}

static int compare(const void *a, const void *b)
{
    return lstrcmpA(a, b);
}

/* The extensions in the registry, and the types of some with a text in the
 * file. */
static void extensions(void)
{
    static char names[1500][24];
    static const char *const tried[] = {"html", "wav", "avi", "exe", "zip", "pdf", "js", "doc", "jpeg",
                                        "mpg", "mp3", "url", "dll", "ini", "log", "bat", "qqq"};
    DWORD i, n = 0, pass;
    for (i = 0; n < 1500 && RegEnumKeyA(HKEY_CLASSES_ROOT, i, names[n], 24) != ERROR_NO_MORE_ITEMS; i++)
        if (names[n][0] == '.') {
            CharLowerA(names[n]);
            ++n;
        }
    qsort(names, n, sizeof *names, compare);
    for (pass = 0; pass < 2; pass++) {
        put(pass ? "Extensions without a Content Type" : "Extensions with a Content Type");
        for (i = 0; i < n; i++) {
            HKEY key;
            char type[200] = "";
            DWORD size = sizeof type;
            LONG error;
            if (RegOpenKeyA(HKEY_CLASSES_ROOT, names[i], &key))
                continue;
            error = RegQueryValueExA(key, "Content Type", NULL, NULL, (BYTE *)type, &size);
            RegCloseKey(key);
            if (pass && error)
                put("  %s", names[i]);
            if (!pass && !error)
                put("  %s %s", names[i], type);
        }
    }
    put("A text in a file");
    for (i = 0; i < sizeof tried / sizeof *tried; i++) {
        char path[80], title[80];
        WCHAR wide[80];
        IMoniker *m;
        IBindCtx *bc;
        IUnknown *u = NULL;
        BSC b;
        sprintf(path, "C:\\PRB\\U\\plain.%s", tried[i]);
        make(path, "some text", 300);
        MultiByteToWideChar(CP_ACP, 0, path, -1, wide, 80);
        sprintf(title, "  .%s", tried[i]);
        new_bsc(&b, 'b', 3);
        b.quiet = title;
        create(NULL, wide, &m);
        CreateBindCtx(0, &bc);
        reg(bc, (IBindStatusCallback *)&b, NULL, 0);
        IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&u);
        if (u)
            IUnknown_Release(u);
        IMoniker_Release(m);
        IBindCtx_Release(bc);
        DeleteFileA(path);
    }
}

static const WCHAR *const servers[] = {
    L"http://no-such-host.invalid/a", L"http://localhost:81/a", L"https://127.0.0.1:81/a",
    L"ftp://127.0.0.1:81/a",          L"gopher://127.0.0.1:81/a"};
static const WCHAR *const others[] = {
    L"   C:\\PRB\\U\\a.txt  ", L"file:///C|/PRB/U/a.txt", L"c:a.txt", L"\\\\nowhere\\share\\a.txt",
    L"javascript:1",           L"http:a",                 L"about:x", L"mailto:someone",
    L"res://nothing",          L"/PRB/U/a.txt",           L"file:a.txt"};

static void address(const WCHAR *url)
{
    BSC b;
    char title[200];
    SetCurrentDirectoryA("C:\\PRB\\U");
    bound(url, &IID_IStream, 0);
    more_bsc(&b, 3);
    sprintf(title, "%ls, asynchronous", url);
    b.reads = 1;
    open_url(title, url, &IID_IStream, &b, 0);
    sprintf(title, "%ls, no callback", url);
    open_url(title, url, &IID_IStream, NULL, 0);
}

static void contexts(void)
{
    static const WCHAR *const urls[] = {L"C:\\PRB\\U\\a.txt", L"C:\\PRB\\U\\missing.txt"};
    HRESULT(WINAPI * formats)(UINT, FORMATETC *, IEnumFORMATETC **) =
        (void *)GetProcAddress(dll, "CreateFormatEnumerator");
    unsigned i, k;
    for (k = 0; k < 2; k++)
        for (i = 0; i < 2; i++) {
            FORMATETC f = {0, NULL, DVASPECT_CONTENT, -1, TYMED_ISTREAM};
            IEnumFORMATETC *e = NULL;
            IBindCtx *bc = NULL;
            IMoniker *m;
            IUnknown *u = NULL;
            BSC b;
            HRESULT hr;
            f.cfFormat = RegisterClipboardFormatA("text/html");
            put("CreateAsyncBindCtx, %s, %ls", k ? "formats: text/html" : "no formats", urls[i]);
            if (k) {
                hr = formats ? formats(1, &f, &e) : E_NOTIMPL;
                put("  CreateFormatEnumerator %08lX", hr);
                if (hr != S_OK)
                    continue;
            }
            more_bsc(&b, 3);
            hr = async(0, (IBindStatusCallback *)&b, e, &bc);
            put("  %08lX", hr);
            if (hr != S_OK)
                continue;
            params("its", bc);
            create(NULL, urls[i], &m);
            when = "binding";
            hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&u);
            when = "";
            put("  BindToStorage %08lX %s", hr, u ? "object" : "null");
            if (u)
                IUnknown_Release(u);
            pump(&b, 2000);
            IMoniker_Release(m);
            put("  the context's last Release %lu, the callback has %ld", IBindCtx_Release(bc), b.refs);
            if (e)
                IEnumFORMATETC_Release(e);
        }
}

static void composing(void)
{
    IMoniker *m, *file, *p = (IMoniker *)1;
    IEnumMoniker *e;
    CLSID clsid;
    DWORD kind = 77;
    HRESULT hr;
    create(NULL, L"C:\\PRB\\U\\a.txt", &m);
    CreateFileMoniker(L"b.txt", &file);
    hr = IMoniker_ComposeWith(m, file, FALSE, &p);
    put("ComposeWith a file moniker %08lX %s", hr,
        p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (hr == S_OK && p) {
        IMoniker_GetClassID(p, &clsid);
        IMoniker_IsSystemMoniker(p, &kind);
        put("  class %s, system moniker %lu", iid_name(&clsid), kind);
        show_name("  its name", p);
        if (IMoniker_Enum(p, TRUE, &e) == S_OK && e) {
            IMoniker *part;
            while (IEnumMoniker_Next(e, 1, &part, NULL) == S_OK) {
                show_name("  a part", part);
                IMoniker_Release(part);
            }
            IEnumMoniker_Release(e);
        }
        IMoniker_Release(p);
    }
    IMoniker_Release(file);
    IMoniker_Release(m);
}

static void unloading(void)
{
    HRESULT(WINAPI * can)(void) = (void *)GetProcAddress(dll, "DllCanUnloadNow");
    IMoniker *m;
    IBindCtx *bc;
    IStream *s = NULL;
    BSC b;
    put("DllCanUnloadNow before %08lX", can());
    create(NULL, L"C:\\PRB\\U\\a.txt", &m);
    put("  with a moniker %08lX", can());
    CreateBindCtx(0, &bc);
    IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&s);
    put("  with a stream too %08lX", can());
    IMoniker_Release(m);
    put("  with a stream %08lX", can());
    IStream_Release(s);
    put("  with neither %08lX", can());
    new_bsc(&b, 'b', 0);
    reg(bc, (IBindStatusCallback *)&b, NULL, 0);
    put("  with a holder %08lX", can());
    IBindCtx_Release(bc);
    put("  without it %08lX", can());
}

static void interfaces(void)
{
    static OBJ service = {service_vtbl, "the service provider", &IID_IServiceProvider, 1};
    static OBJ protocol = {protocol_vtbl, "the protocol", &IID_IInternetProtocol, 1};
    put("A callback with IServiceProvider");
    also = &service;
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    put("  it has %ld", service.refs);
    put("A callback with IInternetProtocol");
    also = &protocol;
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    put("  it has %ld", protocol.refs);
}

static void infos(void)
{
    static OBJ owner = {unknown_vtbl, "the medium's owner", NULL, 1};
    static const WCHAR more[] = L"?extra";
    BINDINFO i;
    memset(&i, 0, sizeof i);
    info = &i;
    put("BINDINFO with a szExtraInfo");
    i.szExtraInfo = CoTaskMemAlloc(sizeof more);
    memcpy(i.szExtraInfo, more, sizeof more);
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    i.szExtraInfo = NULL;
    put("BINDINFO with data to post and its owner");
    i.dwBindVerb = BINDVERB_POST;
    i.cbstgmedData = 5;
    i.stgmedData.tymed = TYMED_HGLOBAL;
    i.stgmedData.hGlobal = GlobalAlloc(GMEM_FIXED, 5);
    i.stgmedData.pUnkForRelease = (IUnknown *)&owner;
    owner.refs = 10;
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    put("  the owner has %ld of 10", owner.refs);
}

/* Whether each part of a BINDINFO is freed after a binding that ends so. */
static void freed_info(const WCHAR *url, const IID *iid, HRESULT start, int no_kind)
{
    static const WCHAR more[] = L"?extra";
    OBJ extra = {unknown_vtbl, "the BINDINFO's pUnk", NULL, 10};
    BINDINFO i;
    BSC b;
    IMalloc *tasks;
    char title[200];
    memset(&i, 0, sizeof i);
    i.szExtraInfo = CoTaskMemAlloc(sizeof more);
    memcpy(i.szExtraInfo, more, sizeof more);
    i.szCustomVerb = CoTaskMemAlloc(sizeof more);
    memcpy(i.szCustomVerb, more, sizeof more);
    i.dwBindVerb = BINDVERB_POST;
    i.cbstgmedData = 5;
    i.stgmedData.tymed = TYMED_HGLOBAL;
    i.stgmedData.hGlobal = GlobalAlloc(GMEM_MOVEABLE, 5);
    i.pUnk = (IUnknown *)&extra;
    info = &i;
    more_bsc(&b, 0);
    b.start = start;
    sprintf(title, "%ls, OnStartBinding gives %08lX%s", url, start, no_kind ? ", an odd interface" : "");
    open_url(title, url, iid, &b, 0);
    CoGetMalloc(1, &tasks);
    put("  left: szExtraInfo %d, szCustomVerb %d, the data's size %lu, pUnk's references %ld of 10",
        IMalloc_DidAlloc(tasks, i.szExtraInfo), IMalloc_DidAlloc(tasks, i.szCustomVerb),
        GlobalSize(i.stgmedData.hGlobal), extra.refs);
    info = NULL;
}
static void freed_infos(void)
{
    put("What is left of a BINDINFO");
    freed_info(L"C:\\PRB\\U\\a.txt", &IID_IStream, S_OK, 0);
    freed_info(L"C:\\PRB\\U\\missing.txt", &IID_IStream, S_OK, 0);
    freed_info(L"C:\\PRB\\U\\a.txt", &IID_IStream, E_ABORT, 0);
    freed_info(L"nowhere://a/b", &IID_IStream, S_OK, 0);
    freed_info(L"C:\\PRB\\U\\a.txt", &IID_IOleObject, S_OK, 1);
}
/* Data without an owner that isn't a global block, and a GetBindInfo that
 * fails after it has filled the BINDINFO. */
static void freed_others(void)
{
    OBJ stream = {unknown_vtbl, "the data's stream", NULL, 10};
    OBJ owner = {unknown_vtbl, "the medium's owner", NULL, 10};
    OBJ extra = {unknown_vtbl, "the BINDINFO's pUnk", NULL, 10};
    BINDINFO i;
    BSC b;
    memset(&i, 0, sizeof i);
    i.dwBindVerb = BINDVERB_POST;
    i.stgmedData.tymed = TYMED_ISTREAM;
    i.stgmedData.pstm = (IStream *)&stream;
    info = &i;
    put("BINDINFO with a stream to post");
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    put("  the stream has %ld of 10", stream.refs);
    i.stgmedData.pUnkForRelease = (IUnknown *)&owner;
    put("BINDINFO with a stream to post and its owner");
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStream, 0);
    put("  the stream has %ld of 10, the owner %ld of 10", stream.refs, owner.refs);
    memset(&i, 0, sizeof i);
    i.dwBindVerb = BINDVERB_POST;
    i.stgmedData.tymed = TYMED_HGLOBAL;
    i.stgmedData.hGlobal = GlobalAlloc(GMEM_MOVEABLE, 5);
    i.pUnk = (IUnknown *)&extra;
    more_bsc(&b, 0);
    info_result = E_FAIL;
    open_url("GetBindInfo fills it and gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 0);
    put("  left: the data's size %lu, pUnk's references %ld of 10", GlobalSize(i.stgmedData.hGlobal),
        extra.refs);
}
static void last_results(void)
{
    put("GetBindResult of the rest");
    ask_result = 1;
    bound(L"ftp://no-such-host.invalid/a", &IID_IStream, 0);
    bound(L"gopher://no-such-host.invalid/a", &IID_IStream, 0);
    bound(L"https://no-such-host.invalid/a", &IID_IStream, 0);
    bound(L"C:\\PRB\\U\\nowhere\\a.txt", &IID_IStream, 0);
    bound(L"\\\\nowhere\\share\\a.txt", &IID_IStream, 0);
    bound(L"mailto:someone", &IID_IStream, 0);
    bound(L"http:a", &IID_IStream, 0);
    bound(L"about:x", &IID_IStream, 0);
}
static void more_results(void)
{
    BSC b;
    put("GetBindResult of other addresses");
    ask_result = 1;
    bound(L"https://127.0.0.1:81/a", &IID_IStream, 0);
    bound(L"http://no-such-host.invalid/a", &IID_IStream, 0);
    bound(L"ftp://127.0.0.1/a", &IID_IStream, 0);
    bound(L"gopher://127.0.0.1/a", &IID_IStream, 0);
    bound(L"javascript:1", &IID_IStream, 0);
    bound(L"res://nothing/a", &IID_IStream, 0);
    bound(L"C:\\PRB\\U", &IID_IStream, 0);
    bound(L"C:\\PRB\\U\\a.txt", &IID_IStorage, 0);
    more_bsc(&b, 0);
    b.start = E_FAIL;
    open_url("OnStartBinding gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 0);
}

static void stream_more(void)
{
    IMoniker *m;
    IBindCtx *bc;
    IStream *s = NULL, *other = NULL;
    LARGE_INTEGER to;
    ULARGE_INTEGER at;
    STATSTG st;
    HANDLE h;
    WIN32_FIND_DATAA find;
    char c[8];
    ULONG n;
    HRESULT hr;
    make("C:\\PRB\\U\\grow.txt", "0123456789", 20);
    create(NULL, L"C:\\PRB\\U\\grow.txt", &m);
    CreateBindCtx(0, &bc);
    hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&s);
    put("The stream: %08lX", hr);
    if (hr != S_OK)
        return;
    to.QuadPart = 5;
    IStream_Seek(s, to, STREAM_SEEK_SET, NULL);
    to.QuadPart = -1;
    at.QuadPart = 77;
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, &at);
    put("  at 5, Seek -1 from the start %08lX, place %lu", hr, at.LowPart);
    memset(c, 0, sizeof c);
    hr = IStream_Read(s, c, 1, &n);
    put("  then Read 1 %08lX %lu \"%s\"", hr, n, c);
    hr = IStream_Seek(s, to, 9, &at);
    memset(c, 0, sizeof c);
    IStream_Read(s, c, 1, &n);
    put("  Seek with origin 9 %08lX, then Read 1 %lu \"%s\"", hr, n, c);
    hr = IStream_Clone(s, &other);
    memset(c, 0, sizeof c);
    if (hr == S_OK && other)
        IStream_Read(other, c, 1, &n);
    put("  Clone %08lX, its Read 1 %lu \"%s\"", hr, n, c);
    memset(c, 0, sizeof c);
    IStream_Read(s, c, 1, &n);
    put("  the first one's Read 1 %lu \"%s\"", n, c);
    if (other)
        IStream_Release(other);
    memset(&st, 0x55, sizeof st);
    hr = IStream_Stat(s, &st, STATFLAG_NONAME);
    h = FindFirstFileA("C:\\PRB\\U\\grow.txt", &find);
    FindClose(h);
    put("  Stat %08lX times: written %s, made %s, read %s", hr,
        !(st.mtime.dwLowDateTime | st.mtime.dwHighDateTime) ? "0"
        : !memcmp(&st.mtime, &find.ftLastWriteTime, 8) ? "the file's" : "other",
        !(st.ctime.dwLowDateTime | st.ctime.dwHighDateTime) ? "0"
        : !memcmp(&st.ctime, &find.ftCreationTime, 8) ? "the file's" : "other",
        !(st.atime.dwLowDateTime | st.atime.dwHighDateTime) ? "0"
        : !memcmp(&st.atime, &find.ftLastAccessTime, 8) ? "the file's" : "other");
    h = CreateFileA("C:\\PRB\\U\\grow.txt", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                    OPEN_EXISTING, 0, NULL);
    put("  more written to the file: %s", h == INVALID_HANDLE_VALUE ? "no" : "yes");
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, "MORE", 4, &n, NULL);
    CloseHandle(h);
    to.QuadPart = 0;
    hr = IStream_Seek(s, to, STREAM_SEEK_END, &at);
    put("  Seek to the end %08lX at %lu", hr, at.LowPart);
    memset(c, 0, sizeof c);
    hr = IStream_Read(s, c, 4, &n);
    put("  Read 4 %08lX %lu \"%s\"", hr, n, c);
    to.QuadPart = 18;
    IStream_Seek(s, to, STREAM_SEEK_SET, NULL);
    memset(c, 0, sizeof c);
    hr = IStream_Read(s, c, 6, &n);
    put("  Read 6 at 18 %08lX %lu \"%.2s\"", hr, n, n == 6 ? c + 2 : "");
    hr = IStream_Stat(s, &st, STATFLAG_NONAME);
    put("  Stat %08lX size %lu", hr, st.cbSize.LowPart);
    IStream_Release(s);
}

/* A name with its characters beyond ASCII in hex. */
static void escaped(const WCHAR *url)
{
    IMoniker *m = NULL;
    IBindCtx *bc;
    WCHAR *name = NULL, *w;
    HRESULT hr = create(NULL, url, &m);
    if (FAILED(hr)) {
        put("  %08lX", hr);
        return;
    }
    CreateBindCtx(0, &bc);
    hr = IMoniker_GetDisplayName(m, bc, NULL, &name);
    fprintf(out, "  ");
    for (w = (WCHAR *)url; *w; w++)
        fprintf(out, *w < 128 ? "%c" : "{%04X}", *w);
    fprintf(out, " %08lX \"", hr);
    for (w = name; w && *w; w++)
        fprintf(out, *w < 128 ? "%c" : "{%04X}", *w);
    fputs("\"\r\n", out);
    CoTaskMemFree(name);
    IBindCtx_Release(bc);
    IMoniker_Release(m);
}
static void escapes(void)
{
    static const WCHAR *const urls[] = {L"file:///C:/PRB/U/%E4.txt", L"file:///C:/PRB/U/%C3%A4.txt",
                                        L"file:///C:/PRB/U/\x00E4.txt", L"C:\\PRB\\U\\\x00E4.txt",
                                        L"file:///C:/%80%20%81", L"http://a.com/%E4\x00E4"};
    static const WCHAR *const dots[] = {L"https://a.com/b/../c", L"ftp://a.com/b/../c",
                                        L"gopher://a.com/b/../c", L"ftp://a.com/b/./c/..",
                                        L"http://a.com/b/../../c", L"ftp://a.com/b/../../c"};
    unsigned i;
    put("Escapes, in code page %u", GetACP());
    make("C:\\PRB\\U\\\xE4.txt", "umlaut", 50);
    for (i = 0; i < sizeof urls / sizeof *urls; i++)
        escaped(urls[i]);
    for (i = 0; i < 3; i++) {
        IMoniker *m;
        IBindCtx *bc;
        IStream *s = NULL;
        HRESULT hr;
        create(NULL, urls[i], &m);
        CreateBindCtx(0, &bc);
        hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&s);
        put("  bound: %08lX", hr);
        if (s)
            IStream_Release(s);
        IBindCtx_Release(bc);
        IMoniker_Release(m);
    }
    put("Dots");
    for (i = 0; i < sizeof dots / sizeof *dots; i++)
        escaped(dots[i]);
}

/* Ends a section that waits too long, and the log goes on. */
static DWORD WINAPI too_long(void *ms)
{
    Sleep((DWORD)ms);
    put("(time is up)");
    ExitProcess(3);
    return 0;
}

static void (*const sections[])(void) = {
    results,      storages,      releasing,        extensions,       contexts,
    composing,    unloading,     interfaces,       infos,            stream_more,
    escapes,      freed_infos,   more_results,     freed_others,
    last_results, navigate_page, navigate_text,    navigate_program, navigate_missing,
    navigate_unknown, navigate_part, navigate_missing_part, navigate_folder,
    navigate_slash, navigate_folder_part, navigate_object};
#define SECTIONS (sizeof sections / sizeof *sections)
#define SERVERS (sizeof servers / sizeof *servers)
#define OTHERS (sizeof others / sizeof *others)

static void part(unsigned i)
{
    STARTUPINFOA si = {sizeof si};
    PROCESS_INFORMATION pi;
    char line[2 * MAX_PATH];
    GetModuleFileNameA(NULL, line, MAX_PATH);
    sprintf(line + strlen(line), " %u", i);
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi))
        return;
    WaitForSingleObject(pi.hProcess, 100000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    DWORD id;
    unsigned i;
    main_thread = GetCurrentThreadId();
    dll = LoadLibraryA("URLMON.DLL");
    create = (void *)GetProcAddress(dll, "CreateURLMoniker");
    reg = (void *)GetProcAddress(dll, "RegisterBindStatusCallback");
    async = (void *)GetProcAddress(dll, "CreateAsyncBindCtx");
    navigate = (void *)GetProcAddress(dll, "HlinkSimpleNavigateToMoniker");
    if (*cmd >= '0' && *cmd <= '9') {
        SetUnhandledExceptionFilter(fault);
        CoInitialize(NULL);
        out = fopen(LOG, "ab");
        i = atoi(cmd);
        CreateThread(NULL, 0, too_long, (void *)80000, 0, &id);
        if (i < SECTIONS)
            sections[i]();
        else if (i < SECTIONS + SERVERS)
            address(servers[i - SECTIONS]);
        else
            address(others[i - SECTIONS - SERVERS]);
        fclose(out);
        return 0;
    }
    /* A copy that is started without an argument only says so. */
    if (strstr(GetCommandLineA(), "prog") || strstr(GetCommandLineA(), "PROG")) {
        out = fopen(LOG, "ab");
        put("  prog.exe was started");
        fclose(out);
        return 0;
    }
    DeleteFileA(LOG);
    CreateDirectoryA("C:\\PRB\\U", NULL);
    CreateDirectoryA("C:\\PRB\\U\\sub", NULL);
    CreateDirectoryA("C:\\PRB\\U\\sub#2", NULL);
    make("C:\\PRB\\U\\a.txt", "some text", 20000);
    make("C:\\PRB\\U\\small.txt", "some text", 50);
    make("C:\\PRB\\U\\page.htm", "<html><title>A page</title><body>text</body></html>", 300);
    CopyFileA("C:\\PRB\\URLMK2.EXE", "C:\\PRB\\U\\prog.exe", FALSE);
    /* The navigations leave windows, so they come last. */
    for (i = 0; i < 15; i++)
        part(i);
    for (i = SECTIONS; i < SECTIONS + SERVERS + OTHERS; i++)
        part(i);
    for (i = 15; i < SECTIONS; i++)
        part(i);
    out = fopen(LOG, "ab");
    put("done");
    fclose(out);
    return 0;
}
