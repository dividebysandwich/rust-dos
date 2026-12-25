/* CreateDataAdviseHolder, OleRegGetUserType, OleRegEnumVerbs,
 * OleDuplicateData, WriteFmtUserTypeStg, ReadFmtUserTypeStg and DoDragDrop on
 * Windows 98 SE: results, what they write, and the calls that objects of
 * the program's own get. Each risky case runs in a process of its own,
 * whose exit code shows a fault. Writes C:\PRB\OLEDATA.TXT. */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>

static const char file[] = "C:\\PRB\\OLEDATA.TXT";
static const IID iid_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_enumstatdata = {0x105, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_enumverb = {0x104, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_dataholder = {0x110, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_oleholder = {0x111, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID iid_marshal = {3, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

static void put(const char *fmt, ...)
{
    char buf[1000];
    DWORD n;
    HANDLE h;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    lstrcatA(buf, "\r\n");
    h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, buf, lstrlenA(buf), &n, NULL);
    CloseHandle(h);
}

static void clear(void *at, unsigned size)
{
    volatile BYTE *p = at;
    while (size--)
        *p++ = 0;
}

static int same(const IID *x, const IID *y)
{
    const DWORD *p = (const DWORD *)x, *q = (const DWORD *)y;
    return p[0] == q[0] && p[1] == q[1] && p[2] == q[2] && p[3] == q[3];
}

/* A string of OLE's, in quotes, or what is there in its place. */
static void text(const char *what, HRESULT hr, const WCHAR *s)
{
    char buf[300];
    if (!s) {
        put("  %s: %08lX, null", what, hr);
    } else if (s == (WCHAR *)0xCCCCCCCC) {
        put("  %s: %08lX, not written", what, hr);
    } else {
        WideCharToMultiByte(CP_ACP, 0, s, -1, buf, sizeof(buf), NULL, NULL);
        put("  %s: %08lX, \"%s\"", what, hr, buf);
    }
}

static void hex(const char *what, const BYTE *p, DWORD size)
{
    char buf[900];
    DWORD i, at = 0;
    for (i = 0; i < size && i < 256; ++i)
        at += wsprintfA(buf + at, " %02X", p[i]);
    buf[at] = 0;
    put("  %s, %lu bytes:%s", what, size, buf);
}

/* An object that logs its calls: a sink or a data object. */
typedef struct OBJ_ {
    const void *const *vtbl;
    const char *name;
    int refs;
    HRESULT answer;
} OBJ;

static HRESULT WINAPI obj_qi(OBJ *o, const IID *iid, void **out)
{
    put("    %s QueryInterface %08lX", o->name, iid->Data1);
    if (!same(iid, &iid_unknown) && iid->Data1 != 0x10E && iid->Data1 != 0x10F) {
        *out = NULL;
        return E_NOINTERFACE;
    }
    ++o->refs;
    *out = o;
    return S_OK;
}
static ULONG WINAPI obj_addref(OBJ *o)
{
    put("    %s AddRef %d", o->name, o->refs + 1);
    return ++o->refs;
}
static ULONG WINAPI obj_release(OBJ *o)
{
    put("    %s Release %d", o->name, o->refs - 1);
    return --o->refs;
}

static void format(const char *who, const char *what, const FORMATETC *f, const char *more)
{
    put("    %s %s cf %04X target %d aspect %lX index %ld tymed %lX%s", who, what, f->cfFormat,
        f->ptd != NULL, f->dwAspect, f->lindex, f->tymed, more);
}

/* What a sink does in OnDataChange: it takes `gone` out of `holder`, or
 * advises `added` there. */
static IDataAdviseHolder *holder;
static DWORD gone;
static struct OBJ_ *added;
static void in_sink(void);

static void WINAPI sink_change(OBJ *o, FORMATETC *f, STGMEDIUM *m)
{
    char more[80];
    wsprintfA(more, ", medium %lX handle %d owner %d", m->tymed, m->hGlobal != NULL,
        m->pUnkForRelease != NULL);
    format(o->name, "OnDataChange", f, more);
    in_sink();
}
static void WINAPI sink_other(OBJ *o)
{
    put("    %s another call", o->name);
}
static const void *const sink_vtbl[] = {obj_qi, obj_addref, obj_release, sink_change, sink_other,
    sink_other, sink_other, sink_other};

/* A holder whose sink GetData takes out. */
static IDataAdviseHolder *leaves;
static DWORD leaving;

/* Who frees the medium, if not null. */
static IUnknown *owner;

static HRESULT WINAPI data_get(OBJ *o, FORMATETC *f, STGMEDIUM *m)
{
    format(o->name, "GetData", f, "");
    if (leaves)
        put("    Unadvise in it: %08lX", IDataAdviseHolder_Unadvise(leaves, leaving));
    if (FAILED(o->answer))
        return o->answer;
    m->tymed = TYMED_HGLOBAL;
    m->hGlobal = GlobalAlloc(GMEM_MOVEABLE, 4);
    m->pUnkForRelease = owner;
    return S_OK;
}
static HRESULT WINAPI data_get_here(OBJ *o, FORMATETC *f, STGMEDIUM *m)
{
    format(o->name, "GetDataHere", f, "");
    return E_NOTIMPL;
}
static HRESULT WINAPI data_query(OBJ *o, FORMATETC *f)
{
    format(o->name, "QueryGetData", f, "");
    return S_OK;
}
static HRESULT WINAPI data_canonical(OBJ *o, FORMATETC *f, FORMATETC *out)
{
    put("    %s GetCanonicalFormatEtc", o->name);
    return E_NOTIMPL;
}
static HRESULT WINAPI data_set(OBJ *o, FORMATETC *f, STGMEDIUM *m, BOOL release)
{
    put("    %s SetData", o->name);
    return E_NOTIMPL;
}
static HRESULT WINAPI data_enum(OBJ *o, DWORD way, void **out)
{
    put("    %s EnumFormatEtc", o->name);
    return E_NOTIMPL;
}
static HRESULT WINAPI data_advise(OBJ *o, FORMATETC *f, DWORD flags, void *sink, DWORD *out)
{
    put("    %s DAdvise", o->name);
    return E_NOTIMPL;
}
static HRESULT WINAPI data_unadvise(OBJ *o, DWORD cookie)
{
    put("    %s DUnadvise", o->name);
    return E_NOTIMPL;
}
static const void *const data_vtbl[] = {obj_qi, obj_addref, obj_release, data_get, data_get_here,
    data_query, data_canonical, data_set, data_enum, data_advise, data_unadvise, data_enum};

static OBJ sink = {sink_vtbl, "sink", 1}, sink2 = {sink_vtbl, "sink2", 1},
           data = {data_vtbl, "data", 1};

static void refs(void *p, const char *what)
{
    ULONG up = IUnknown_AddRef((IUnknown *)p);
    put("  %s: %lu references", what, up - 1);
    IUnknown_Release((IUnknown *)p);
}

static void query(void *p, const IID *iid, const char *what)
{
    void *out = (void *)0xCCCCCCCC;
    HRESULT hr = IUnknown_QueryInterface((IUnknown *)p, iid, &out);
    put("  QueryInterface %s: %08lX, %s", what, hr,
        out == p ? "itself" : !out ? "null" : out == (void *)0xCCCCCCCC ? "not written" : "other");
    if (SUCCEEDED(hr))
        IUnknown_Release((IUnknown *)out);
}

static void list(IDataAdviseHolder *h)
{
    IEnumSTATDATA *e = (IEnumSTATDATA *)0xCCCCCCCC;
    STATDATA s[4];
    ULONG n = 99, i;
    HRESULT hr = IDataAdviseHolder_EnumAdvise(h, &e);
    put("  EnumAdvise: %08lX, %s", hr, e ? "an object" : "null");
    if (FAILED(hr) || !e)
        return;
    clear(s, sizeof(s));
    hr = e->lpVtbl->Next(e, 4, s, &n);
    put("  Next 4: %08lX, %lu", hr, n);
    for (i = 0; i < n && i < 4; ++i) {
        char more[80];
        wsprintfA(more, ", flags %lX, sink %s, cookie %lu", s[i].advf,
            s[i].pAdvSink == (void *)&sink ? "1" : s[i].pAdvSink == (void *)&sink2 ? "2" : "?",
            s[i].dwConnection);
        format(" ", "has", &s[i].formatetc, more);
        if (s[i].pAdvSink)
            IUnknown_Release((IUnknown *)s[i].pAdvSink);
    }
    n = 99;
    hr = e->lpVtbl->Next(e, 1, s, &n);
    put("  Next past the end: %08lX, %lu", hr, n);
    hr = e->lpVtbl->Reset(e);
    put("  Reset: %08lX", hr);
    hr = e->lpVtbl->Skip(e, 1);
    put("  Skip 1: %08lX", hr);
    hr = e->lpVtbl->Skip(e, 9);
    put("  Skip 9: %08lX", hr);
    put("  Release: %lu", e->lpVtbl->Release(e));
}

static void advise_holder(void)
{
    static const DWORD flags[] = {0, ADVF_NODATA, ADVF_PRIMEFIRST, ADVF_ONLYONCE,
        ADVF_PRIMEFIRST | ADVF_ONLYONCE, ADVF_PRIMEFIRST | ADVF_NODATA, ADVF_DATAONSTOP,
        ADVFCACHE_NOHANDLER};
    static const DWORD sent[] = {0, ADVF_NODATA, ADVF_DATAONSTOP, ADVF_ONLYONCE};
    IDataAdviseHolder *h = (IDataAdviseHolder *)0xCCCCCCCC;
    FORMATETC f;
    DWORD cookie, second, i, j;
    HRESULT hr;

    put("- CreateDataAdviseHolder");
    hr = CreateDataAdviseHolder(&h);
    put("  made: %08lX", hr);
    if (FAILED(hr))
        return;
    refs(h, "new");
    query(h, &iid_unknown, "IUnknown");
    query(h, &iid_dataholder, "IDataAdviseHolder");
    query(h, &iid_oleholder, "IOleAdviseHolder");
    query(h, &iid_marshal, "IMarshal");
    list(h);

    f.cfFormat = CF_TEXT;
    f.ptd = NULL;
    f.dwAspect = DVASPECT_CONTENT;
    f.lindex = -1;
    f.tymed = TYMED_HGLOBAL;
    for (j = 0; j < 2; ++j) {
        data.answer = j ? DV_E_FORMATETC : S_OK;
        for (i = 0; i < sizeof(flags) / 4; ++i) {
            DWORD k;
            put("- Advise, flags %lX, GetData answers %08lX", flags[i], data.answer);
            cookie = 77;
            hr = IDataAdviseHolder_Advise(
                h, (IDataObject *)&data, &f, flags[i], (IAdviseSink *)&sink, &cookie);
            put("  Advise: %08lX, cookie %lu", hr, cookie);
            for (k = 0; k < (j ? 1u : 4u); ++k) {
                hr = IDataAdviseHolder_SendOnDataChange(h, (IDataObject *)&data, 0, sent[k]);
                put("  SendOnDataChange, flags %lX: %08lX", sent[k], hr);
            }
            hr = IDataAdviseHolder_Unadvise(h, cookie);
            put("  Unadvise: %08lX", hr);
        }
    }
    data.answer = S_OK;

    put("- two sinks");
    hr = IDataAdviseHolder_Advise(
        h, (IDataObject *)&data, &f, 0, (IAdviseSink *)&sink, &cookie);
    put("  Advise: %08lX, cookie %lu", hr, cookie);
    f.cfFormat = 0;
    f.dwAspect = (DWORD)-1;
    f.tymed = (DWORD)-1;
    hr = IDataAdviseHolder_Advise(
        h, (IDataObject *)&data, &f, ADVF_NODATA, (IAdviseSink *)&sink2, &second);
    put("  Advise: %08lX, cookie %lu", hr, second);
    list(h);
    hr = IDataAdviseHolder_SendOnDataChange(h, (IDataObject *)&data, 0, 0);
    put("  SendOnDataChange: %08lX", hr);
    hr = IDataAdviseHolder_Unadvise(h, cookie);
    put("  Unadvise the first: %08lX", hr);
    hr = IDataAdviseHolder_Unadvise(h, cookie);
    put("  Unadvise it again: %08lX", hr);
    hr = IDataAdviseHolder_Unadvise(h, 0);
    put("  Unadvise 0: %08lX", hr);
    hr = IDataAdviseHolder_Unadvise(h, 1000);
    put("  Unadvise 1000: %08lX", hr);
    f.cfFormat = CF_TEXT;
    hr = IDataAdviseHolder_Advise(
        h, (IDataObject *)&data, &f, 0, (IAdviseSink *)&sink, &cookie);
    put("  Advise again: %08lX, cookie %lu", hr, cookie);
    hr = IDataAdviseHolder_Advise(
        h, (IDataObject *)&data, &f, 0, (IAdviseSink *)&sink, NULL);
    put("  Advise with no place for the cookie: %08lX", hr);
    list(h);
    put("  Release: %lu", IDataAdviseHolder_Release(h));
}

static void in_sink(void)
{
    IDataAdviseHolder *h = holder;
    holder = NULL;
    if (!h)
        return;
    if (gone)
        put("    Unadvise %lu in it: %08lX", gone, IDataAdviseHolder_Unadvise(h, gone));
    if (added) {
        FORMATETC f = {CF_TEXT, NULL, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
        DWORD cookie = 77;
        HRESULT hr = IDataAdviseHolder_Advise(
            h, (IDataObject *)&data, &f, 0, (IAdviseSink *)added, &cookie);
        put("    Advise %s in it: %08lX, cookie %lu", added->name, hr, cookie);
    }
}

static OBJ sink3 = {sink_vtbl, "sink3", 1}, freer = {sink_vtbl, "owner", 1};

static void show_next(IEnumSTATDATA *e, const char *what)
{
    STATDATA s;
    ULONG n = 99;
    HRESULT hr;
    clear(&s, sizeof(s));
    hr = e->lpVtbl->Next(e, 1, &s, &n);
    put("  %s: %08lX, %lu, cookie %lu, flags %lX", what, hr, n, s.dwConnection, s.advf);
    if (n == 1 && s.pAdvSink)
        IUnknown_Release((IUnknown *)s.pAdvSink);
}

static DWORD advise(IDataAdviseHolder *h, OBJ *o, FORMATETC *f, DWORD flags)
{
    DWORD cookie = 77;
    HRESULT hr = IDataAdviseHolder_Advise(
        h, (IDataObject *)&data, f, flags, (IAdviseSink *)o, &cookie);
    put("  Advise %s, flags %lX: %08lX, cookie %lu", o->name, flags, hr, cookie);
    return cookie;
}

static void change(IDataAdviseHolder *h, DWORD flags)
{
    HRESULT hr = IDataAdviseHolder_SendOnDataChange(h, (IDataObject *)&data, 0, flags);
    put("  SendOnDataChange, flags %lX: %08lX", flags, hr);
}

static void more_advises(void)
{
    static const DWORD both[] = {ADVF_NODATA | ADVF_DATAONSTOP, ADVF_PRIMEFIRST | ADVF_DATAONSTOP,
        ADVF_PRIMEFIRST | ADVF_NODATA | ADVF_DATAONSTOP, ADVF_ONLYONCE | ADVF_DATAONSTOP,
        ADVF_PRIMEFIRST | ADVF_ONLYONCE | ADVF_NODATA,
        ADVF_NODATA | ADVF_ONLYONCE | ADVF_DATAONSTOP};
    static const DWORD sent[] = {0, ADVF_DATAONSTOP, ADVF_DATAONSTOP | ADVF_NODATA, ADVF_NODATA};
    static struct {
        DWORD size;
        WORD at[4];
        char names[24];
    } device = {36, {12, 12, 12, 0}, "display"};
    FORMATETC f = {CF_TEXT, NULL, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    IDataAdviseHolder *h = NULL;
    IEnumSTATDATA *e = NULL, *copy = NULL;
    STATDATA s;
    DWORD one, two;
    int i, k;

    CreateDataAdviseHolder(&h);
    for (i = 0; i < 6; ++i) {
        put("- two flags together, %lX", both[i]);
        one = advise(h, &sink, &f, both[i]);
        for (k = 0; k < 4; ++k)
            change(h, sent[k]);
        put("  Unadvise: %08lX", IDataAdviseHolder_Unadvise(h, one));
    }

    put("- a medium with an owner");
    owner = (IUnknown *)&freer;
    one = advise(h, &sink, &f, 0);
    change(h, 0);
    owner = NULL;
    IDataAdviseHolder_Unadvise(h, one);

    put("- a target device");
    f.ptd = (DVTARGETDEVICE *)&device;
    one = advise(h, &sink, &f, 0);
    f.ptd = NULL;
    change(h, 0);
    IDataAdviseHolder_EnumAdvise(h, &e);
    clear(&s, sizeof(s));
    e->lpVtbl->Next(e, 1, &s, NULL);
    put("  the enumerator's: %s, %lu bytes, at %u, \"%s\"",
        s.formatetc.ptd == (void *)&device ? "the caller's" : s.formatetc.ptd ? "a copy" : "none",
        s.formatetc.ptd ? s.formatetc.ptd->tdSize : 0,
        s.formatetc.ptd ? s.formatetc.ptd->tdDriverNameOffset : 0,
        s.formatetc.ptd ? (char *)s.formatetc.ptd + 12 : "");
    CoTaskMemFree(s.formatetc.ptd);
    IUnknown_Release((IUnknown *)s.pAdvSink);
    e->lpVtbl->Release(e);
    IDataAdviseHolder_Unadvise(h, one);

    put("- an enumerator while the holder changes");
    one = advise(h, &sink, &f, 0);
    two = advise(h, &sink2, &f, ADVF_NODATA);
    IDataAdviseHolder_EnumAdvise(h, &e);
    refs(e, "new");
    refs(h, "the holder");
    show_next(e, "Next");
    put("  Clone: %08lX", e->lpVtbl->Clone(e, &copy));
    if (copy)
        refs(copy, "the copy");
    refs(h, "the holder");
    advise(h, &sink3, &f, 0);
    IDataAdviseHolder_Unadvise(h, two);
    show_next(e, "Next, the second gone and a third there");
    show_next(e, "Next");
    if (copy) {
        show_next(copy, "the copy's Next");
        copy->lpVtbl->Release(copy);
    }
    put("  the holder's Release: %lu", IDataAdviseHolder_Release(h));
    e->lpVtbl->Reset(e);
    show_next(e, "Next with no holder");
    put("  the enumerator's Release: %lu", e->lpVtbl->Release(e));

    for (i = 0; i < 4; ++i) {
        static const char *const what[] = {"takes itself out", "takes the next one out",
            "advises another", "takes itself out, flags ONLYONCE"};
        put("- a sink that %s in OnDataChange", what[i]);
        CreateDataAdviseHolder(&h);
        one = advise(h, &sink, &f, i == 3 ? ADVF_ONLYONCE : 0);
        two = advise(h, &sink2, &f, 0);
        gone = i == 1 ? two : i == 2 ? 0 : one;
        added = i == 2 ? &sink3 : NULL;
        holder = h;
        change(h, 0);
        change(h, 0);
        put("  Release: %lu", IDataAdviseHolder_Release(h));
    }
    holder = NULL;

    /* Which sinks get the data of one GetData. */
    for (i = 0; i < 2; ++i) {
        static OBJ sinks[8] = {{sink_vtbl, "text", 1}, {sink_vtbl, "text again", 1},
            {sink_vtbl, "text without data", 1}, {sink_vtbl, "text third", 1},
            {sink_vtbl, "another tymed", 1}, {sink_vtbl, "another aspect", 1},
            {sink_vtbl, "another format", 1}, {sink_vtbl, "text last", 1}};
        put("- one GetData for more sinks, it answers %08lX", i ? DV_E_FORMATETC : S_OK);
        CreateDataAdviseHolder(&h);
        for (k = 0; k < 8; ++k) {
            f.cfFormat = k == 6 ? CF_DIB : CF_TEXT;
            f.dwAspect = k == 5 ? DVASPECT_ICON : DVASPECT_CONTENT;
            f.tymed = k == 4 ? TYMED_HGLOBAL | TYMED_ISTREAM : TYMED_HGLOBAL;
            advise(h, &sinks[k], &f, k == 2 ? ADVF_NODATA : 0);
        }
        owner = (IUnknown *)&freer;
        data.answer = i ? DV_E_FORMATETC : S_OK;
        change(h, 0);
        data.answer = S_OK;
        owner = NULL;
        put("  Release: %lu", IDataAdviseHolder_Release(h));
    }
}

/* The class the registry cases use, and what is under it. */
static const CLSID ours = {0x5A1DE4B1, 0x7D2C, 0x4B7E, {0x91, 0x33, 0, 1, 2, 3, 4, 5}};
static const char base[] = "CLSID\\{5A1DE4B1-7D2C-4B7E-9133-000102030405}";

static void set(const char *under, const char *value)
{
    char key[200];
    wsprintfA(key, "%s%s", base, under);
    RegSetValueA(HKEY_CLASSES_ROOT, key, REG_SZ, value, lstrlenA(value));
}

static void unset(const char *under)
{
    char key[200];
    wsprintfA(key, "%s%s", base, under);
    RegDeleteKeyA(HKEY_CLASSES_ROOT, key);
}

static void user_types(const char *what)
{
    DWORD form;
    put("- OleRegGetUserType, %s", what);
    for (form = 0; form < 5; ++form) {
        LPOLESTR s = (LPOLESTR)0xCCCCCCCC;
        char name[20];
        HRESULT hr = OleRegGetUserType(&ours, form, &s);
        wsprintfA(name, "form %lu", form);
        text(name, hr, s);
        if (SUCCEEDED(hr) && s && s != (LPOLESTR)0xCCCCCCCC)
            CoTaskMemFree(s);
    }
}

static void verbs(const char *what)
{
    IEnumOLEVERB *e = (IEnumOLEVERB *)0xCCCCCCCC, *copy = NULL;
    OLEVERB v[8];
    ULONG n = 99, i;
    HRESULT hr;
    put("- OleRegEnumVerbs, %s", what);
    hr = OleRegEnumVerbs(&ours, &e);
    put("  made: %08lX, %s", hr,
        !e ? "null" : e == (IEnumOLEVERB *)0xCCCCCCCC ? "not written" : "an object");
    if (FAILED(hr) || !e || e == (IEnumOLEVERB *)0xCCCCCCCC)
        return;
    refs(e, "new");
    query(e, &iid_unknown, "IUnknown");
    query(e, &iid_enumverb, "IEnumOLEVERB");
    query(e, &iid_enumstatdata, "IEnumSTATDATA");
    clear(v, sizeof(v));
    hr = e->lpVtbl->Next(e, 8, v, &n);
    put("  Next 8: %08lX, %lu", hr, n);
    for (i = 0; i < n && i < 8; ++i) {
        put("  verb %ld, flags %lX, attributes %lX", v[i].lVerb, v[i].fuFlags, v[i].grfAttribs);
        text("name", 0, v[i].lpszVerbName);
        CoTaskMemFree(v[i].lpszVerbName);
    }
    n = 99;
    hr = e->lpVtbl->Next(e, 1, v, &n);
    put("  Next past the end: %08lX, %lu", hr, n);
    put("  Reset: %08lX", e->lpVtbl->Reset(e));
    hr = e->lpVtbl->Next(e, 1, v, NULL);
    put("  Next 1 with no count: %08lX, verb %ld", hr, v[0].lVerb);
    if (hr == S_OK)
        CoTaskMemFree(v[0].lpszVerbName);
    hr = e->lpVtbl->Clone(e, &copy);
    put("  Clone: %08lX", hr);
    if (SUCCEEDED(hr) && copy) {
        n = 99;
        hr = copy->lpVtbl->Next(copy, 1, v, &n);
        put("  the copy's Next 1: %08lX, %lu, verb %ld", hr, n, n ? v[0].lVerb : 0);
        if (hr == S_OK)
            CoTaskMemFree(v[0].lpszVerbName);
        put("  the copy's Release: %lu", copy->lpVtbl->Release(copy));
    }
    put("  Reset: %08lX", e->lpVtbl->Reset(e));
    put("  Skip 1: %08lX", e->lpVtbl->Skip(e, 1));
    put("  Skip 9: %08lX", e->lpVtbl->Skip(e, 9));
    put("  Release: %lu", e->lpVtbl->Release(e));
}

static void registry(void)
{
    user_types("class not registered");
    verbs("class not registered");
    set("", "Player\x99");
    user_types("a name with the ANSI character 99h");
    set("", "Full name");
    user_types("only the class's name");
    verbs("no Verb key");
    set("\\AuxUserType\\2", "Short");
    set("\\AuxUserType\\3", "Application");
    user_types("AuxUserType 2 and 3");
    set("\\ProgID", "OleDataProbe.1");
    RegSetValueA(HKEY_CLASSES_ROOT, "OleDataProbe.1", REG_SZ, "By its ProgID", 13);
    unset("\\AuxUserType\\2");
    user_types("AuxUserType 3 and a ProgID");
    set("\\Verb", "");
    verbs("an empty Verb key");
    set("\\Verb\\1", "&Open,0,2");
    set("\\Verb\\0", "&Edit,8,3");
    set("\\Verb\\-3", "Hide,1,0");
    set("\\Verb\\10", "No numbers");
    set("\\Verb\\2", "One, 4");
    set("\\Verb\\5", "");
    verbs("six verbs");
    unset("\\Verb\\1");
    unset("\\Verb\\0");
    unset("\\Verb\\-3");
    unset("\\Verb\\10");
    unset("\\Verb\\2");
    unset("\\Verb\\5");
    unset("\\Verb");
    unset("\\ProgID");
    unset("\\AuxUserType\\3");
    unset("\\AuxUserType");
    unset("");
    RegDeleteKeyA(HKEY_CLASSES_ROOT, "OleDataProbe.1");
}

/* An enhanced metafile with nothing but its header and its end. */
static const struct {
    DWORD type, size;
    RECTL bounds, frame;
    DWORD signature, version, bytes, records;
    WORD handles, reserved;
    DWORD description, description_at, palette;
    SIZEL device, millimeters;
    DWORD end[5];
} empty = {EMR_HEADER, 88, {0, 0, 9, 9}, {0, 0, 300, 300}, ENHMETA_SIGNATURE, 0x10000, 108, 2, 1, 0,
    0, 0, 0, {640, 480}, {320, 240}, {EMR_EOF, 20, 0, 16, 20}};

/* A METAFILEPICT's metafile is a copy too. */
static void metafiles(void)
{
    static const UINT flags[] = {0, GMEM_MOVEABLE, GMEM_FIXED | GMEM_ZEROINIT};
    HDC dc = CreateMetaFileA(NULL);
    HMETAFILE metafile, theirs;
    HENHMETAFILE enhanced, other;
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, sizeof(METAFILEPICT)), copy;
    METAFILEPICT *p;
    int i;
    Rectangle(dc, 1, 2, 30, 40);
    metafile = CloseMetaFile(dc);
    p = GlobalLock(g);
    p->mm = MM_ANISOTROPIC;
    p->xExt = 300;
    p->yExt = 400;
    p->hMF = metafile;
    GlobalUnlock(g);
    for (i = 0; i < 3; ++i) {
        copy = OleDuplicateData(g, CF_METAFILEPICT, flags[i]);
        if (!copy) {
            put("  CF_METAFILEPICT, flags %X: null", flags[i]);
            continue;
        }
        p = GlobalLock(copy);
        theirs = p->hMF;
        put("  CF_METAFILEPICT, flags %X: %s, flags %X, mm %ld, %ld x %ld, %s, %u bytes of %u",
            flags[i], copy == g ? "the same" : "a copy", GlobalFlags(copy) & ~0xFF, p->mm, p->xExt,
            p->yExt, theirs == metafile ? "the same metafile" : "another metafile",
            GetMetaFileBitsEx(theirs, 0, NULL), GetMetaFileBitsEx(metafile, 0, NULL));
    }
    p = GlobalLock(g);
    p->hMF = NULL;
    GlobalUnlock(g);
    copy = OleDuplicateData(g, CF_METAFILEPICT, 0);
    put("  CF_METAFILEPICT without a metafile: %s", copy ? "a copy" : "null");
    enhanced = SetEnhMetaFileBits(sizeof(empty), (const BYTE *)&empty);
    if (!enhanced)
        put("  no enhanced metafile");
    other = OleDuplicateData(enhanced, CF_ENHMETAFILE, 0);
    put("  CF_ENHMETAFILE: %s, %d", !other ? "null" : other == enhanced ? "the same" : "a copy",
        GetEnhMetaFileBits(other, 0, NULL) == GetEnhMetaFileBits(enhanced, 0, NULL));
}

static void duplicates(void)
{
    static const UINT flags[] = {0, GMEM_MOVEABLE, GMEM_FIXED | GMEM_ZEROINIT,
        GMEM_MOVEABLE | GMEM_DDESHARE};
    static const UINT formats[] = {CF_TEXT, CF_DIB, 0, 0xC123};
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, 21), copy;
    HBITMAP bitmap = CreateBitmap(9, 5, 1, 1, NULL);
    BITMAP bm;
    struct {
        WORD version, count;
        PALETTEENTRY e[2];
    } lp = {0x300, 2, {{1, 2, 3, 0}, {4, 5, 6, 0}}};
    HPALETTE palette = CreatePalette((LOGPALETTE *)&lp);
    PALETTEENTRY got[2];
    int i, j;
    put("- OleDuplicateData");
    lstrcpyA(GlobalLock(g), "twenty letters here.");
    GlobalUnlock(g);
    for (i = 0; i < 4; ++i)
        for (j = 0; j < 4; ++j) {
            copy = OleDuplicateData(g, (CLIPFORMAT)formats[i], flags[j]);
            if (!copy) {
                put("  format %04X, flags %X: null", formats[i], flags[j]);
                continue;
            }
            put("  format %04X, flags %X: %s, flags %X, size %lu, same text %d, pointer %d",
                formats[i], flags[j], copy == g ? "the same" : "a copy", GlobalFlags(copy),
                GlobalSize(copy), !lstrcmpA(GlobalLock(copy), "twenty letters here."),
                GlobalLock(copy) == copy);
            if (copy != g)
                GlobalFree(copy);
        }
    copy = OleDuplicateData(bitmap, CF_BITMAP, 0);
    clear(&bm, sizeof(bm));
    i = GetObjectA(copy, sizeof(bm), &bm);
    put("  CF_BITMAP: %s, %d, %ld x %ld, %d planes of %d", copy == bitmap ? "the same" : "other", i,
        bm.bmWidth, bm.bmHeight, bm.bmPlanes, bm.bmBitsPixel);
    copy = OleDuplicateData(palette, CF_PALETTE, 0);
    clear(got, sizeof(got));
    i = GetPaletteEntries(copy, 0, 2, got);
    put("  CF_PALETTE: %s, %d, %d %d %d, %d %d %d", copy == palette ? "the same" : "other", i,
        got[0].peRed, got[0].peGreen, got[0].peBlue, got[1].peRed, got[1].peGreen, got[1].peBlue);
    put("  null: %d", OleDuplicateData(NULL, CF_TEXT, 0) != NULL);
    metafiles();
}

static IStorage *storage(void)
{
    IStorage *s = NULL;
    HRESULT hr = StgCreateDocfile(
        NULL, STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE, 0, &s);
    if (FAILED(hr))
        put("  StgCreateDocfile: %08lX", hr);
    return s;
}

static void contents(IStorage *s, const WCHAR *name, const char *what)
{
    IStream *st = NULL;
    BYTE buf[256];
    ULONG n = 0;
    HRESULT hr = IStorage_OpenStream(s, name, NULL, STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &st);
    if (FAILED(hr)) {
        put("  %s: %08lX", what, hr);
        return;
    }
    IStream_Read(st, buf, sizeof(buf), &n);
    IStream_Release(st);
    hex(what, buf, n);
}

static void read_type(IStorage *s)
{
    CLIPFORMAT cf = 0x7777;
    LPOLESTR name = (LPOLESTR)0xCCCCCCCC;
    char what[60];
    HRESULT hr = ReadFmtUserTypeStg(s, &cf, &name);
    if (cf >= 0xC000) {
        char got[40];
        got[0] = 0;
        GetClipboardFormatNameA(cf, got, sizeof(got));
        wsprintfA(what, "ReadFmtUserTypeStg, format \"%s\"", got);
    } else {
        wsprintfA(what, "ReadFmtUserTypeStg, format %04X", cf);
    }
    text(what, hr, name);
    if (SUCCEEDED(hr) && name && name != (LPOLESTR)0xCCCCCCCC)
        CoTaskMemFree(name);
    hr = ReadFmtUserTypeStg(s, NULL, NULL);
    put("  with nowhere to write: %08lX", hr);
}

static void user_type(int class_set, CLIPFORMAT cf, WCHAR *name, const char *what)
{
    IStorage *s = storage();
    HRESULT hr;
    if (!s)
        return;
    put("- a storage %s, %s", class_set ? "with a class" : "with no class", what);
    if (class_set)
        WriteClassStg(s, &ours);
    hr = WriteFmtUserTypeStg(s, cf, name);
    put("  WriteFmtUserTypeStg: %08lX", hr);
    contents(s, L"\001CompObj", "CompObj");
    contents(s, L"\001Ole", "Ole");
    read_type(s);
    IStorage_Release(s);
}

static void storages(void)
{
    IStorage *s = storage();
    CLIPFORMAT own = (CLIPFORMAT)RegisterClipboardFormatA("OleData Probe Format");
    if (!s)
        return;
    put("- an empty storage");
    read_type(s);
    IStorage_Release(s);
    user_type(0, CF_TEXT, L"A user type", "CF_TEXT");
    user_type(1, own, L"A user type", "a registered format");
    user_type(0, 0, L"", "no format and an empty name");
    user_type(0, CF_TEXT, L"Name \x4E00", "a name that isn't in the ANSI code page");
    set("", "Full name");
    set("\\ProgID", "OleDataProbe.1");
    user_type(1, own, L"A user type", "a registered class with a ProgID");
    unset("\\ProgID");
    unset("");
}

static void key(const char *under)
{
    char name[200];
    HKEY k;
    wsprintfA(name, "%s%s", base, under);
    if (!RegCreateKeyA(HKEY_CLASSES_ROOT, name, &k))
        RegCloseKey(k);
}

/* Classes and verbs whose keys have no value. */
static void more_types(void)
{
    key("");
    user_types("a class without a name");
    set("", "");
    user_types("a class with an empty name");
    unset("");
    set("\\AuxUserType\\2", "Short");
    user_types("no name but AuxUserType 2");
    set("", "Full name");
    key("\\AuxUserType\\3");
    set("\\AuxUserType\\2", "");
    user_types("AuxUserType 2 empty and 3 without a value");
    set("\\Verb\\0", "&Edit,8,3");
    key("\\Verb\\1");
    set("\\Verb\\2", "&Last");
    set("\\Verb\\Name", "Not a number");
    verbs("one without a value and one that isn't a number");
    unset("\\Verb\\Name");
    unset("\\Verb\\2");
    unset("\\Verb\\1");
    unset("\\Verb\\0");
    unset("\\Verb");
    unset("\\AuxUserType\\3");
    unset("\\AuxUserType\\2");
    unset("\\AuxUserType");
    unset("");
}

static void more_copies(void)
{
    static const UINT dsp[] = {CF_DSPTEXT, CF_DSPBITMAP, CF_DSPMETAFILEPICT, CF_DSPENHMETAFILE,
        CF_OWNERDISPLAY};
    static const BYTE bits[10] = {0xA5, 0x80, 0x3C, 0, 0xFF, 0x80, 1, 0, 0x55, 0};
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD colors[2];
    } info = {{sizeof(BITMAPINFOHEADER), 9, 5, 1, 1}, {{1, 2, 3, 0}, {200, 210, 220, 0}}};
    BYTE got[20], *at;
    BITMAP bm;
    HBITMAP from[2], copy;
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, 21), block;
    int i, k, n;
    put("- OleDuplicateData, more formats");
    lstrcpyA(GlobalLock(g), "twenty letters here.");
    GlobalUnlock(g);
    from[0] = CreateBitmap(9, 5, 1, 1, bits);
    from[1] = CreateDIBSection(NULL, (BITMAPINFO *)&info, DIB_RGB_COLORS, (void **)&at, NULL, 0);
    for (i = 0; i < 20; ++i)
        at[i] = (BYTE)(i * 13);
    for (i = 0; i < 5; ++i) {
        block = OleDuplicateData(g, (CLIPFORMAT)dsp[i], 0);
        put("  global memory as %X: %s, size %lu, same text %d", dsp[i],
            !block ? "null" : block == g ? "the same" : "a copy", block ? GlobalSize(block) : 0,
            block && GlobalLock(block) && !lstrcmpA(GlobalLock(block), "twenty letters here."));
    }
    for (i = 0; i < 2; ++i)
        for (k = 0; k < 2; ++k) {
            copy = OleDuplicateData(from[i], k ? CF_DSPBITMAP : CF_BITMAP, 0);
            clear(&bm, sizeof(bm));
            clear(got, sizeof(got));
            n = GetObjectA(copy, sizeof(bm), &bm);
            put("  a %s as %X: %s, %d, %ld x %ld, %d planes of %d, %s bits", i ? "DIB section" : "bitmap",
                k ? CF_DSPBITMAP : CF_BITMAP, !copy ? "null" : copy == from[i] ? "the same" : "other", n,
                bm.bmWidth, bm.bmHeight, bm.bmPlanes, bm.bmBitsPixel, bm.bmBits ? "with" : "without");
            n = GetBitmapBits(copy, sizeof(got), got);
            hex("its bits", got, n);
            if (n)
                hex("the source's", got, GetBitmapBits(from[i], sizeof(got), got));
        }
}

/* A CompObj stream of the program's own, and what is read from it. */
static BYTE stream[1200];
static ULONG length;

static void dword(DWORD d)
{
    *(DWORD *)(stream + length) = d;
    length += 4;
}
static void letters(const char *s, ULONG size)
{
    ULONG i;
    for (i = 0; i < size; ++i)
        stream[length + i] = i + 1 < size ? (*s ? *s++ : 'x') : 0;
    length += size;
}
static void header(void)
{
    length = 0;
    dword(0xFFFE0001);
    dword(0x0A03);
    dword(0xFFFFFFFF);
    dword(0);
    dword(0);
    dword(0);
    dword(0);
}
static void read_own(const char *what, ULONG size)
{
    static OLECHAR name[] = L"\001CompObj";
    IStorage *s = storage();
    IStream *st = NULL;
    if (!s)
        return;
    put("- a stream with %s, %lu bytes", what, size);
    IStorage_CreateStream(
        s, name, STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE, 0, 0, &st);
    IStream_Write(st, stream, size, NULL);
    IStream_Release(st);
    read_type(s);
    IStorage_Release(s);
}

static void more_streams(void)
{
    static const ULONG cut[] = {0, 27, 28, 30, 32, 38, 44, 46, 48, 52};
    static const ULONG sizes[] = {0x28, 0x29, 0x190, 0x191, 0x200};
    static WCHAR fits[] = L"Best \x0100\x2122 fit";
    char what[60];
    int i;
    header();
    dword(12);
    letters("A user type", 12);
    dword(0xFFFFFFFF);
    dword(CF_DIB);
    dword(0);
    for (i = 0; i < 10; ++i)
        read_own("a standard format, cut", cut[i]);
    read_own("a standard format, whole", length);
    stream[0] = 0;
    stream[2] = 0;
    stream[4] = 9;
    read_own("another header", length);
    header();
    dword(12);
    letters("A user type", 12);
    dword(0xFFFFFFFE);
    dword(0x54455854);
    dword(0);
    read_own("a Macintosh format", length);
    for (i = 0; i < 5; ++i) {
        header();
        dword(12);
        letters("A user type", 12);
        dword(sizes[i]);
        letters("OleData Long Format", sizes[i]);
        dword(0);
        wsprintfA(what, "a format's name of %lX bytes", sizes[i]);
        read_own(what, length);
    }
    header();
    dword(sizes[4]);
    letters("Long name", sizes[4]);
    dword(0);
    dword(0);
    read_own("a user type of 200h bytes", length);
    header();
    dword(0);
    dword(0);
    dword(0);
    dword(0x71B239F4);
    dword(12);
    length += 12;
    lstrcpyA((char *)stream + length - 12, "Wide");
    MultiByteToWideChar(CP_ACP, 0, "Wide!", -1, (WCHAR *)(stream + length - 12), 6);
    dword(0);
    dword(0);
    read_own("a name in its Unicode part alone", length);
    user_type(0, CF_TEXT, fits, "a name with characters that ANSI only comes near to");
}

static HRESULT dead_metafile(void)
{
    HDC dc = CreateMetaFileA(NULL);
    HMETAFILE metafile = CloseMetaFile(dc);
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, sizeof(METAFILEPICT)), copy;
    METAFILEPICT *p = GlobalLock(g);
    p->mm = MM_ANISOTROPIC;
    p->xExt = p->yExt = 100;
    p->hMF = metafile;
    GlobalUnlock(g);
    DeleteMetaFile(metafile);
    copy = OleDuplicateData(g, CF_METAFILEPICT, 0);
    p = copy ? GlobalLock(copy) : NULL;
    put("  %s, metafile %d", copy ? "a copy" : "null", p && p->hMF);
    return 0;
}

static HRESULT bad_next(void)
{
    IEnumOLEVERB *e = NULL;
    OLEVERB v[2];
    ULONG n = 99;
    HRESULT hr = OleRegEnumVerbs(&ours, &e);
    put("  made: %08lX", hr);
    hr = e->lpVtbl->Next(e, 0, v, &n);
    put("  Next 0: %08lX, %lu", hr, n);
    n = 99;
    hr = e->lpVtbl->Next(e, 1, NULL, &n);
    put("  Next 1, nowhere: %08lX, %lu", hr, n);
    hr = e->lpVtbl->Next(e, 2, v, NULL);
    put("  Next 2 with no count: %08lX", hr);
    return hr;
}

/* A drop source that cancels the drag. */
static HRESULT WINAPI source_continue(OBJ *o, BOOL escape, DWORD keys)
{
    put("    %s QueryContinueDrag", o->name);
    return DRAGDROP_S_CANCEL;
}
static HRESULT WINAPI source_feedback(OBJ *o, DWORD effect)
{
    put("    %s GiveFeedback %lX", o->name, effect);
    return DRAGDROP_S_USEDEFAULTCURSORS;
}
static const void *const source_vtbl[] = {obj_qi, obj_addref, obj_release, source_continue,
    source_feedback};
static OBJ source = {source_vtbl, "source", 1, S_OK};

static HRESULT drag(const char *what, IDataObject *d, IDropSource *s, int place)
{
    DWORD effect = 77;
    HRESULT hr;
    put("DoDragDrop, %s", what);
    hr = DoDragDrop(d, s, DROPEFFECT_COPY, place ? &effect : NULL);
    put("  effect %lu", effect);
    return hr;
}

/* Cases that may fault: each runs in a process of its own. */
#define RISKY 18
static void risky(int which)
{
    IDataAdviseHolder *h = NULL;
    IStorage *s;
    FORMATETC f = {CF_TEXT, NULL, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    DWORD cookie = 77;
    HRESULT hr = 0;
    if (which != 14)
        OleInitialize(NULL);
    switch (which) {
    case 0:
        put("CreateDataAdviseHolder(null)");
        hr = CreateDataAdviseHolder(NULL);
        break;
    case 1:
        put("Advise with no sink");
        CreateDataAdviseHolder(&h);
        hr = IDataAdviseHolder_Advise(h, (IDataObject *)&data, &f, 0, NULL, &cookie);
        break;
    case 2:
        put("Advise with no format");
        CreateDataAdviseHolder(&h);
        hr = IDataAdviseHolder_Advise(
            h, (IDataObject *)&data, NULL, 0, (IAdviseSink *)&sink, &cookie);
        if (SUCCEEDED(hr))
            IDataAdviseHolder_SendOnDataChange(h, (IDataObject *)&data, 0, 0);
        break;
    case 3:
        put("Advise with no data object, prime first");
        CreateDataAdviseHolder(&h);
        hr = IDataAdviseHolder_Advise(
            h, NULL, &f, ADVF_PRIMEFIRST, (IAdviseSink *)&sink, &cookie);
        break;
    case 4:
        put("SendOnDataChange with no data object");
        CreateDataAdviseHolder(&h);
        IDataAdviseHolder_Advise(h, (IDataObject *)&data, &f, 0, (IAdviseSink *)&sink, &cookie);
        hr = IDataAdviseHolder_SendOnDataChange(h, NULL, 0, 0);
        break;
    case 5:
        put("OleRegGetUserType(null place)");
        hr = OleRegGetUserType(&ours, 1, NULL);
        break;
    case 6:
        put("OleRegEnumVerbs(null place)");
        hr = OleRegEnumVerbs(&ours, NULL);
        break;
    case 7:
        put("WriteFmtUserTypeStg with no name");
        s = storage();
        hr = WriteFmtUserTypeStg(s, CF_TEXT, NULL);
        contents(s, L"\001CompObj", "CompObj");
        read_type(s);
        break;
    case 8:
        put("ReadFmtUserTypeStg(null storage)");
        hr = ReadFmtUserTypeStg(NULL, NULL, NULL);
        break;
    case 9:
        hr = drag("no data object", NULL, (IDropSource *)&source, 1);
        break;
    case 10:
        hr = drag("no source", (IDataObject *)&data, NULL, 1);
        break;
    case 11:
        hr = drag("nowhere for the effect", (IDataObject *)&data, (IDropSource *)&source, 0);
        break;
    case 12:
        hr = drag("the source cancels", (IDataObject *)&data, (IDropSource *)&source, 1);
        break;
    case 13:
        put("SendOnDataChange, and GetData takes the sink out");
        CreateDataAdviseHolder(&h);
        IDataAdviseHolder_Advise(h, (IDataObject *)&data, &f, 0, (IAdviseSink *)&sink, &cookie);
        leaves = h;
        leaving = cookie;
        hr = IDataAdviseHolder_SendOnDataChange(h, (IDataObject *)&data, 0, 0);
        break;
    case 14:
        put("without OleInitialize:");
        put("  %08lX", drag("no data object", NULL, (IDropSource *)&source, 1));
        hr = drag("the source cancels", (IDataObject *)&data, (IDropSource *)&source, 1);
        break;
    case 15:
        put("OleDuplicateData of a metafile picture whose metafile is gone");
        hr = dead_metafile();
        break;
    case 16:
        put("Next of no verbs, and with nowhere to put one");
        set("\\Verb\\1", "&Open,0,2");
        hr = bad_next();
        break;
    case 17:
        put("OleDuplicateData of a handle that isn't one");
        hr = (HRESULT)OleDuplicateData((HANDLE)0x12345678, CF_TEXT, 0);
        break;
    }
    put("  %08lX, cookie %lu", hr, cookie);
    ExitProcess(7);
}

static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    put("  fault %08lX", e->ExceptionRecord->ExceptionCode);
    ExitProcess(8);
    return EXCEPTION_EXECUTE_HANDLER;
}

void start(void)
{
    const char *line = GetCommandLineA();
    int i;
    SetUnhandledExceptionFilter(fault);
    for (; *line; ++line)
        if (*line == '=')
            risky(line[1] - 'a');
    DeleteFileA(file);
    put("OleInitialize: %08lX", OleInitialize(NULL));
    advise_holder();
    registry();
    duplicates();
    storages();
    OleUninitialize();
    more_advises();
    more_types();
    more_copies();
    more_streams();
    put("- in a process of its own");
    for (i = 0; i < RISKY; ++i) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char command[40];
        DWORD code = 0;
        clear(&si, sizeof(si));
        si.cb = sizeof(si);
        wsprintfA(command, "C:\\PRB\\OLEDATA.EXE =%c", 'a' + i);
        if (CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            if (WaitForSingleObject(pi.hProcess, 20000) == WAIT_TIMEOUT)
                TerminateProcess(pi.hProcess, 0x99);
            GetExitCodeProcess(pi.hProcess, &code);
            put("  ended with %lX", code);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }
    put("done");
    ExitProcess(0);
}
