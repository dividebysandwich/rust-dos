/* URLMON's URL monikers on Windows 98 SE: CreateURLMoniker, the moniker's
 * methods, RegisterBindStatusCallback, CreateAsyncBindCtx, and the calls a
 * bind status callback gets when BindToStorage opens a local file.
 * C:\PRB\URLMK.EXE writes C:\PRB\URLMK.TXT. */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <urlmon.h>

/* {79EAC9C5-BAF9-11CE-8C82-00AA004BA90B}, which MinGW's library lacks. */
DEFINE_GUID(IID_IHlinkFrame, 0x79EAC9C5, 0xBAF9, 0x11CE, 0x8C, 0x82, 0, 0xAA, 0, 0x4B, 0xA9, 0x0B);

static FILE *out;
static DWORD main_thread;
static const char *when = "";
static HMODULE dll;

static HRESULT(WINAPI *create)(IMoniker *, LPCWSTR, IMoniker **);
static HRESULT(WINAPI *reg)(IBindCtx *, IBindStatusCallback *, IBindStatusCallback **, DWORD);
static HRESULT(WINAPI *unreg)(IBindCtx *, IBindStatusCallback *);
static HRESULT(WINAPI *async)(DWORD, IBindStatusCallback *, IEnumFORMATETC *, IBindCtx **);
static HRESULT(WINAPI *async_ex)(IBindCtx *, DWORD, IBindStatusCallback *, IEnumFORMATETC *,
                                 IBindCtx **, DWORD);
static HRESULT(WINAPI *navigate)(IMoniker *, LPCWSTR, LPCWSTR, IUnknown *, IBindCtx *,
                                 IBindStatusCallback *, DWORD, DWORD);

static void put(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    vfprintf(out, fmt, ap);
    va_end(ap);
    fputs("\r\n", out);
    fflush(out);
}

static const struct {
    const IID *iid;
    const char *name;
} names[] = {
    {&IID_IUnknown, "IUnknown"},
    {&IID_IMoniker, "IMoniker"},
    {&IID_IPersist, "IPersist"},
    {&IID_IPersistStream, "IPersistStream"},
    {&IID_IMarshal, "IMarshal"},
    {&IID_IROTData, "IROTData"},
    {&IID_IAsyncMoniker, "IAsyncMoniker"},
    {&IID_IStream, "IStream"},
    {&IID_ISequentialStream, "ISequentialStream"},
    {&IID_IStorage, "IStorage"},
    {&IID_IBinding, "IBinding"},
    {&IID_IBindStatusCallback, "IBindStatusCallback"},
    {&IID_IServiceProvider, "IServiceProvider"},
    {&IID_IHttpNegotiate, "IHttpNegotiate"},
    {&IID_IAuthenticate, "IAuthenticate"},
    {&IID_IWinInetInfo, "IWinInetInfo"},
    {&IID_IWinInetHttpInfo, "IWinInetHttpInfo"},
    {&IID_IInternetBindInfo, "IInternetBindInfo"},
    {&IID_IInternetProtocol, "IInternetProtocol"},
    {&IID_IBindHost, "IBindHost"},
    {&IID_IHlinkFrame, "IHlinkFrame"},
};

static const char *iid_name(const IID *iid)
{
    static char text[2][60];
    static int turn;
    unsigned i;
    for (i = 0; i < sizeof names / sizeof *names; i++)
        if (IsEqualGUID(iid, names[i].iid))
            return names[i].name;
    turn ^= 1;
    sprintf(text[turn], "{%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}", iid->Data1,
            iid->Data2, iid->Data3, iid->Data4[0], iid->Data4[1], iid->Data4[2], iid->Data4[3],
            iid->Data4[4], iid->Data4[5], iid->Data4[6], iid->Data4[7]);
    return text[turn];
}

static void query_all(const char *what, IUnknown *u)
{
    unsigned i;
    fprintf(out, "%s has", what);
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        IUnknown *p = (IUnknown *)1;
        HRESULT hr = IUnknown_QueryInterface(u, names[i].iid, (void **)&p);
        if (hr == S_OK) {
            fprintf(out, " %s%s", names[i].name, p == u ? "" : "(another pointer)");
            IUnknown_Release(p);
        } else if (hr != E_NOINTERFACE || p)
            fprintf(out, " [%s %08lX %s]", names[i].name, hr, p ? "not null" : "null");
    }
    fputs("\r\n", out);
}

/* A bind status callback that logs what it is told. */
typedef struct {
    IBindStatusCallbackVtbl *v;
    LONG refs;
    DWORD flags;       /* GetBindInfo's BINDF */
    int reads;         /* 0 all, 1 nothing, 2 one read of 1000, 3 later */
    HRESULT start, info, progress, data, stop;
    int refs_of; /* log the references of what OnDataAvailable gets */
    int abort_at;      /* 1 in OnStartBinding, 2 in the first OnDataAvailable */
    int stopped;
    DWORD total;
    int stats;
    char name;
    const char *quiet; /* log only the MIME type, after this */
    IBinding *binding;
    IStream *kept;
} BSC;

static const char *place(void)
{
    static char text[40];
    sprintf(text, "%s%s", when, GetCurrentThreadId() == main_thread ? "" : " OTHER THREAD");
    return text;
}

static HRESULT WINAPI b_qi(IBindStatusCallback *self, REFIID iid, void **p)
{
    BSC *b = (BSC *)self;
    if (!b->quiet)
        put("  %c %s QueryInterface %s", b->name, place(), iid_name(iid));
    if (IsEqualGUID(iid, &IID_IUnknown) || IsEqualGUID(iid, &IID_IBindStatusCallback)) {
        *p = self;
        ++b->refs;
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}
static ULONG WINAPI b_addref(IBindStatusCallback *self)
{
    return ++((BSC *)self)->refs;
}
static ULONG WINAPI b_release(IBindStatusCallback *self)
{
    return --((BSC *)self)->refs;
}
static HRESULT WINAPI b_start(IBindStatusCallback *self, DWORD reserved, IBinding *pib)
{
    BSC *b = (BSC *)self;
    if (b->quiet)
        return S_OK;
    put("  %c %s OnStartBinding reserved %lX binding %s", b->name, place(), reserved,
        pib ? "yes" : "null");
    if (pib) {
        b->binding = pib;
        IBinding_AddRef(pib);
        if (b->stats) {
            LONG priority = -99;
            CLSID clsid;
            DWORD result = 0x4242, reserved2 = 0x4242;
            WCHAR *text = (WCHAR *)1;
            HRESULT hr;
            query_all("    the binding", (IUnknown *)pib);
            hr = IBinding_GetPriority(pib, &priority);
            put("    GetPriority %08lX %ld", hr, priority);
            hr = IBinding_SetPriority(pib, 1);
            put("    SetPriority %08lX", hr);
            hr = IBinding_GetPriority(pib, &priority);
            put("    GetPriority %08lX %ld", hr, priority);
            hr = IBinding_Suspend(pib);
            put("    Suspend %08lX", hr);
            memset(&clsid, 0x55, sizeof clsid);
            hr = IBinding_GetBindResult(pib, &clsid, &result, &text, &reserved2);
            put("    GetBindResult %08lX %s %08lX %s", hr, iid_name(&clsid), result,
                text == (WCHAR *)1 ? "text untouched" : text ? "text" : "no text");
        }
        if (b->abort_at == 1)
            put("    Abort %08lX", IBinding_Abort(pib));
    }
    return b->start;
}
static HRESULT WINAPI b_get_priority(IBindStatusCallback *self, LONG *p)
{
    put("  %c %s GetPriority", ((BSC *)self)->name, place());
    return E_NOTIMPL;
}
static HRESULT WINAPI b_low(IBindStatusCallback *self, DWORD reserved)
{
    put("  %c %s OnLowResource", ((BSC *)self)->name, place());
    return S_OK;
}
static HRESULT WINAPI b_progress(IBindStatusCallback *self, ULONG n, ULONG max, ULONG code,
                                 LPCWSTR text)
{
    BSC *b = (BSC *)self;
    if (b->quiet) {
        if (code == BINDSTATUS_MIMETYPEAVAILABLE)
            put("%s: %ls", b->quiet, text);
        return S_OK;
    }
    put("  %c %s OnProgress %lu of %lu status %lu \"%ls\"", b->name, place(), n, max, code,
        text ? text : L"(null)");
    return b->progress;
}
static HRESULT WINAPI b_stop(IBindStatusCallback *self, HRESULT hr, LPCWSTR text)
{
    BSC *b = (BSC *)self;
    if (b->quiet)
        return S_OK;
    put("  %c %s OnStopBinding %08lX \"%ls\", read %lu", b->name, place(), hr,
        text ? text : L"(null)", b->total);
    if (b->binding) {
        if (b->stats) {
            CLSID clsid;
            DWORD result = 0x4242, reserved = 0x4242;
            WCHAR *t = (WCHAR *)1;
            memset(&clsid, 0x55, sizeof clsid);
            hr = IBinding_GetBindResult(b->binding, &clsid, &result, &t, &reserved);
            put("    GetBindResult %08lX %s %08lX %s", hr, iid_name(&clsid), result,
                t == (WCHAR *)1 ? "text untouched" : t ? "text" : "no text");
            put("    Abort %08lX", IBinding_Abort(b->binding));
        }
        IBinding_Release(b->binding);
        b->binding = NULL;
    }
    b->stopped = 1;
    return b->stop;
}
static HRESULT WINAPI b_info(IBindStatusCallback *self, DWORD *flags, BINDINFO *info)
{
    BSC *b = (BSC *)self;
    DWORD i, size = info->cbSize;
    int clean = 1;
    for (i = 4; i < size; i++)
        clean &= !((BYTE *)info)[i];
    if (!b->quiet)
        put("  %c %s GetBindInfo flags %08lX size %lu %s", b->name, place(), *flags, size,
        clean ? "zeroed" : "not zeroed");
    *flags = b->flags;
    memset(info, 0, size);
    info->cbSize = size;
    return b->info;
}

static void log_stat(IStream *s)
{
    STATSTG st;
    HRESULT hr;
    memset(&st, 0x55, sizeof st);
    hr = IStream_Stat(s, &st, STATFLAG_DEFAULT);
    if (hr == S_OK) {
        put("    Stat name \"%ls\" type %lu size %lu mode %08lX locks %lu class %s state %08lX",
            st.pwcsName ? st.pwcsName : L"(null)", st.type, st.cbSize.LowPart, st.grfMode,
            st.grfLocksSupported, iid_name(&st.clsid), st.grfStateBits);
        if (st.pwcsName)
            CoTaskMemFree(st.pwcsName);
    } else
        put("    Stat %08lX", hr);
    memset(&st, 0x55, sizeof st);
    hr = IStream_Stat(s, &st, STATFLAG_NONAME);
    put("    Stat without a name %08lX name %s", hr,
        !st.pwcsName ? "null" : (DWORD)st.pwcsName == 0x55555555 ? "untouched" : "there");
}

static void stream_calls(IStream *s)
{
    LARGE_INTEGER to;
    ULARGE_INTEGER at, size;
    IStream *other = (IStream *)1;
    ULONG n = 77;
    char c[4];
    HRESULT hr;
    query_all("    the stream", (IUnknown *)s);
    log_stat(s);
    to.QuadPart = 0;
    at.QuadPart = 77;
    hr = IStream_Seek(s, to, STREAM_SEEK_CUR, &at);
    put("    Seek 0 from here %08lX at %lu", hr, at.LowPart);
    to.QuadPart = 5;
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, &at);
    put("    Seek 5 from the start %08lX at %lu", hr, at.LowPart);
    hr = IStream_Read(s, c, 2, &n);
    put("    Read 2 %08lX %lu: %02X %02X", hr, n, (BYTE)c[0], (BYTE)c[1]);
    to.QuadPart = -3;
    hr = IStream_Seek(s, to, STREAM_SEEK_END, &at);
    put("    Seek -3 from the end %08lX at %lu", hr, at.LowPart);
    hr = IStream_Read(s, c, 4, &n);
    put("    Read 4 %08lX %lu", hr, n);
    to.QuadPart = 1000000;
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, &at);
    put("    Seek past the end %08lX at %lu", hr, at.LowPart);
    to.QuadPart = -1;
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, &at);
    put("    Seek -1 from the start %08lX at %lu", hr, at.LowPart);
    hr = IStream_Seek(s, to, 9, &at);
    put("    Seek with origin 9 %08lX", hr);
    to.QuadPart = 0;
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, NULL);
    put("    Seek 0 from the start, no place %08lX", hr);
    n = 77;
    hr = IStream_Write(s, c, 2, &n);
    put("    Write 2 %08lX %lu", hr, n);
    size.QuadPart = 10;
    put("    SetSize %08lX", IStream_SetSize(s, size));
    put("    Commit %08lX", IStream_Commit(s, 0));
    put("    Revert %08lX", IStream_Revert(s));
    at.QuadPart = 0;
    put("    LockRegion %08lX", IStream_LockRegion(s, at, size, LOCK_WRITE));
    put("    UnlockRegion %08lX", IStream_UnlockRegion(s, at, size, LOCK_WRITE));
    hr = IStream_Clone(s, &other);
    put("    Clone %08lX %s", hr, other == (IStream *)1 ? "untouched" : other ? "there" : "null");
    if (hr == S_OK && other)
        IStream_Release(other);
    hr = CreateStreamOnHGlobal(NULL, TRUE, &other);
    if (hr == S_OK) {
        ULARGE_INTEGER r, w;
        r.QuadPart = w.QuadPart = 77;
        size.QuadPart = 10;
        hr = IStream_CopyTo(s, other, size, &r, &w);
        put("    CopyTo 10 %08lX read %lu written %lu", hr, r.LowPart, w.LowPart);
        IStream_Release(other);
    }
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, NULL);
    hr = IStream_Read(s, c, 0, &n);
    put("    Read 0 %08lX %lu", hr, n);
    hr = IStream_Read(s, c, 1, NULL);
    put("    Read 1, no count %08lX", hr);
    hr = IStream_Seek(s, to, STREAM_SEEK_SET, NULL);
}

/* Read the stream in blocks of 2048 to its end. */
static void read_all(BSC *b, IStream *s)
{
    static char buf[2048];
    HRESULT hr;
    ULONG n, sum = 0, calls = 0;
    do {
        n = 77;
        hr = IStream_Read(s, buf, sizeof buf, &n);
        ++calls;
        if (SUCCEEDED(hr))
            sum += n;
    } while (hr == S_OK && n);
    b->total += sum;
    put("    read %lu in %lu calls, the last gave %08lX and %lu", sum, calls, hr, n);
}

static HRESULT WINAPI b_data(IBindStatusCallback *self, DWORD bscf, DWORD size, FORMATETC *f,
                             STGMEDIUM *m)
{
    BSC *b = (BSC *)self;
    char format[80] = "";
    if (b->quiet)
        return S_OK;
    if (f && f->cfFormat)
        GetClipboardFormatNameA(f->cfFormat, format, sizeof format);
    put("  %c %s OnDataAvailable flags %lX size %lu format %s \"%s\" ptd %s aspect %lX index %ld "
        "tymed %lX; medium tymed %lX release %s",
        b->name, place(), bscf, size, f && f->cfFormat ? "named" : "0", format,
        f && f->ptd ? "yes" : "no", f ? f->dwAspect : 0, f ? f->lindex : 0, f ? f->tymed : 0,
        m ? m->tymed : 0, m && m->pUnkForRelease ? "yes" : "no");
    if (m && m->tymed == TYMED_ISTREAM && m->pstm) {
        if (b->reads == 0)
            read_all(b, m->pstm);
        else if (b->reads == 2) {
            static char buf[1000];
            ULONG n = 77;
            HRESULT hr = IStream_Read(m->pstm, buf, sizeof buf, &n);
            put("    Read 1000 %08lX %lu", hr, n);
            b->total += n;
        } else if (b->reads == 3 && !b->kept) {
            b->kept = m->pstm;
            IStream_AddRef(b->kept);
        }
        if (b->stats && (bscf & BSCF_LASTDATANOTIFICATION))
            stream_calls(m->pstm);
        if (b->refs_of && m->pUnkForRelease) {
            ULONG n = IStream_AddRef(m->pstm);
            put("    the stream's AddRef %lu", n);
            n = IStream_Release(m->pstm);
            put("    its Release %lu", n);
            n = IUnknown_AddRef(m->pUnkForRelease);
            put("    the owner's AddRef %lu, the binding %s", n,
                (void *)m->pUnkForRelease == (void *)b->binding ? "itself" : "no");
            n = IUnknown_Release(m->pUnkForRelease);
            put("    its Release %lu", n);
        }
    } else if (m && m->tymed == TYMED_FILE)
        put("    file %ls", m->lpszFileName);
    if (b->abort_at == 2 && b->binding) {
        b->abort_at = 0;
        put("    Abort %08lX", IBinding_Abort(b->binding));
    }
    if (b->abort_at == 3 && b->binding) {
        b->abort_at = 0;
        put("    Resume %08lX", IBinding_Resume(b->binding));
    }
    return b->data;
}
static HRESULT WINAPI b_object(IBindStatusCallback *self, REFIID iid, IUnknown *u)
{
    put("  %c %s OnObjectAvailable %s %s", ((BSC *)self)->name, place(), iid_name(iid),
        u ? "object" : "null");
    return S_OK;
}

static IBindStatusCallbackVtbl b_vtbl = {b_qi, b_addref, b_release, b_start, b_get_priority,
                                         b_low, b_progress, b_stop, b_info, b_data, b_object};

static void new_bsc(BSC *b, char name, DWORD flags)
{
    memset(b, 0, sizeof *b);
    b->v = &b_vtbl;
    b->refs = 1;
    b->name = name;
    b->flags = flags;
}

static void pump(BSC *b, DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    when = "pumping";
    while ((!b || !b->stopped) && (LONG)(end - GetTickCount()) > 0) {
        MSG msg;
        if (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        } else
            MsgWaitForMultipleObjects(0, NULL, FALSE, 50, QS_ALLINPUT);
    }
    when = "";
}

static void make(const char *name, const char *start, DWORD size)
{
    HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    char buf[1024];
    DWORD n, i;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = "abcdefgh\r\n"[i % 10];
    lstrcpynA(buf, start, sizeof buf);
    buf[lstrlenA(start)] = 'x';
    while (size) {
        DWORD part = size < sizeof buf ? size : sizeof buf;
        WriteFile(h, buf, part, &n, NULL);
        size -= part;
        buf[0] = 'a';
    }
    CloseHandle(h);
}

static void show_name(const char *what, IMoniker *m)
{
    IBindCtx *bc;
    WCHAR *name = NULL;
    HRESULT hr;
    CreateBindCtx(0, &bc);
    hr = IMoniker_GetDisplayName(m, bc, NULL, &name);
    put("%s: %08lX \"%ls\"", what, hr, name ? name : L"(null)");
    if (name)
        CoTaskMemFree(name);
    IBindCtx_Release(bc);
}

static void made(const WCHAR *base, const WCHAR *url)
{
    IMoniker *b = NULL, *m = (IMoniker *)1;
    char what[300];
    HRESULT hr;
    if (base)
        create(NULL, base, &b);
    hr = create(b, url, &m);
    sprintf(what, "  \"%ls\"%s%ls: %08lX", url, base ? " on " : "", base ? base : L"", hr);
    if (SUCCEEDED(hr) && m) {
        show_name(what, m);
        IMoniker_Release(m);
    } else
        put("%s %s", what, m == (IMoniker *)1 ? "untouched" : m ? "there" : "null");
    if (b)
        IMoniker_Release(b);
}

/* Bind the URL as the Flash control does: everything is released as soon as
 * BindToStorage returns. */
static void open_url(const char *title, const WCHAR *url, const IID *iid, BSC *b, int keep)
{
    IMoniker *m = NULL;
    IBindCtx *bc = NULL;
    IUnknown *u = (IUnknown *)1;
    HRESULT hr, hr2 = 1;
    LONG left;
    put("%s", title);
    hr = create(NULL, url, &m);
    if (FAILED(hr)) {
        put("  CreateURLMoniker %08lX", hr);
        return;
    }
    CreateBindCtx(0, &bc);
    if (b) {
        hr2 = reg(bc, (IBindStatusCallback *)b, NULL, 0);
        if (hr2)
            put("  RegisterBindStatusCallback %08lX", hr2);
    }
    when = "binding";
    hr = IMoniker_BindToStorage(m, bc, NULL, iid, (void **)&u);
    when = "";
    put("  BindToStorage %08lX %s", hr,
        u == (IUnknown *)1 ? "untouched" : u ? "object" : "null");
    if (SUCCEEDED(hr) && u && u != (IUnknown *)1) {
        if (!keep && IsEqualGUID(iid, &IID_IStream)) {
            BSC none;
            new_bsc(&none, 'n', 0);
            log_stat((IStream *)u);
            read_all(&none, (IStream *)u);
        }
        IUnknown_Release(u);
    }
    left = IMoniker_Release(m);
    left = left * 100 + IBindCtx_Release(bc);
    put("  released, moniker and context left: %ld", left);
    if (b) {
        pump(b, 4000);
        put("  after: %s, references %ld", b->stopped ? "stopped" : "not stopped", b->refs);
        if (b->kept) {
            read_all(b, b->kept);
            IStream_Release(b->kept);
        }
        if (b->binding)
            IBinding_Release(b->binding);
    } else
        pump(NULL, 300);
}

static void sizes(void)
{
    static const DWORD n[] = {0, 1, 100, 1000, 2048, 4096, 8191, 8192, 8193, 16384, 20000, 65536,
                              70000, 300000};
    unsigned i;
    for (i = 0; i < sizeof n / sizeof *n; i++) {
        BSC b;
        char title[80];
        make("C:\\PRB\\U\\size.txt", "some text", n[i]);
        sprintf(title, "%lu bytes, asynchronous", n[i]);
        new_bsc(&b, 'b', BINDF_ASYNCHRONOUS | BINDF_ASYNCSTORAGE);
        open_url(title, L"C:\\PRB\\U\\size.txt", &IID_IStream, &b, 1);
    }
}

static void methods(void)
{
    IMoniker *m, *same, *upper, *other, *p;
    IBindCtx *bc;
    CLSID clsid;
    DWORD d = 77;
    ULARGE_INTEGER size;
    FILETIME ft;
    IEnumMoniker *e;
    IStream *s;
    HRESULT hr;
    WCHAR *rest;
    ULONG eaten;
    DWORD file_hash;
    create(NULL, L"file:///C:/PRB/U/a.txt", &m);
    create(NULL, L"file:///C:/PRB/U/a.txt", &same);
    create(NULL, L"FILE:///c:/prb/u/A.TXT", &upper);
    create(NULL, L"http://localhost/a/b.htm", &other);
    CreateBindCtx(0, &bc);
    put("A URL moniker's methods");
    query_all("  the moniker", (IUnknown *)m);
    d = IMoniker_AddRef(m);
    put("  AddRef %lu", d);
    d = IMoniker_Release(m);
    put("  Release %lu", d);
    hr = IMoniker_GetClassID(m, &clsid);
    put("  GetClassID %08lX %s", hr, iid_name(&clsid));
    put("  IsDirty %08lX", IMoniker_IsDirty(m));
    size.QuadPart = 77;
    hr = IMoniker_GetSizeMax(m, &size);
    put("  GetSizeMax %08lX %lu", hr, size.LowPart);
    if (CreateStreamOnHGlobal(NULL, TRUE, &s) == S_OK) {
        BYTE bytes[300];
        ULONG n = 0, i;
        LARGE_INTEGER zero;
        IMoniker *back;
        hr = IMoniker_Save(m, s, TRUE);
        zero.QuadPart = 0;
        IStream_Seek(s, zero, STREAM_SEEK_SET, NULL);
        IStream_Read(s, bytes, sizeof bytes, &n);
        fprintf(out, "  Save %08lX, %lu bytes:", hr, n);
        for (i = 0; i < n; i++)
            fprintf(out, " %02X", bytes[i]);
        fputs("\r\n", out);
        IStream_Seek(s, zero, STREAM_SEEK_SET, NULL);
        create(NULL, L"http://localhost/", &back);
        hr = IMoniker_Load(back, s);
        put("  Load %08lX", hr);
        show_name("  after Load", back);
        IMoniker_Release(back);
        IStream_Release(s);
    }
    hr = IMoniker_IsSystemMoniker(m, &d);
    put("  IsSystemMoniker %08lX %lu", hr, d);
    d = 77;
    hr = IMoniker_Hash(m, &d);
    put("  Hash %08lX %08lX", hr, d);
    hr = IMoniker_Hash(upper, &d);
    put("  Hash in capitals %08lX %08lX", hr, d);
    hr = IMoniker_Hash(other, &d);
    put("  Hash of the http one %08lX %08lX", hr, d);
    {
        static const WCHAR *urls[] = {L"file:///C:/a", L"file:///C:/b", L"http://a/", L"x:a",
                                      L"x:b", L"x:ab"};
        unsigned i;
        for (i = 0; i < 6; i++) {
            hr = create(NULL, urls[i], &p);
            if (hr == S_OK) {
                d = 77;
                hr = IMoniker_Hash(p, &d);
                put("  Hash of %ls %08lX %08lX", urls[i], hr, d);
                IMoniker_Release(p);
            }
        }
    }
    if (CreateFileMoniker(L"C:\\PRB\\U\\a.txt", &p) == S_OK) {
        IMoniker_Hash(p, &file_hash);
        put("  IsEqual to a file moniker %08lX, the other way %08lX", IMoniker_IsEqual(m, p),
            IMoniker_IsEqual(p, m));
        IMoniker_Release(p);
    }
    put("  IsEqual same %08lX, itself %08lX, in capitals %08lX, http %08lX",
        IMoniker_IsEqual(m, same), IMoniker_IsEqual(m, m), IMoniker_IsEqual(m, upper),
        IMoniker_IsEqual(m, other));
    p = (IMoniker *)1;
    hr = IMoniker_Reduce(m, bc, MKRREDUCE_ALL, NULL, &p);
    put("  Reduce %08lX %s", hr, p == m ? "itself" : p == (IMoniker *)1 ? "untouched" : p ? "other" : "null");
    if (p && p != (IMoniker *)1)
        IMoniker_Release(p);
    e = (IEnumMoniker *)1;
    hr = IMoniker_Enum(m, TRUE, &e);
    put("  Enum %08lX %s", hr, e == (IEnumMoniker *)1 ? "untouched" : e ? "there" : "null");
    p = (IMoniker *)1;
    hr = IMoniker_Inverse(m, &p);
    put("  Inverse %08lX %s", hr, p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1)
        IMoniker_Release(p);
    p = (IMoniker *)1;
    hr = IMoniker_CommonPrefixWith(m, same, &p);
    put("  CommonPrefixWith %08lX %s", hr, p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1)
        IMoniker_Release(p);
    p = (IMoniker *)1;
    hr = IMoniker_RelativePathTo(m, other, &p);
    put("  RelativePathTo %08lX %s", hr, p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1)
        IMoniker_Release(p);
    p = (IMoniker *)1;
    hr = IMoniker_ComposeWith(m, same, TRUE, &p);
    put("  ComposeWith only if not generic %08lX %s", hr,
        p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1)
        IMoniker_Release(p);
    {
        static const WCHAR *const rights[] = {L"b.txt", L"..\\b.txt", L"http://localhost/", L"D:\\x"};
        unsigned i;
        for (i = 0; i < 4; i++) {
            IMoniker *right;
            create(NULL, rights[i], &right);
            p = (IMoniker *)1;
            hr = IMoniker_ComposeWith(m, right, i & 1, &p);
            put("  ComposeWith %ls %08lX %s", rights[i], hr,
                p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
            if (SUCCEEDED(hr) && p && p != (IMoniker *)1) {
                show_name("  composed", p);
                IMoniker_Release(p);
            }
            IMoniker_Release(right);
        }
        if (CreateFileMoniker(L"b.txt", &other) == S_OK) {
            p = (IMoniker *)1;
            hr = IMoniker_ComposeWith(m, other, TRUE, &p);
            put("  ComposeWith a file moniker, only if not generic %08lX %s", hr,
                p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
            IMoniker_Release(other);
        }
        create(NULL, L"http://localhost/a/b.htm", &other);
        p = (IMoniker *)1;
        hr = IMoniker_RelativePathTo(m, other, &p);
        if (hr == MK_S_HIM)
            put("  RelativePathTo gives %s", p == other ? "the other itself" : "another");
        p = (IMoniker *)1;
        hr = IMoniker_RelativePathTo(m, same, &p);
        put("  RelativePathTo the same %08lX %s", hr, p == same ? "the other itself" : "another");
        put("  ComposeWith null %08lX", IMoniker_ComposeWith(m, NULL, FALSE, &p));
    }
    p = (IMoniker *)1;
    hr = IMoniker_ComposeWith(m, same, FALSE, &p);
    put("  ComposeWith %08lX %s", hr, p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1) {
        show_name("  composed", p);
        IMoniker_Release(p);
    }
    put("  IsRunning %08lX, newly itself %08lX, no context %08lX",
        IMoniker_IsRunning(m, bc, NULL, NULL), IMoniker_IsRunning(m, bc, NULL, same),
        IMoniker_IsRunning(m, NULL, NULL, NULL));
    ft.dwLowDateTime = ft.dwHighDateTime = 0x55555555;
    hr = IMoniker_GetTimeOfLastChange(m, bc, NULL, &ft);
    put("  GetTimeOfLastChange %08lX %s", hr, ft.dwLowDateTime == 0x55555555 ? "untouched" : "set");
    p = (IMoniker *)1;
    eaten = 77;
    hr = IMoniker_ParseDisplayName(m, bc, NULL, L"b.txt", &eaten, &p);
    put("  ParseDisplayName %08lX eaten %lu %s", hr, eaten,
        p == (IMoniker *)1 ? "untouched" : p ? "there" : "null");
    if (SUCCEEDED(hr) && p && p != (IMoniker *)1) {
        show_name("  parsed", p);
        IMoniker_Release(p);
    }
    rest = (WCHAR *)1;
    hr = IMoniker_GetDisplayName(m, NULL, NULL, &rest);
    put("  GetDisplayName without a context %08lX \"%ls\"", hr,
        rest == (WCHAR *)1 ? L"(untouched)" : rest ? rest : L"(null)");
    put("  IsEqual null %08lX", IMoniker_IsEqual(m, NULL));
    IMoniker_Release(m);
    IMoniker_Release(same);
    IMoniker_Release(upper);
    IMoniker_Release(other);
    IBindCtx_Release(bc);
}

static void params(const char *what, IBindCtx *bc)
{
    static const WCHAR *keys[] = {L"_BSCB_Holder_", L"_EnumFORMATETC_", L"_bindctx_"};
    unsigned i;
    BIND_OPTS2 o;
    HRESULT hr;
    for (i = 0; i < 3; i++) {
        IUnknown *u = (IUnknown *)1;
        hr = IBindCtx_GetObjectParam(bc, (LPOLESTR)keys[i], &u);
        put("  %s parameter %ls %08lX %s", what, keys[i], hr, hr == S_OK && u ? "there" : "none");
        if (hr == S_OK && u) {
            query_all("    it", u);
            IUnknown_Release(u);
        }
    }
    memset(&o, 0, sizeof o);
    o.cbStruct = sizeof o;
    hr = IBindCtx_GetBindOptions(bc, (BIND_OPTS *)&o);
    put("  %s options %08lX size %lu flags %lX mode %lX deadline %lu", what, hr, o.cbStruct,
        o.grfFlags, o.grfMode, o.dwTickCountDeadline);
}

static void registering(void)
{
    BSC a, b;
    IBindCtx *bc;
    IBindStatusCallback *prev;
    HRESULT hr;
    new_bsc(&a, 'a', 0);
    new_bsc(&b, 'b', 0);
    put("RegisterBindStatusCallback");
    CreateBindCtx(0, &bc);
    put("  revoke before %08lX", unreg(bc, (IBindStatusCallback *)&a));
    prev = (IBindStatusCallback *)1;
    hr = reg(bc, (IBindStatusCallback *)&a, &prev, 0);
    put("  the first %08lX before it %s, references %ld", hr,
        prev == (IBindStatusCallback *)1 ? "untouched" : prev ? "something" : "null", a.refs);
    params("registered", bc);
    prev = (IBindStatusCallback *)1;
    hr = reg(bc, (IBindStatusCallback *)&a, &prev, 0);
    put("  the same again %08lX before it %s, references %ld", hr,
        prev == (IBindStatusCallback *)1 ? "untouched"
        : prev == (IBindStatusCallback *)&a ? "a" : prev ? "something" : "null", a.refs);
    if (prev == (IBindStatusCallback *)&a)
        IBindStatusCallback_Release(prev);
    prev = (IBindStatusCallback *)1;
    hr = reg(bc, (IBindStatusCallback *)&b, &prev, 0);
    put("  another %08lX before it %s, references %ld and %ld", hr,
        prev == (IBindStatusCallback *)1 ? "untouched"
        : prev == (IBindStatusCallback *)&a ? "a" : prev ? "something" : "null", a.refs, b.refs);
    if (hr == S_OK && prev && prev != (IBindStatusCallback *)1)
        IBindStatusCallback_Release(prev);
    put("  revoke a %08lX, references %ld and %ld", unreg(bc, (IBindStatusCallback *)&a), a.refs,
        b.refs);
    put("  revoke b %08lX, references %ld and %ld", unreg(bc, (IBindStatusCallback *)&b), a.refs,
        b.refs);
    params("revoked", bc);
    hr = reg(bc, (IBindStatusCallback *)&a, NULL, 0);
    put("  without a place for the one before %08lX, references %ld", hr, a.refs);
    hr = reg(bc, (IBindStatusCallback *)&b, NULL, 0);
    put("  another without one %08lX, references %ld and %ld", hr, a.refs, b.refs);
    hr = reg(bc, (IBindStatusCallback *)&b, NULL, 5);
    put("  reserved 5 %08lX, references %ld and %ld", hr, a.refs, b.refs);
    put("  no callback %08lX", reg(bc, NULL, NULL, 0));
    put("  no context %08lX", reg(NULL, (IBindStatusCallback *)&b, NULL, 0));
    put("  revoke no callback %08lX", unreg(bc, NULL));
    put("  revoke no context %08lX", unreg(NULL, (IBindStatusCallback *)&b));
    put("  the context's last Release %lu, references %ld and %ld", IBindCtx_Release(bc), a.refs,
        b.refs);

    put("CreateAsyncBindCtx");
    new_bsc(&a, 'a', 0);
    bc = (IBindCtx *)1;
    hr = async(0, (IBindStatusCallback *)&a, NULL, &bc);
    put("  with a callback %08lX %s, references %ld", hr, bc ? "context" : "null", a.refs);
    if (hr == S_OK) {
        query_all("  the context", (IUnknown *)bc);
        params("async", bc);
        put("  Release %lu, references %ld", IBindCtx_Release(bc), a.refs);
    }
    bc = (IBindCtx *)1;
    hr = async(0, NULL, NULL, &bc);
    put("  without one %08lX %s", hr, bc == (IBindCtx *)1 ? "untouched" : bc ? "context" : "null");
    if (hr == S_OK && bc)
        IBindCtx_Release(bc);
    bc = (IBindCtx *)1;
    hr = async(7, (IBindStatusCallback *)&a, NULL, &bc);
    put("  reserved 7 %08lX %s, references %ld", hr,
        bc == (IBindCtx *)1 ? "untouched" : bc ? "context" : "null", a.refs);
    if (hr == S_OK && bc)
        IBindCtx_Release(bc);
    hr = async(0, (IBindStatusCallback *)&a, NULL, NULL);
    put("  nowhere to put it %08lX, references %ld", hr, a.refs);
    put("CreateAsyncBindCtxEx");
    bc = (IBindCtx *)1;
    hr = async_ex(NULL, 0, (IBindStatusCallback *)&a, NULL, &bc, 0);
    put("  no context %08lX %s, references %ld", hr,
        bc == (IBindCtx *)1 ? "untouched" : bc ? "context" : "null", a.refs);
    if (hr == S_OK && bc) {
        params("ex", bc);
        IBindCtx_Release(bc);
        put("  released, references %ld", a.refs);
    }
}

static DWORD WINAPI watchdog(void *p)
{
    Sleep((DWORD)p);
    put("(time is up)");
    put("done");
    ExitProcess(3);
    return 0;
}

static LONG WINAPI fault(EXCEPTION_POINTERS *p)
{
    char at[MAX_PATH] = "";
    MEMORY_BASIC_INFORMATION m;
    if (VirtualQuery(p->ExceptionRecord->ExceptionAddress, &m, sizeof m))
        GetModuleFileNameA(m.AllocationBase, at, sizeof at);
    put("  exception %08lX in %s", p->ExceptionRecord->ExceptionCode, at);
    ExitProcess(1);
    return 0;
}

static void child(const char *args)
{
    STARTUPINFOA si = {sizeof si};
    PROCESS_INFORMATION pi;
    char line[MAX_PATH];
    GetModuleFileNameA(NULL, line, sizeof line);
    lstrcatA(line, " ");
    lstrcatA(line, args);
    fclose(out);
    if (CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, 120000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    out = fopen("C:\\PRB\\URLMK.TXT", "ab");
}

/* A call with a null argument, in this process. */
static void null_call(int which)
{
    IMoniker *m = (IMoniker *)1;
    HRESULT hr = 1;
    switch (which) {
    case 0:
        put("CreateURLMoniker without a URL");
        hr = create(NULL, NULL, &m);
        break;
    case 1:
        put("CreateURLMoniker without a place");
        hr = create(NULL, L"file:///C:/a", NULL);
        break;
    case 2:
        put("BindToStorage without a context");
        create(NULL, L"C:\\PRB\\U\\a.txt", &m);
        {
            IStream *s = (IStream *)1;
            hr = IMoniker_BindToStorage(m, NULL, NULL, &IID_IStream, (void **)&s);
            put("  %s", s == (IStream *)1 ? "untouched" : s ? "stream" : "null");
        }
        break;
    case 3:
        put("BindToStorage without a place");
        create(NULL, L"C:\\PRB\\U\\a.txt", &m);
        {
            IBindCtx *bc;
            CreateBindCtx(0, &bc);
            hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, NULL);
        }
        break;
    case 4:
        put("GetDisplayName without a place");
        create(NULL, L"C:\\PRB\\U\\a.txt", &m);
        hr = IMoniker_GetDisplayName(m, NULL, NULL, NULL);
        break;
    case 5: {
        BSC b;
        put("An address on a machine that doesn't answer");
        new_bsc(&b, 'b', BINDF_ASYNCHRONOUS | BINDF_ASYNCSTORAGE);
        CreateThread(NULL, 0, watchdog, (void *)30000, 0, (DWORD *)&hr);
        open_url("  http://127.0.0.1:81/a.txt", L"http://127.0.0.1:81/a.txt", &IID_IStream, &b, 1);
        return;
    }
    }
    put("  %08lX", hr);
}

/* What HlinkSimpleNavigateToMoniker asks of the object it is given. */
typedef struct {
    IUnknownVtbl *v;
} ASKED;
static HRESULT WINAPI u_qi(IUnknown *u, REFIID iid, void **p)
{
    put("  the object: QueryInterface %s", iid_name(iid));
    *p = NULL;
    if (IsEqualGUID(iid, &IID_IUnknown)) {
        *p = u;
        return S_OK;
    }
    return E_NOINTERFACE;
}
static ULONG WINAPI u_ref(IUnknown *u)
{
    return 2;
}
static IUnknownVtbl u_vtbl = {u_qi, u_ref, u_ref};

static BOOL CALLBACK see(HWND w, LPARAM all)
{
    char cls[80], title[200];
    if (IsWindowVisible(w)) {
        GetClassNameA(w, cls, sizeof cls);
        GetWindowTextA(w, title, sizeof title);
        put("  a window: %s \"%s\"", cls, title);
    }
    return TRUE;
}

static void navigating(void)
{
    ASKED u = {&u_vtbl};
    IMoniker *m;
    HRESULT hr;
    int i;
    put("HlinkSimpleNavigateToMoniker");
    CreateThread(NULL, 0, watchdog, (void *)60000, 0, (DWORD *)&i);
    put("  no moniker %08lX", navigate(NULL, NULL, NULL, NULL, NULL, NULL, 0, 0));
    put("  windows before");
    EnumWindows(see, 0);
    create(NULL, L"C:\\PRB\\U\\page.htm", &m);
    hr = navigate(m, NULL, NULL, (IUnknown *)&u, NULL, NULL, 0, 0);
    put("  a page %08lX", hr);
    for (i = 0; i < 20; i++)
        pump(NULL, 1000);
    put("  windows after");
    EnumWindows(see, 0);
    IMoniker_Release(m);
}

/* The MIME type OnProgress and the format name for a file's name and its
 * first bytes. */
static void mime(void)
{
    static const struct {
        const char *name, *bytes;
        int n, rest; /* the bytes after them: 0 text, 1 binary, 2 none */
    } f[] = {
        {"a.txt", "text", 4, 0}, {"a.txt", "\0\1\2\3", 4, 1}, {"a.txt", "<html>", 6, 0},
        {"a.txt", "GIF89a", 6, 1}, {"a.htm", "text", 4, 0}, {"a.htm", "\0\1\2\3", 4, 1},
        {"a.html", "<html>", 6, 0}, {"a.swf", "FWS\4", 4, 1}, {"a.swf", "CWS\6", 4, 1},
        {"a.swf", "GIF89a", 6, 1}, {"a.swf", "<html>", 6, 0}, {"a.swf", "", 0, 2},
        {"a.gif", "GIF87a", 6, 1}, {"a.gif", "text", 4, 0}, {"a.gif", "\0\1\2\3", 4, 1},
        {"a.jpg", "\xFF\xD8\xFF\xE0", 4, 1}, {"a.jpg", "\0\1\2\3", 4, 1},
        {"a.png", "\x89PNG\r\n\x1A\n", 8, 1}, {"a.bmp", "BM", 2, 1}, {"a.wav", "RIFF\x40\0\0\0WAVE", 12, 1},
        {"a.avi", "RIFF\x40\0\0\0AVI ", 12, 1}, {"a.mid", "MThd", 4, 1}, {"a.exe", "MZ", 2, 1},
        {"a.zip", "PK\3\4", 4, 1}, {"a.pdf", "%PDF", 4, 1}, {"a.css", "text", 4, 0},
        {"a.xml", "<?xml", 5, 0}, {"a.js", "text", 4, 0}, {"a.qqq", "text", 4, 0},
        {"a.qqq", "\0\1\2\3", 4, 1}, {"a.qqq", "", 0, 2}, {"a", "text", 4, 0},
        {"a", "\0\1\2\3", 4, 1}, {"a", "", 0, 2}, {"a", "GIF87a", 6, 1}, {"a", "GIF89a", 6, 0},
        {"a", "\xFF\xD8\xFF\xE0", 4, 1}, {"a", "\xFF\xD8", 2, 1}, {"a", "\x89PNG\r\n\x1A\n", 8, 1},
        {"a", "BM", 2, 1}, {"a", "BM", 2, 0}, {"a", "RIFF\x40\0\0\0WAVE", 12, 1},
        {"a", "RIFF\x40\0\0\0AVI ", 12, 1}, {"a", ".snd", 4, 1}, {"a", "MThd", 4, 1},
        {"a", "FORM", 4, 1}, {"a", "MZ", 2, 1}, {"a", "PK\3\4", 4, 1}, {"a", "%PDF", 4, 1},
        {"a", "%!", 2, 0}, {"a", "{\\rtf", 5, 0}, {"a", "II*\0", 4, 1}, {"a", "MM\0*", 4, 1},
        {"a", "\x1F\x8B", 2, 1}, {"a", "\x1F\x9D", 2, 1}, {"a", "FWS\4", 4, 1}, {"a", "\0\0\1\xB3", 4, 1},
        {"a", "\xD7\xCD\xC6\x9A", 4, 1}, {"a", "\0\0\1\0", 4, 1}, {"a", "#define", 7, 0},
        {"a", "<html>", 6, 0}, {"a", "<HTML>", 6, 0}, {"a", "  <html>", 8, 0}, {"a", "text <html>", 11, 0},
        {"a", "<body>", 6, 0}, {"a", "<head>", 6, 0}, {"a", "<title>", 7, 0}, {"a", "<b>", 3, 0},
        {"a", "<script>", 8, 0}, {"a", "<!-- -->", 8, 0}, {"a", "<table>", 7, 0}, {"a", "<a href=x>", 10, 0},
        {"a", "<p>", 3, 0}, {"a", "<img src=x>", 11, 0}, {"a", "<?xml", 5, 0}, {"a", "<html", 5, 0},
        {"a", "<?xml version=\"1.0\"?><a/>", 25, 0}, {"a", "<!DOCTYPE HTML>", 15, 0},
        {"a", "\1text", 5, 0}, {"a", "\xE4\xF6", 2, 0}, {"a", "text\0", 5, 0}, {"a", "\x1Btext", 5, 0},
        {"a", "\1\2\3\4\xFF", 5, 2}, {"a", "ab\1", 3, 2}, {"a", "a\1", 2, 2}, {"a", "a\1\2", 3, 2},
        {"a", "<font>", 0, 0},
        {"a", "<div>", 0, 0},
        {"a", "<h1>", 0, 0},
        {"a", "<h2>", 0, 0},
        {"a", "<form>", 0, 0},
        {"a", "<pre>", 0, 0},
        {"a", "<ul>", 0, 0},
        {"a", "<li>", 0, 0},
        {"a", "<meta ", 0, 0},
        {"a", "<link ", 0, 0},
        {"a", "<style>", 0, 0},
        {"a", "<center>", 0, 0},
        {"a", "<br>", 0, 0},
        {"a", "<hr>", 0, 0},
        {"a", "<frameset>", 0, 0},
        {"a", "<plaintext>", 0, 0},
        {"a", "<object>", 0, 0},
        {"a", "<applet>", 0, 0},
        {"a", "<xmp>", 0, 0},
        {"a", "<listing>", 0, 0},
        {"a", "<isindex>", 0, 0},
        {"a", "<base ", 0, 0},
        {"a", "<bgsound ", 0, 0},
        {"a", "<marquee>", 0, 0},
        {"a", "<span>", 0, 0},
        {"a", "<td>", 0, 0},
        {"a", "<tr>", 0, 0},
        {"a", "<a>", 0, 0},
        {"a", "<a name=x>", 0, 0},
        {"a", "<img>", 0, 0},
        {"a", "<bodyx>", 0, 0},
        {"a", "<headx>", 0, 0},
        {"a", "<html xmlns>", 0, 0},
        {"a", "</html>", 0, 0},
        {"a", "<i>", 0, 0},
        {"a", "<u>", 0, 0},
        {"a", "<input>", 0, 0},
        {"a", "<nobr>", 0, 0},
        {"a", "<map>", 0, 0},
        {"a", "<dl>", 0, 0},
        {"a", "<noscript>", 0, 0},
        {"a", "<frame>", 0, 0},
        {"a", "<iframe>", 0, 0},
        {"a", "<channel>", 0, 0},
        {"a", "<?xml ", 0, 0},
        {"a", "<?xml ?>", 0, 0},
        {"a", " <?xml version=\"1.0\"?>", 0, 0},
        {"a", "<?XML version", 0, 0},
        {"a", "<?xml version", 0, 0},
        {"a", "<!DOCTYPE html PUBLIC>", 0, 0},
        {"a", "<!DOCTYPE", 0, 0},
        {"a", "GIF8", 0, 0},
        {"a", "\x89PNG", 0, 0},
        {"a", "FFD8", 0, 0},
        {"a", "RIFF", 0, 0},
        {"a", "RIFFxxxxRMID", 0, 0},
        {"a", "begin 6", 0, 0},
        {"a", "(This file must be converted with BinHex", 0, 0},
        {"a", "RIFF    WAVE", 0, 0},
        {"a", "II\x2A", 0, 0},
        {"a", "%PDF-", 0, 0},
        {"a", "%!PS", 0, 0},
        {"a", "<html", 0, 0},
        {"a", "\xCA\xFE\xBA\xBE", 0, 0},
        {"a", "FORMxxxxAIFF", 0, 0},
        {"a", "FORMxxxxAIFC", 0, 0},
        {"a", "{\\rtf1", 0, 0},
        {"a", "a\x01\x01", 3, 2}, {"a", "zy\x01\x01", 4, 2}, {"a", "\x01", 1, 2},
        {"a", "a\x07\x07", 3, 2}, {"a", "zy\x07\x07", 4, 2}, {"a", "\x07", 1, 2},
        {"a", "a\x08\x08", 3, 2}, {"a", "zy\x08\x08", 4, 2}, {"a", "\x08", 1, 2},
        {"a", "a\x09\x09", 3, 2}, {"a", "zy\x09\x09", 4, 2}, {"a", "\x09", 1, 2},
        {"a", "a\x0A\x0A", 3, 2}, {"a", "zy\x0A\x0A", 4, 2}, {"a", "\x0A", 1, 2},
        {"a", "a\x0B\x0B", 3, 2}, {"a", "zy\x0B\x0B", 4, 2}, {"a", "\x0B", 1, 2},
        {"a", "a\x0C\x0C", 3, 2}, {"a", "zy\x0C\x0C", 4, 2}, {"a", "\x0C", 1, 2},
        {"a", "a\x0D\x0D", 3, 2}, {"a", "zy\x0D\x0D", 4, 2}, {"a", "\x0D", 1, 2},
        {"a", "a\x1A\x1A", 3, 2}, {"a", "zy\x1A\x1A", 4, 2}, {"a", "\x1A", 1, 2},
        {"a", "a\x1B\x1B", 3, 2}, {"a", "zy\x1B\x1B", 4, 2}, {"a", "\x1B", 1, 2},
        {"a", "a\x1F\x1F", 3, 2}, {"a", "zy\x1F\x1F", 4, 2}, {"a", "\x1F", 1, 2},
        {"a", "a\x7F\x7F", 3, 2}, {"a", "zy\x7F\x7F", 4, 2}, {"a", "\x7F", 1, 2},
        {"a", "a\x80\x80", 3, 2}, {"a", "zy\x80\x80", 4, 2}, {"a", "\x80", 1, 2},
        {"a", "a\x9F\x9F", 3, 2}, {"a", "zy\x9F\x9F", 4, 2}, {"a", "\x9F", 1, 2},
        {"a", "a\xA0\xA0", 3, 2}, {"a", "zy\xA0\xA0", 4, 2}, {"a", "\xA0", 1, 2},
        {"a", "a\xE4\xE4", 3, 2}, {"a", "zy\xE4\xE4", 4, 2}, {"a", "\xE4", 1, 2},
        {"a", "a\xFF\xFF", 3, 2}, {"a", "zy\xFF\xFF", 4, 2}, {"a", "\xFF", 1, 2},
        {"a", "xxx\1 ", 5, 2},
        {"a", "xxxxxxxxxxxxxxx\1 ", 17, 2},
        {"a", "xxxxxxxxxxxxxxxx\1 ", 18, 2},
        {"a", "xxxxxxxxxxxxxxxxx\1 ", 19, 2},
        {"a", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\1\1 ", 34, 2},
        {"a", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\1\1 ", 35, 2},
        {"a", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\1\1 ", 36, 2},
        {"a", "xxxxxxxxxxxxxxx\xFF\1 ", 18, 2},
        {"a", "text <?xml ", 0, 0},
        {"a", "text <channel>", 0, 0},
        {"a", "<?xml ?><html>", 0, 0},
        {"a", "<html><?xml ", 0, 0},
        {"a", "GIF89a<html>", 0, 0},
        {"a", "<channel><html>", 0, 0},
        {"a", "<html><channel>", 0, 0},
        {"a", "{\\rtf<html>", 0, 0},
        {"a", "%!<html>", 0, 0},
        {"a", "begin 6<html>", 0, 0},
        {"a", "text begin 6", 0, 0},
        {"a", "text %!", 0, 0},
        {"a", "\1\2<html>", 0, 0},
        {"a", "<?xml\t", 0, 0},
        {"a", "<?xml?>", 0, 0},
        {"a", "BM\x76\x01\0\0\1\0\0\0\x76\0\0\0\x28\0\0\0", 18, 1}, {"a", "BM\0\0\0\0\0\0\0\0\x76\0\0\0\x28\0\0\0", 18, 1},
        {"a", "BM\x76\x01\0\0\0\0\0\0\x76\0\0\0\x29\0\0\0", 18, 1}, {"a", "BM\x76\x01\0\0\0\0\0\0\x76\0\0\0", 14, 2},
        {"a", "\0\0\1\xBA", 4, 1}, {"a", "BM\x76\x01\0\0\0\0\0\0\x76\0\0\0\x28\0\0\0", 18, 1},
        {"a.bmp", "BM\x76\x01\0\0\0\0\0\0\x76\0\0\0\x28\0\0\0", 18, 1},
        {"a", "<html>", -240, 0}, {"a", "<html>", -250, 0}, {"a", "<html>", -251, 0}, {"a", "<html>", -260, 0},
        {"a.qq1", "text", 4, 0}, {"a.qq1", "<html>", 6, 0}, {"a.qq1", "\0\1\2\3", 4, 1}, {"a.qq1", "GIF89a", 6, 1},
        {"a.qq2", "text", 4, 0}, {"a.qq2", "\0\1\2\3", 4, 1}, {"a.QQ2", "GIF89a", 6, 1}, {"a.b.qq2", "text", 4, 0},
    };
    unsigned i;
    int k;
    /* .qq1 has a key without a Content Type, .qq2 one with it. */
    HKEY key;
    put("The MIME type");
    RegCreateKeyA(HKEY_CLASSES_ROOT, ".qq1", &key);
    RegSetValueExA(key, NULL, 0, REG_SZ, (const BYTE *)"txtfile", 8);
    RegCloseKey(key);
    RegCreateKeyA(HKEY_CLASSES_ROOT, ".qq2", &key);
    RegSetValueExA(key, "Content Type", 0, REG_SZ, (const BYTE *)"probe/made-up", 14);
    RegCloseKey(key);
    for (i = 0; i < sizeof f / sizeof *f; i++) {
        char path[80], title[200];
        WCHAR wide[80];
        BYTE bytes[400];
        /* Of no given length: a string. Below 0: the bytes come that far in. */
        int given = f[i].n > 0 || f[i].rest == 2 ? f[i].n : (int)strlen(f[i].bytes);
        int at = f[i].n < 0 ? -f[i].n : 0;
        DWORD n, size = at + given;
        HANDLE h;
        BSC b;
        wsprintfA(path, "C:\\PRB\\U\\mime%s", f[i].name + 1);
        MultiByteToWideChar(CP_ACP, 0, path, -1, wide, 80);
        memset(bytes, 'x', at);
        memcpy(bytes + at, f[i].bytes, given);
        if (f[i].rest != 2)
            for (; size < sizeof bytes; size++)
                bytes[size] = f[i].rest ? (BYTE)(size * 37) : "some text\n"[size % 10];
        h = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
        WriteFile(h, bytes, size, &n, NULL);
        CloseHandle(h);
        sprintf(title, "  %s", path + 9);
        if (at)
            sprintf(title + strlen(title), " %d in:", at);
        for (k = 0; k < given; k++)
            sprintf(title + strlen(title), " %02X", (BYTE)f[i].bytes[k]);
        strcat(title, f[i].rest == 0 ? " then text" : f[i].rest == 1 ? " then bytes" : " alone");
        new_bsc(&b, 'b', 3);
        b.quiet = title;
        {
            IMoniker *m;
            IBindCtx *bc;
            IUnknown *u = NULL;
            create(NULL, wide, &m);
            CreateBindCtx(0, &bc);
            reg(bc, (IBindStatusCallback *)&b, NULL, 0);
            IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&u);
            if (u)
                IUnknown_Release(u);
            IMoniker_Release(m);
            IBindCtx_Release(bc);
        }
        DeleteFileA(path);
    }
}

/* BindToObject, and a stream that outlives the binding. */
static void objects(void)
{
    static const WCHAR *const urls[] = {L"C:\\PRB\\U\\a.txt", L"C:\\PRB\\U\\missing.txt",
                                        L"C:\\PRB\\U\\m.bin"};
    unsigned i, k;
    for (i = 0; i < 3; i++)
        for (k = 0; k < 2; k++) {
            IMoniker *m;
            IBindCtx *bc;
            IUnknown *u = (IUnknown *)1;
            BSC b;
            HRESULT hr;
            put("BindToObject, %ls, %s", urls[i], k ? "asynchronous" : "no callback");
            create(NULL, urls[i], &m);
            CreateBindCtx(0, &bc);
            new_bsc(&b, 'b', 3);
            if (k)
                reg(bc, (IBindStatusCallback *)&b, NULL, 0);
            when = "binding";
            hr = IMoniker_BindToObject(m, bc, NULL, &IID_IUnknown, (void **)&u);
            when = "";
            put("  BindToObject %08lX %s", hr,
                u == (IUnknown *)1 ? "untouched" : u ? "object" : "null");
            if (SUCCEEDED(hr) && u && u != (IUnknown *)1)
                IUnknown_Release(u);
            pump(&b, k ? 3000 : 200);
            IMoniker_Release(m);
            IBindCtx_Release(bc);
        }
}

/* References, and the file while the stream is there. */
static void holding(void)
{
    static const WCHAR *const exes[] = {L"C:\\PRB\\U\\a.txt"};
    IMoniker *m, *file;
    IBindCtx *bc;
    IStream *s = NULL;
    HANDLE h;
    BSC b;
    ULONG n;
    HRESULT hr;
    new_bsc(&b, 'b', 3);
    b.reads = 1;
    b.refs_of = 1;
    create(NULL, exes[0], &m);
    CreateBindCtx(0, &bc);
    reg(bc, (IBindStatusCallback *)&b, NULL, 0);
    hr = IMoniker_BindToStorage(m, bc, NULL, &IID_IStream, (void **)&s);
    put("The stream and its file: BindToStorage %08lX", hr);
    h = CreateFileA("C:\\PRB\\U\\a.txt", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    put("  opened to write, not shared: %s, error %lu", h == INVALID_HANDLE_VALUE ? "no" : "yes",
        h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
    h = CreateFileA("C:\\PRB\\U\\a.txt", GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    put("  opened to write, shared: %s, error %lu", h == INVALID_HANDLE_VALUE ? "no" : "yes",
        h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
    n = IStream_AddRef(s);
    put("  the stream's AddRef %lu", n);
    n = IStream_Release(s);
    put("  its Release %lu", n);
    n = IStream_Release(s);
    put("  the last %lu", n);
    h = CreateFileA("C:\\PRB\\U\\a.txt", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    put("  then opened to write, not shared: %s, error %lu",
        h == INVALID_HANDLE_VALUE ? "no" : "yes", h == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
    IBindCtx_Release(bc);
    IMoniker_Release(m);
    CreateFileMoniker(L"C:\\PRB\\U\\page.htm", &file);
    hr = create(file, L"a.txt", &m);
    put("A file moniker as the base: %08lX", hr);
    if (hr == S_OK)
        show_name("  a.txt", m);
}

static void section(int which)
{
    BSC b, c;
    unsigned i;
    switch (which) {
    case 0:
    put("CreateURLMoniker and the display name");
    {
        static const WCHAR *const urls[] = {
            L"file:///C:/PRB/U/a.txt", L"file://C:/PRB/U/a.txt", L"file://C:\\PRB\\U\\a.txt",
            L"file:C:\\PRB\\U\\a.txt", L"C:\\PRB\\U\\a.txt", L"C:/PRB/U/a.txt", L"c:a.txt",
            L"\\PRB\\U\\a.txt", L"a.txt", L"U\\a.txt", L".\\a.txt", L"", L"   C:\\PRB\\U\\a.txt  ",
            L"C:\\PRB\\U\\My folder\\b c.txt", L"file:///C:/PRB/U/My%20folder/b%20c.txt",
            L"C:\\PRB\\U\\100%.txt", L"C:\\PRB\\U\\a#b.txt", L"C:\\PRB\\U\\..\\U\\a.txt",
            L"C:\\PRB\\.\\U\\a.txt", L"file:///C|/PRB/U/a.txt", L"file://server/share/a.txt",
            L"\\\\server\\share\\a.txt", L"http://Example.COM", L"http://example.com/a/../b c.htm",
            L"HTTP://example.com/a?b=c d#e", L"www.example.com", L"mailto:someone", L"x:y",
            L"about:blank", L"javascript:1", L"nowhere://a/b", L"file:", L"://"};
        for (i = 0; i < sizeof urls / sizeof *urls; i++)
            made(NULL, urls[i]);
    }
        break;
    case 1:
    {
        for (i = 0; i < 6; i++) {
            static const WCHAR *const bases[] = {
                L"file:///C:/PRB/U/page.htm", L"C:\\PRB\\U\\page.htm", L"C:\\PRB\\U\\",
                L"http://example.com/d/e.htm", L"C:\\PRB\\U", L"D:\\"};
            made(bases[i], L"a.txt");
            made(bases[i], L"..\\a.txt");
            made(bases[i], L"../../../a.txt");
            made(bases[i], L"\\a.txt");
            made(bases[i], L"/a/b c.txt");
            made(bases[i], L"#part");
            made(bases[i], L"?q");
            made(bases[i], L"");
            made(bases[i], L"C:\\x.txt");
            made(bases[i], L"http://other.com/x");
        }
    }
        break;
    case 2:
    methods();
        break;
    case 3:
    registering();
        break;
    case 4:
    sizes();

        break;
    case 5:
    {
        static const DWORD flags[] = {0, 1, 2, 0x83, 0x80, 0x81, 0x23, 0x13, 0x43, 0x200};
        for (i = 0; i < sizeof flags / sizeof *flags; i++) {
            char title[80];
            sprintf(title, "20000 bytes, flags %lX", flags[i]);
            new_bsc(&b, 'b', flags[i]);
            open_url(title, L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 0);
        }
    }
        break;
    case 6:
    {
        static const WCHAR *const urls[] = {
            L"C:\\PRB\\U\\m.swf", L"C:\\PRB\\U\\page.htm", L"C:\\PRB\\U\\m.bin",
            L"C:\\PRB\\U\\noext", L"C:\\PRB\\U\\empty", L"C:\\PRB\\U\\d.dat", L"C:\\PRB\\U\\My folder\\b c.txt",
            L"file:///C:/PRB/U/My%20folder/b%20c.txt", L"file://C:\\PRB\\U\\m.swf",
            L"C:\\PRB\\U\\m.swf?a=b", L"C:\\PRB\\U\\m.swf#part", L"C:\\PRB\\U\\missing.txt",
            L"C:\\PRB\\NOWHERE\\missing.txt", L"Q:\\missing.txt", L"C:\\PRB\\U", L"C:\\PRB\\U\\",
            L"a.txt", L"U\\a.txt", L"nowhere://a/b", L"x:y", L"about:blank", L"mailto:someone"};
        SetCurrentDirectoryA("C:\\PRB");
        for (i = 0; i < sizeof urls / sizeof *urls; i++) {
            char title[120];
            sprintf(title, "%ls, asynchronous", urls[i]);
            new_bsc(&b, 'b', BINDF_ASYNCHRONOUS | BINDF_ASYNCSTORAGE);
            open_url(title, urls[i], &IID_IStream, &b, 1);
        }
    }
        break;
    case 7:
    new_bsc(&b, 'b', 0);
    open_url("A missing file, synchronous", L"C:\\PRB\\U\\missing.txt", &IID_IStream, &b, 0);
    open_url("No callback", L"C:\\PRB\\U\\a.txt", &IID_IStream, NULL, 0);
    open_url("No callback, a missing file", L"C:\\PRB\\U\\missing.txt", &IID_IStream, NULL, 0);
    open_url("No callback, ISequentialStream", L"C:\\PRB\\U\\a.txt", &IID_ISequentialStream, NULL, 0);
    open_url("No callback, IUnknown", L"C:\\PRB\\U\\a.txt", &IID_IUnknown, NULL, 0);
    open_url("No callback, IStorage", L"C:\\PRB\\U\\a.txt", &IID_IStorage, NULL, 0);
    open_url("No callback, IMoniker", L"C:\\PRB\\U\\a.txt", &IID_IMoniker, NULL, 0);
    new_bsc(&b, 'b', 3);
    open_url("Asynchronous, IUnknown", L"C:\\PRB\\U\\a.txt", &IID_IUnknown, &b, 1);
    new_bsc(&b, 'b', 3);
    open_url("Asynchronous, ISequentialStream", L"C:\\PRB\\U\\a.txt", &IID_ISequentialStream, &b, 1);
    new_bsc(&b, 'b', 3);
    open_url("Asynchronous, IMoniker", L"C:\\PRB\\U\\a.txt", &IID_IMoniker, &b, 1);

        break;
    case 8:
    new_bsc(&b, 'b', 3);
    b.stats = 1;
    open_url("The binding's and the stream's methods", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    for (i = 1; i <= 3; i++) {
        static const char *const how[] = {"", "nothing", "1000 bytes at a time", "after the end"};
        char title[80];
        make("C:\\PRB\\U\\size.txt", "some text", 70000);
        sprintf(title, "70000 bytes, read %s", how[i]);
        new_bsc(&b, 'b', 3);
        b.reads = i;
        open_url(title, L"C:\\PRB\\U\\size.txt", &IID_IStream, &b, 1);
        sprintf(title, "70000 bytes, pulled, read %s", how[i]);
        new_bsc(&b, 'b', 0x83);
        b.reads = i;
        open_url(title, L"C:\\PRB\\U\\size.txt", &IID_IStream, &b, 1);
    }
        break;
    case 9:
    new_bsc(&b, 'b', 3);
    b.start = E_FAIL;
    open_url("OnStartBinding gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.start = E_NOTIMPL;
    open_url("OnStartBinding gives E_NOTIMPL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    for (i = 0; i < 5; i++) {
        static const HRESULT codes[] = {S_FALSE, E_ABORT, E_OUTOFMEMORY, E_INVALIDARG, 0x80041234};
        char title[80];
        sprintf(title, "OnStartBinding gives %08lX", codes[i]);
        new_bsc(&b, 'b', 3);
        b.start = codes[i];
        open_url(title, L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    }
    new_bsc(&b, 'b', 3);
    b.info = S_FALSE;
    open_url("GetBindInfo gives S_FALSE", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.info = E_FAIL;
    open_url("GetBindInfo gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.info = E_NOTIMPL;
    open_url("GetBindInfo gives E_NOTIMPL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.progress = E_FAIL;
    open_url("OnProgress gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.progress = E_ABORT;
    open_url("OnProgress gives E_ABORT", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.data = E_FAIL;
    open_url("OnDataAvailable gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.data = E_ABORT;
    open_url("OnDataAvailable gives E_ABORT", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    new_bsc(&b, 'b', 3);
    b.stop = E_FAIL;
    open_url("OnStopBinding gives E_FAIL", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
        break;
    case 10:
    for (i = 1; i <= 2; i++) {
        new_bsc(&b, 'b', 3);
        b.abort_at = i;
        open_url(i == 1 ? "Abort in OnStartBinding" : "Abort in OnDataAvailable",
             L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
        new_bsc(&b, 'b', 0);
        b.abort_at = i;
        open_url(i == 1 ? "Abort in OnStartBinding, synchronous" : "Abort in OnDataAvailable, synchronous",
             L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
    }

        break;
    case 11:
    put("Two at once, and an abort before the messages");
    {
        IMoniker *m, *n;
        IBindCtx *x, *y;
        IUnknown *u = NULL, *v = NULL;
        HRESULT hr;
        new_bsc(&b, 'b', 3);
        new_bsc(&c, 'c', 3);
        create(NULL, L"C:\\PRB\\U\\a.txt", &m);
        create(NULL, L"C:\\PRB\\U\\m.swf", &n);
        CreateBindCtx(0, &x);
        CreateBindCtx(0, &y);
        reg(x, (IBindStatusCallback *)&b, NULL, 0);
        reg(y, (IBindStatusCallback *)&c, NULL, 0);
        when = "binding";
        hr = IMoniker_BindToStorage(m, x, NULL, &IID_IStream, (void **)&u);
        put("  b: BindToStorage %08lX", hr);
        hr = IMoniker_BindToStorage(n, y, NULL, &IID_IStream, (void **)&v);
        put("  c: BindToStorage %08lX", hr);
        pump(&b, 4000);
        pump(&c, 4000);
        b.stopped = c.stopped = 0;
        when = "binding";
        hr = IMoniker_BindToStorage(m, x, NULL, &IID_IStream, (void **)&u);
        put("  b again on the same context: BindToStorage %08lX", hr);
        when = "aborting";
        if (b.binding)
            put("  Abort %08lX", IBinding_Abort(b.binding));
        pump(&b, 2000);
        put("  after: references %ld and %ld", b.refs, c.refs);
        IMoniker_Release(m);
        IMoniker_Release(n);
        IBindCtx_Release(x);
        IBindCtx_Release(y);
        put("  the contexts released: references %ld and %ld", b.refs, c.refs);
    }
        break;
    case 12:
        mime();
        break;
    case 13:
        objects();
        break;
    case 15:
    {
        static const struct { const WCHAR *base, *url; } names[] = {
            {L"C:\\PRB\\U\\page.htm", L"b%20c.txt"}, {L"C:\\PRB\\U\\page.htm", L"a.txt#part"},
            {L"C:\\PRB\\U\\page.htm", L"a.txt?a=b"}, {L"C:\\PRB\\U\\page.htm", L"C:\\x%20y.txt"},
            {L"C:\\PRB\\U\\page.htm", L"c:x.txt"}, {L"C:\\PRB\\U\\page.htm", L"//server/x"},
            {L"C:\\PRB\\U\\page.htm", L"\\\\server\\share\\x"}, {L"C:\\PRB\\U\\page.htm", L"about:blank"},
            {L"C:\\PRB\\U\\page.htm", L"file:x.txt"}, {L"C:\\PRB\\U\\page.htm", L" a.txt "},
            {L"C:\\PRB\\U\\page.htm", L"."}, {L"C:\\PRB\\U\\page.htm", L".."},
            {L"C:\\PRB\\U\\page.htm?q#p", L"a.txt"}, {L"C:\\PRB\\U\\page.htm?q/r", L"a.txt"},
            {L"C:\\PRB\\a b\\page.htm", L"a.txt"}, {L"C:\\PRB\\100%25\\page.htm", L"a.txt"},
            {L"\\\\server\\share\\d\\x", L"\\a.txt"}, {L"\\\\server\\share\\d\\x", L"..\\..\\..\\a.txt"},
            {L"http://a.com/d/e?q#p", L"x"}, {L"http://a.com/d/e?q#p", L"#r"}, {L"http://a.com/d/e?q#p", L"?r"},
            {L"http://a.com/d/e?q#p", L""}, {L"http://a.com/d/e", L"b%20c"}, {L"http://a.com/d/e", L"//b.com/x"},
            {L"http://a.com", L"x"}, {L"http://a.com/d/e", L"x/./y/../z?a/../b"},
            {L"a/b.txt", L"c.txt"}, {L"about:blank", L"c.txt"}, {L"nowhere://a/b", L"c"}, {L"c:a.txt", L"b.txt"},
            {NULL, L"C:\\x%20y.txt"}, {NULL, L"file:///C:/x%23y%2Fz%zz.txt"}, {NULL, L"C:\\a\\b.txt#p"},
            {NULL, L"file:///C:/a/b.txt#p"}, {NULL, L"file:///C:/a/b.txt?q"}, {NULL, L"C:\\a\\b.txt?q"},
            {NULL, L"http://a.com/b%20c%zz"}, {NULL, L"http://User:Pw@A.com:80/B?c=D"}, {NULL, L"HTTPS://A.com"},
            {NULL, L"ftp://A.com/../x"}, {NULL, L"http:/a"}, {NULL, L"http:a"}, {NULL, L"http://"},
            {NULL, L"file://localhost/C:/a.txt"}, {NULL, L"file:////server/share/a"}, {NULL, L"C:"}, {NULL, L"C:\\"},
            {NULL, L"C:\\a\\.."}, {NULL, L"C:\\a\\."}, {NULL, L"C:\\..\\a"}, {NULL, L"C:\\a\\\\b"}, {NULL, L"C:\\a.\\b..c"},
            {NULL, L"\\\\server\\share\\..\\..\\a"}, {NULL, L" http://a.com/ "}, {NULL, L"/a/../b"}, {NULL, L"a\\..\\b"},
            {NULL, L"MAILTO:Me"}, {NULL, L"Nowhere://A/../b"}, {NULL, L"1:x"}, {NULL, L"ab"}, {NULL, L" "}};
        put("More names");
        for (i = 0; i < sizeof names / sizeof *names; i++)
            made(names[i].base, names[i].url);
        for (i = 0; i < 3; i++) {
            static const WCHAR *const urls[] = {L"C:\\PRB\\U\\missing.txt", L"about:blank", L"a.txt"};
            char title[100];
            sprintf(title, "No callback, %ls", urls[i]);
            open_url(title, urls[i], &IID_IStream, NULL, 1);
        }
        new_bsc(&b, 'b', 3);
        open_url("Asynchronous, IStorage", L"C:\\PRB\\U\\a.txt", &IID_IStorage, &b, 1);
        new_bsc(&b, 'b', 0);
        open_url("Synchronous, IUnknown", L"C:\\PRB\\U\\a.txt", &IID_IUnknown, &b, 1);
        new_bsc(&b, 'b', 0);
        open_url("Synchronous, IStorage", L"C:\\PRB\\U\\a.txt", &IID_IStorage, &b, 1);
        new_bsc(&b, 'b', 0);
        open_url("Synchronous, about:blank", L"about:blank", &IID_IStream, &b, 1);
        new_bsc(&b, 'b', 0);
        open_url("Synchronous, http", L"http://127.0.0.1:81/a.txt", &IID_IStream, &b, 1);
        open_url("No callback, http", L"http://127.0.0.1:81/a.txt", &IID_IStream, NULL, 1);
        holding();
    }
        break;
    case 14:
        new_bsc(&b, 'b', 3);
        b.abort_at = 3;
        open_url("Resume in OnDataAvailable", L"C:\\PRB\\U\\a.txt", &IID_IStream, &b, 1);
        break;
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char path[MAX_PATH];
    unsigned i;
    main_thread = GetCurrentThreadId();
    dll = LoadLibraryA("URLMON.DLL");
    create = (void *)GetProcAddress(dll, "CreateURLMoniker");
    reg = (void *)GetProcAddress(dll, "RegisterBindStatusCallback");
    unreg = (void *)GetProcAddress(dll, "RevokeBindStatusCallback");
    async = (void *)GetProcAddress(dll, "CreateAsyncBindCtx");
    async_ex = (void *)GetProcAddress(dll, "CreateAsyncBindCtxEx");
    navigate = (void *)GetProcAddress(dll, "HlinkSimpleNavigateToMoniker");
    SetUnhandledExceptionFilter(fault);
    CoInitialize(NULL);
    if (cmd[0] == 'n') {
        out = fopen("C:\\PRB\\URLMK.TXT", "ab");
        null_call(cmd[1] - '0');
        fclose(out);
        return 0;
    }
    if (cmd[0] == 's') {
        out = fopen("C:\\PRB\\URLMK.TXT", "ab");
        section(cmd[1] - 'a');
        fclose(out);
        return 0;
    }
    if (cmd[0] == 'h') {
        out = fopen("C:\\PRB\\URLMK.TXT", "ab");
        navigating();
        put("done");
        fclose(out);
        return 0;
    }
    out = fopen("C:\\PRB\\URLMK.TXT", "wb");
    GetModuleFileNameA(dll, path, sizeof path);
    put("%s: CreateURLMoniker %d RegisterBindStatusCallback %d RevokeBindStatusCallback %d "
        "CreateAsyncBindCtx %d CreateAsyncBindCtxEx %d HlinkSimpleNavigateToMoniker %d",
        path, !!create, !!reg, !!unreg, !!async, !!async_ex, !!navigate);
    CreateDirectoryA("C:\\PRB\\U", NULL);
    CreateDirectoryA("C:\\PRB\\U\\My folder", NULL);
    make("C:\\PRB\\U\\a.txt", "some text", 20000);
    make("C:\\PRB\\U\\My folder\\b c.txt", "some text", 300);
    make("C:\\PRB\\U\\m.swf", "FWS\x04", 300);
    make("C:\\PRB\\U\\page.htm", "<html><title>A page</title><body>text</body></html>", 300);
    make("C:\\PRB\\U\\m.bin", "\x01\x02\x03\x04\xff", 300);
    make("C:\\PRB\\U\\noext", "GIF89a", 300);
    make("C:\\PRB\\U\\empty", "", 0);
    make("C:\\PRB\\U\\d.dat", "<html><title>A page</title>", 300);

    fclose(out);
    for (i = 0; i < 16; i++) {
        char args[4] = {'s', (char)('a' + i), 0};
        out = fopen("C:\\PRB\\URLMK.TXT", "ab");
        child(args);
        fclose(out);
    }
    out = fopen("C:\\PRB\\URLMK.TXT", "ab");
    for (i = 0; i < 6; i++) {
        char args[3] = {'n', (char)('0' + i), 0};
        child(args);
    }
    child("h");
    if (out)
        put("done");
    return 0;
}
