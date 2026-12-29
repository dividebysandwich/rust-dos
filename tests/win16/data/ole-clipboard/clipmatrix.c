#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>
#include <dvobj.h>

typedef DWORD (FAR PASCAL *Initialize)(void FAR *);
typedef void (FAR PASCAL *Uninitialize)(void);
typedef DWORD (FAR PASCAL *Flush)(void);
typedef void FAR *DataObject;
typedef DWORD (FAR PASCAL *GetClipboard)(DataObject FAR *);


static const char marker[] =
    "caf\xE9" " with an authored clipboard marker long enough to exceed the "
    "Win16 global allocator's minimum allocation in the small-buffer case.";

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[80];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}




static void report_fields(HFILE log, LPCSTR name, FORMATETC FAR *fmt)
{
    char line[120];
    int length = wsprintf(line, "%s %u %u %lu %ld %lu\r\n",
                          name, fmt->cfFormat, fmt->ptd != 0,
                          fmt->dwAspect, fmt->lindex, fmt->tymed);
    _lwrite(log, line, length);
}

static void io_case(HFILE log, LPDATAOBJECT obj, LPCSTR label, FORMATETC FAR *fmt,
                    DWORD medium_type, UINT bytes, UINT flags, BOOL have_handle)
{
    STGMEDIUM medium;
    HGLOBAL h = 0;
    DWORD status;
    char FAR *text;

    memset(&medium, 0x11, sizeof(medium));
    status = (DWORD)obj->lpVtbl->GetData(obj, fmt, &medium);
    report(log, label, status);
    report(log, "  GetData output type", medium.tymed);
    report(log, "  GetData leaves handle marker", medium.u.hGlobal == 0x1111);
    report(log, "  GetData leaves release marker", (DWORD)medium.pUnkForRelease == 0x11111111UL);
    if (status != 0) {
        char line[120];
        const unsigned char *b = (const unsigned char *)&medium;
        int n = wsprintf(line, "  failure medium %u: %02X%02X%02X%02X %02X%02X%02X%02X %02X%02X%02X%02X\r\n",
                         sizeof(medium), b[0], b[1], b[2], b[3],
                         b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11]);
        _lwrite(log, line, n);
    }
    if (status == 0 && medium.tymed == TYMED_HGLOBAL) {
        report(log, "  data size", GlobalSize(medium.u.hGlobal));
        text = GlobalLock(medium.u.hGlobal);
        report(log, "  first byte", text ? (unsigned char)text[0] : 0);
        report(log, "  fourth byte", text ? (unsigned char)text[3] : 0);
        if (text)
            GlobalUnlock(medium.u.hGlobal);
        if (!medium.pUnkForRelease)
            GlobalFree(medium.u.hGlobal);
    }

    memset(&medium, 0, sizeof(medium));
    if (have_handle)
        h = GlobalAlloc(flags, bytes);
    medium.tymed = medium_type;
    medium.u.hGlobal = h;
    status = (DWORD)obj->lpVtbl->GetDataHere(obj, fmt, &medium);
    report(log, "  GetDataHere", status);
    report(log, "  GetDataHere same handle", medium.u.hGlobal == h);
    if (h) {
        report(log, "  GetDataHere result size", GlobalSize(h));
        GlobalFree(h);
    }
}

static void inspect_data_object(HFILE log, DataObject value)
{
    static const IID data_iid = { 0x10E, 0, 0, {0xC0,0,0,0,0,0,0,0x46} };
    static const IID unknown_iid = { 0, 0, 0, {0xC0,0,0,0,0,0,0,0x46} };
    static const IID other_iid = { 0x76543210, 0, 0, {0xC0,0,0,0,0,0,0,0x46} };
    LPDATAOBJECT obj = (LPDATAOBJECT)value, queried;
    DVTARGETDEVICE target;
    FORMATETC fmt, canonical, list[5];
    LPENUMFORMATETC en = 0, clone = 0;
    STGMEDIUM medium;
    ULONG fetched;
    DWORD connection;
    IEnumSTATDATA FAR *advises;
    DWORD status;
    UINT i;

    memset(&fmt, 0, sizeof(fmt));
    memset(&target, 0, sizeof(target));
    target.tdSize = sizeof(target);
    fmt.ptd = &target;
    fmt.cfFormat = CF_TEXT;
    fmt.dwAspect = DVASPECT_CONTENT;
    fmt.lindex = -1;
    fmt.tymed = TYMED_HGLOBAL;

    report(log, "QueryInterface(IDataObject)", (DWORD)obj->lpVtbl->QueryInterface(obj, &data_iid, (void FAR * FAR *)&queried));
    report(log, "  same object", obj == queried);
    if (queried)
        report(log, "  Release from QI", queried->lpVtbl->Release(queried));
    queried = 0;
    report(log, "QueryInterface(IUnknown)", (DWORD)obj->lpVtbl->QueryInterface(obj, &unknown_iid, (void FAR * FAR *)&queried));
    report(log, "  same object", obj == queried);
    if (queried)
        report(log, "  Release from QI", queried->lpVtbl->Release(queried));
    queried = (LPDATAOBJECT)0x11112222UL;
    report(log, "QueryInterface(other)", (DWORD)obj->lpVtbl->QueryInterface(obj, &other_iid, (void FAR * FAR *)&queried));
    report(log, "  zero output", queried == 0);
    report(log, "AddRef", obj->lpVtbl->AddRef(obj));
    report(log, "Release", obj->lpVtbl->Release(obj));

    memset(&canonical, 0x11, sizeof(canonical));
    report(log, "Canonical text", (DWORD)obj->lpVtbl->GetCanonicalFormatEtc(obj, &fmt, &canonical));
    report_fields(log, "  output", &canonical);
    fmt.cfFormat = CF_DIB;
    fmt.dwAspect = DVASPECT_ICON;
    fmt.lindex = 14;
    fmt.tymed = TYMED_FILE;
    memset(&canonical, 0x11, sizeof(canonical));
    report(log, "Canonical unavailable varied", (DWORD)obj->lpVtbl->GetCanonicalFormatEtc(obj, &fmt, &canonical));
    report_fields(log, "  output", &canonical);
    fmt.ptd = 0;
    fmt.cfFormat = CF_TEXT;
    fmt.dwAspect = DVASPECT_CONTENT;
    fmt.lindex = -1;
    fmt.tymed = TYMED_HGLOBAL;

    io_case(log, obj, "GetData text small buffer", &fmt, TYMED_HGLOBAL, 4, GMEM_MOVEABLE, TRUE);
    io_case(log, obj, "GetData text fixed buffer", &fmt, TYMED_HGLOBAL, 64, GMEM_FIXED, TRUE);
    io_case(log, obj, "GetData text null buffer", &fmt, TYMED_HGLOBAL, 0, GMEM_MOVEABLE, FALSE);
    io_case(log, obj, "GetData text bad medium", &fmt, TYMED_NULL, 64, GMEM_MOVEABLE, TRUE);
    fmt.dwAspect = DVASPECT_ICON;
    fmt.lindex = 14;
    fmt.tymed = TYMED_FILE;
    io_case(log, obj, "GetData text file icon index", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.dwAspect = DVASPECT_CONTENT;
    fmt.lindex = -1;
    fmt.tymed = TYMED_HGLOBAL;
    fmt.dwAspect = DVASPECT_ICON;
    io_case(log, obj, "GetData text icon only", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.dwAspect = DVASPECT_CONTENT;
    fmt.lindex = 14;
    io_case(log, obj, "GetData text index only", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.lindex = -1;
    fmt.tymed = TYMED_FILE;
    io_case(log, obj, "GetData text file only", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.tymed = TYMED_HGLOBAL | TYMED_FILE;
    io_case(log, obj, "GetData text global or file", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.tymed = TYMED_HGLOBAL;
    fmt.cfFormat = CF_OEMTEXT;
    report(log, "Query synthesized OEM", (DWORD)obj->lpVtbl->QueryGetData(obj, &fmt));
    io_case(log, obj, "GetData synthesized OEM", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.cfFormat = 16;
    report(log, "Query synthesized locale", (DWORD)obj->lpVtbl->QueryGetData(obj, &fmt));
    io_case(log, obj, "GetData synthesized locale", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    fmt.cfFormat = CF_DIB;
    io_case(log, obj, "GetData absent DIB", &fmt, TYMED_HGLOBAL, 64, GMEM_MOVEABLE, TRUE);
    io_case(log, obj, "GetData absent DIB null destination", &fmt, TYMED_HGLOBAL,
            0, GMEM_MOVEABLE, FALSE);
    io_case(log, obj, "GetData absent DIB wrong medium", &fmt, TYMED_NULL,
            0, GMEM_MOVEABLE, FALSE);
    fmt.cfFormat = CF_TEXT;

    memset(&medium, 0, sizeof(medium));
    medium.tymed = TYMED_HGLOBAL;
    medium.u.hGlobal = GlobalAlloc(GMEM_MOVEABLE, 17);
    status = (DWORD)obj->lpVtbl->SetData(obj, &fmt, &medium, TRUE);
    report(log, "SetData with transfer", status);
    report(log, "  supplied handle size", GlobalSize(medium.u.hGlobal));
    if (GlobalSize(medium.u.hGlobal))
        GlobalFree(medium.u.hGlobal);
    connection = 0x11112222UL;
    report(log, "DAdvise with output marker", (DWORD)obj->lpVtbl->DAdvise(obj, &fmt, 0, 0, &connection));
    report(log, "  connection output", connection);
    advises = (IEnumSTATDATA FAR *)0x11112222UL;
    report(log, "EnumDAdvise with output marker", (DWORD)obj->lpVtbl->EnumDAdvise(obj, &advises));
    report(log, "  advises output", (DWORD)advises);
    report(log, "DUnadvise varied connection", (DWORD)obj->lpVtbl->DUnadvise(obj, 91));

    report(log, "EnumFormatEtc", (DWORD)obj->lpVtbl->EnumFormatEtc(obj, DATADIR_GET, &en));
    if (en) {
        fetched = 0x11112222UL;
        report(log, "  Next(0)", (DWORD)en->lpVtbl->Next(en, 0, list, &fetched));
        report(log, "  Next(0) fetched", fetched);
        fetched = 0x11112222UL;
        report(log, "  Next(2,NULL fetched)", (DWORD)en->lpVtbl->Next(en, 2, list, 0));
        report(log, "  Skip(1)", (DWORD)en->lpVtbl->Skip(en, 1));
        report(log, "  Clone after skip", (DWORD)en->lpVtbl->Clone(en, &clone));
        if (clone) {
            fetched = 0;
            report(log, "  Clone Next(1)", (DWORD)clone->lpVtbl->Next(clone, 1, list, &fetched));
            if (fetched)
                report_fields(log, "  Clone target record", &list[0]);
            clone->lpVtbl->Release(clone);
        }
        report(log, "  Reset", (DWORD)en->lpVtbl->Reset(en));
        fetched = 0;
        report(log, "  Next(5)", (DWORD)en->lpVtbl->Next(en, 5, list, &fetched));
        report(log, "  Next(5) fetched", fetched);
        for (i = 0; i < fetched && i < 5; ++i)
            report_fields(log, "  record", &list[i]);
        en->lpVtbl->Release(en);
    }
    en = (LPENUMFORMATETC)0x11112222UL;
    report(log, "EnumFormatEtc SET", (DWORD)obj->lpVtbl->EnumFormatEtc(obj, DATADIR_SET, &en));
    report(log, "  SET output", (DWORD)en);
}

static void report_get(HFILE log, LPCSTR name, GetClipboard get)
{
    DataObject value = (DataObject)0x11112222UL;
    DWORD status = get(&value);
    report(log, name, status);
    report(log, "  output (0 unchanged, 1 null, 2 object)",
           value == (DataObject)0x11112222UL ? 0 : (value == 0 ? 1 : 2));
    if (status == 0 && value) {
        LPDATAOBJECT object = (LPDATAOBJECT)value;
        object->lpVtbl->Release(object);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE library, compobj;
    Initialize co_initialize;
    Uninitialize co_uninitialize;
    HWND owner;
    HGLOBAL text;
    char FAR *bytes;
    Initialize initialize;
    Uninitialize uninitialize;
    Flush flush;
    GetClipboard get;
    HFILE log;
    (void)previous;
    (void)show;

    library = LoadLibrary("OLE2.DLL");
    if (library < 32)
        return 2;
    initialize = (Initialize)GetProcAddress(library, MAKEINTRESOURCE(2));
    uninitialize = (Uninitialize)GetProcAddress(library, MAKEINTRESOURCE(3));
    flush = (Flush)GetProcAddress(library, MAKEINTRESOURCE(76));
    get = (GetClipboard)GetProcAddress(library, MAKEINTRESOURCE(50));
    if (!initialize || !uninitialize || !flush || !get)
        return 3;
    (void)cmd;
    owner = CreateWindow("STATIC", "", WS_POPUP, 0, 0, 0, 0, 0, 0,
                         instance, 0);
    if (!owner || !OpenClipboard(owner))
        return 4;
    if (!EmptyClipboard() || !CloseClipboard())
        return 5;
    log = _lcreat("C:\\CLPMAT.TXT", 0);
    if (log == HFILE_ERROR)
        return 6;

    report(log, "uninitialized empty", flush());
    report_get(log, "GetClipboard before initialization", get);
    compobj = LoadLibrary("COMPOBJ.DLL");
    if (compobj < 32)
        return 11;
    co_initialize = (Initialize)GetProcAddress(compobj, MAKEINTRESOURCE(2));
    co_uninitialize = (Uninitialize)GetProcAddress(compobj,
                                                    MAKEINTRESOURCE(3));
    if (!co_initialize || !co_uninitialize)
        return 12;
    report(log, "CoInitialize", co_initialize(0));
    report(log, "COM only empty", flush());
    report_get(log, "GetClipboard COM only empty", get);
    co_uninitialize();
    report_get(log, "GetClipboard after CoUninitialize", get);
    FreeLibrary(compobj);
    report(log, "initialize", initialize(0));
    report(log, "initialized empty", flush());
    report_get(log, "GetClipboard initialized empty", get);
    {
        DataObject value = 0;
        FORMATETC fmt;
        memset(&fmt, 0, sizeof(fmt));
        fmt.cfFormat = CF_TEXT;
        fmt.dwAspect = DVASPECT_CONTENT;
        fmt.lindex = -1;
        fmt.tymed = TYMED_HGLOBAL;
        if (get(&value) == 0 && value) {
            LPDATAOBJECT object = (LPDATAOBJECT)value;
            io_case(log, object, "GetData empty text", &fmt, TYMED_HGLOBAL,
                    0, GMEM_MOVEABLE, FALSE);
            io_case(log, object, "GetData empty text wrong medium", &fmt, TYMED_NULL,
                    0, GMEM_MOVEABLE, FALSE);
            fmt.cfFormat = CF_DIB;
            io_case(log, object, "GetData empty DIB null destination", &fmt, TYMED_HGLOBAL,
                    0, GMEM_MOVEABLE, FALSE);
            io_case(log, object, "GetData empty DIB wrong medium", &fmt, TYMED_NULL,
                    0, GMEM_MOVEABLE, FALSE);
            object->lpVtbl->Release(object);
        }
    }
    if (!OpenClipboard(owner))
        return 7;
    text = GlobalAlloc(GMEM_MOVEABLE, sizeof(marker));
    bytes = GlobalLock(text);
    if (!bytes)
        return 8;
    _fmemcpy(bytes, marker, sizeof(marker));
    GlobalUnlock(text);
    if (!SetClipboardData(CF_TEXT, text) || !CloseClipboard())
        return 9;

    report(log, "initialized CF_TEXT", flush());
    report_get(log, "GetClipboard initialized CF_TEXT", get);
    {
        DataObject value = 0;
        if (get(&value) == 0 && value) {
            LPDATAOBJECT object = (LPDATAOBJECT)value;
            inspect_data_object(log, value);
            object->lpVtbl->Release(object);
        }
    }
    if (!OpenClipboard(owner))
        return 10;
    text = GetClipboardData(CF_TEXT);
    bytes = GlobalLock(text);
    report(log, "CF_TEXT preserved",
           bytes && _fmemcmp(bytes, marker, sizeof(marker)) == 0);
    if (bytes)
        GlobalUnlock(text);
    text = GetClipboardData(16);
    bytes = GlobalLock(text);
    if (bytes) {
        report(log, "Win16 publisher raw locale DWORD", *(DWORD FAR *)bytes);
        GlobalUnlock(text);
    }
    report(log, "while open", flush());
    CloseClipboard();
    uninitialize();
    report_get(log, "GetClipboard after OleUninitialize", get);
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    DestroyWindow(owner);
    FreeLibrary(library);
    return 0;
}
