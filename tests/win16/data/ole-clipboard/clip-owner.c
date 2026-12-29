#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *SetClip)(LPDATAOBJECT);
typedef HRESULT (FAR PASCAL *GetClip)(LPDATAOBJECT FAR *);
typedef HRESULT (FAR PASCAL *FlushClip)(void);
typedef HRESULT (FAR PASCAL *IsCurrent)(LPDATAOBJECT);
typedef void (FAR PASCAL *FreeMedium)(LPSTGMEDIUM);

static const IID unknown = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID data_object = {0x10e, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID enum_format = {0x103, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const FORMATETC text_format = {CF_TEXT, 0, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
static const char text[] = "Win16 Clipboard Probe";
static DWORD data_refs = 1, enum_refs, cursor, requests, enums;

static STDMETHODIMP_(ULONG) enum_add(LPENUMFORMATETC self)
{ (void)self; return ++enum_refs; }
static STDMETHODIMP_(ULONG) enum_release(LPENUMFORMATETC self)
{ (void)self; return enum_refs ? --enum_refs : 0; }

static STDMETHODIMP enum_query(LPENUMFORMATETC self, REFIID iid, LPVOID FAR *out)
{
    *out = 0;
    if (_fmemcmp(iid, &unknown, sizeof(IID)) && _fmemcmp(iid, &enum_format, sizeof(IID)))
        return (HRESULT)E_NOINTERFACE;
    *out = self;
    enum_add(self);
    return S_OK;
}

static STDMETHODIMP enum_next(LPENUMFORMATETC self, ULONG count,
                              LPFORMATETC out, ULONG FAR *fetched)
{
    ULONG n = 0;
    (void)self;
    if (count && !cursor) {
        ++cursor;
        ++n;
        *out = text_format;
    }
    if (fetched)
        *fetched = n;
    return (HRESULT)(n == count ? S_OK : S_FALSE);
}

static STDMETHODIMP enum_skip(LPENUMFORMATETC self, ULONG count)
{
    (void)self;
    if (!count)
        return S_OK;
    if (cursor)
        return (HRESULT)S_FALSE;
    cursor = 1;
    return (HRESULT)(count == 1 ? S_OK : S_FALSE);
}

static STDMETHODIMP enum_reset(LPENUMFORMATETC self)
{ (void)self; cursor = 0; return S_OK; }
static STDMETHODIMP enum_clone(LPENUMFORMATETC self, LPENUMFORMATETC FAR *out)
{ (void)self; *out = 0; return (HRESULT)E_NOTIMPL; }

static IEnumFORMATETCVtbl enum_vt = {
    enum_query, enum_add, enum_release, enum_next, enum_skip, enum_reset, enum_clone
};
static IEnumFORMATETC enumerator = {&enum_vt};

static STDMETHODIMP_(ULONG) data_add(LPDATAOBJECT self)
{ (void)self; return ++data_refs; }
static STDMETHODIMP_(ULONG) data_release(LPDATAOBJECT self)
{ (void)self; return data_refs ? --data_refs : 0; }

static STDMETHODIMP data_query(LPDATAOBJECT self, REFIID iid, LPVOID FAR *out)
{
    *out = 0;
    if (_fmemcmp(iid, &unknown, sizeof(IID)) && _fmemcmp(iid, &data_object, sizeof(IID)))
        return (HRESULT)E_NOINTERFACE;
    *out = self;
    data_add(self);
    return S_OK;
}

static STDMETHODIMP query_get(LPDATAOBJECT self, LPFORMATETC fmt)
{
    (void)self;
    if (fmt->cfFormat != CF_TEXT || fmt->dwAspect != DVASPECT_CONTENT)
        return (HRESULT)DV_E_FORMATETC;
    return (HRESULT)(fmt->tymed & TYMED_HGLOBAL ? S_OK : DV_E_TYMED);
}

static STDMETHODIMP get_data(LPDATAOBJECT self, LPFORMATETC fmt, LPSTGMEDIUM medium)
{
    HGLOBAL handle;
    LPSTR buffer;
    HRESULT status = query_get(self, fmt);
    ++requests;
    memset(medium, 0, sizeof(*medium));
    if (status)
        return status;
    handle = GlobalAlloc(GMEM_MOVEABLE, sizeof(text));
    if (!handle)
        return (HRESULT)E_OUTOFMEMORY;
    buffer = GlobalLock(handle);
    if (!buffer) {
        GlobalFree(handle);
        return (HRESULT)E_OUTOFMEMORY;
    }
    _fmemcpy(buffer, text, sizeof(text));
    GlobalUnlock(handle);
    medium->tymed = TYMED_HGLOBAL;
    medium->u.hGlobal = handle;
    return S_OK;
}

static STDMETHODIMP get_here(LPDATAOBJECT self, LPFORMATETC fmt, LPSTGMEDIUM medium)
{ (void)self; (void)fmt; (void)medium; return (HRESULT)E_NOTIMPL; }
static STDMETHODIMP canonical(LPDATAOBJECT self, LPFORMATETC in, LPFORMATETC out)
{ (void)self; (void)in; out->ptd = 0; return (HRESULT)E_NOTIMPL; }
static STDMETHODIMP set_data(LPDATAOBJECT self, LPFORMATETC fmt, LPSTGMEDIUM med, BOOL give)
{ (void)self; (void)fmt; (void)med; (void)give; return (HRESULT)E_NOTIMPL; }

static STDMETHODIMP formats(LPDATAOBJECT self, DWORD direction, LPENUMFORMATETC FAR *out)
{
    (void)self;
    ++enums;
    *out = 0;
    if (direction != DATADIR_GET)
        return (HRESULT)E_NOTIMPL;
    *out = &enumerator;
    cursor = 0;
    ++enum_refs;
    return S_OK;
}

static STDMETHODIMP advise(LPDATAOBJECT self, LPFORMATETC fmt, DWORD flags,
                           LPADVISESINK sink, DWORD FAR *out)
{ (void)self; (void)fmt; (void)flags; (void)sink; *out = 0; return (HRESULT)OLE_E_ADVISENOTSUPPORTED; }
static STDMETHODIMP unadvise(LPDATAOBJECT self, DWORD cookie)
{ (void)self; (void)cookie; return (HRESULT)OLE_E_ADVISENOTSUPPORTED; }
static STDMETHODIMP enum_advise(LPDATAOBJECT self, LPENUMSTATDATA FAR *out)
{ (void)self; *out = 0; return (HRESULT)OLE_E_ADVISENOTSUPPORTED; }

static IDataObjectVtbl data_vt = {
    data_query, data_add, data_release, get_data, get_here, query_get, canonical,
    set_data, formats, advise, unadvise, enum_advise
};
static IDataObject provider = {&data_vt};

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[116];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL");
    LPDATAOBJECT object = 0;
    FORMATETC fmt = text_format;
    STGMEDIUM medium;
    HFILE log;
    Init init;
    Uninit uninit;
    SetClip set;
    GetClip get;
    FlushClip flush;
    IsCurrent current;
    FreeMedium free_medium;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    set = (SetClip)GetProcAddress(ole, MAKEINTRESOURCE(49));
    get = (GetClip)GetProcAddress(ole, MAKEINTRESOURCE(50));
    flush = (FlushClip)GetProcAddress(ole, MAKEINTRESOURCE(76));
    current = (IsCurrent)GetProcAddress(ole, MAKEINTRESOURCE(77));
    free_medium = (FreeMedium)GetProcAddress(ole, MAKEINTRESOURCE(32));
    if (!init || !uninit || !set || !get || !flush || !current || !free_medium)
        return 2;
    log = _lcreat("C:\\CLIPOBJ.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    report(log, "Set before OLE init", (DWORD)set(&provider));
    report(log, "OleInitialize", (DWORD)init(0));
    report(log, "Set provider", (DWORD)set(&provider));
    report(log, "refs after Set", data_refs);
    report(log, "enums after Set", enums);
    report(log, "render requests after Set", requests);
    report(log, "IsCurrent with provider", (DWORD)current(&provider));
    report(log, "Get same task", (DWORD)get(&object));
    report(log, "Get returns provider", object == &provider);
    report(log, "provider refs with result live", data_refs);
    if (object) {
        report(log, "QueryGetData", (DWORD)object->lpVtbl->QueryGetData(object, &fmt));
        if (object->lpVtbl->GetData(object, &fmt, &medium) == S_OK) {
            LPCSTR buffer = GlobalLock(medium.u.hGlobal);
            report(log, "GetData contains text", buffer && !_fstrcmp(buffer, text));
            if (buffer)
                GlobalUnlock(medium.u.hGlobal);
            free_medium(&medium);
        }
        object->lpVtbl->Release(object);
    }
    report(log, "Flush", (DWORD)flush());
    report(log, "refs after Flush", data_refs);
    report(log, "requests after Flush", requests);
    report(log, "IsCurrent after Flush", (DWORD)current(&provider));
    report(log, "Set NULL", (DWORD)set(0));
    report(log, "refs after Set NULL", data_refs);
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
