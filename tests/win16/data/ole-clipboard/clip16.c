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


static const char marker[] = "authored Win16 clipboard marker";

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[80];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}




static void inspect_data_object(HFILE log, DataObject value)
{
    LPDATAOBJECT object = (LPDATAOBJECT)value;
    FORMATETC format, canonical;
    IEnumSTATDATA FAR *advises;
    LPENUMFORMATETC clone;
    DWORD connection;
    STGMEDIUM medium;
    LPENUMFORMATETC enumerator;
    ULONG fetched;
    DWORD status;
    char FAR *bytes;
    char line[120];
    int length;

    format.cfFormat = CF_TEXT;
    format.ptd = 0;
    format.dwAspect = DVASPECT_CONTENT;
    format.lindex = -1;
    format.tymed = TYMED_HGLOBAL;
    report(log, "  QueryGetData(CF_TEXT)",
           (DWORD)object->lpVtbl->QueryGetData(object, &format));
    format.cfFormat = CF_DIB;
    report(log, "  QueryGetData(CF_DIB)",
           (DWORD)object->lpVtbl->QueryGetData(object, &format));
    format.cfFormat = CF_TEXT;
    _fmemset(&medium, 0x11, sizeof(medium));
    status = (DWORD)object->lpVtbl->GetData(object, &format, &medium);
    length = wsprintf(line, "  GetData(CF_TEXT) %08lX tymed %08lX\r\n",
                      status, medium.tymed);
    _lwrite(log, line, length);
    if (status == 0 && medium.tymed == TYMED_HGLOBAL) {
        bytes = GlobalLock(medium.u.hGlobal);
        report(log, "  GetData retrieves marker",
               bytes && _fmemcmp(bytes, marker, sizeof(marker)) == 0);
        if (bytes)
            GlobalUnlock(medium.u.hGlobal);
    }

    format.tymed = TYMED_FILE;
    report(log, "  QueryGetData(CF_TEXT, file)",
           (DWORD)object->lpVtbl->QueryGetData(object, &format));
    format.tymed = TYMED_HGLOBAL;
    format.dwAspect = DVASPECT_ICON;
    report(log, "  QueryGetData(CF_TEXT, icon)",
           (DWORD)object->lpVtbl->QueryGetData(object, &format));
    format.dwAspect = DVASPECT_CONTENT;
    format.lindex = 0;
    report(log, "  QueryGetData(CF_TEXT, index 0)",
           (DWORD)object->lpVtbl->QueryGetData(object, &format));
    format.lindex = -1;
    _fmemset(&canonical, 0x11, sizeof(canonical));
    report(log, "  GetCanonicalFormatEtc(CF_TEXT)",
           (DWORD)object->lpVtbl->GetCanonicalFormatEtc(object, &format, &canonical));
    length = wsprintf(line, "  canonical fields %u %u %lu %ld %lu\r\n",
                      canonical.cfFormat, canonical.ptd != 0,
                      canonical.dwAspect, canonical.lindex, canonical.tymed);
    _lwrite(log, line, length);
    _fmemset(&medium, 0, sizeof(medium));
    medium.tymed = TYMED_HGLOBAL;
    medium.u.hGlobal = GlobalAlloc(GMEM_MOVEABLE, 64);
    if (medium.u.hGlobal != 0) {
        report(log, "  GetDataHere(CF_TEXT)",
               (DWORD)object->lpVtbl->GetDataHere(object, &format, &medium));
        bytes = GlobalLock(medium.u.hGlobal);
        report(log, "  GetDataHere copies marker",
               bytes && _fmemcmp(bytes, marker, sizeof(marker)) == 0);
        if (bytes)
            GlobalUnlock(medium.u.hGlobal);
        report(log, "  SetData(CF_TEXT)",
               (DWORD)object->lpVtbl->SetData(object, &format, &medium, FALSE));
        GlobalFree(medium.u.hGlobal);
    }
    connection = 99;
    report(log, "  DAdvise(null)",
           (DWORD)object->lpVtbl->DAdvise(object, &format, 0, 0, &connection));
    report(log, "  DUnadvise(1)", (DWORD)object->lpVtbl->DUnadvise(object, 1));
    advises = 0;
    report(log, "  EnumDAdvise", (DWORD)object->lpVtbl->EnumDAdvise(object, &advises));
    if (advises != 0)
        advises->lpVtbl->Release(advises);

    enumerator = 0;
    status = (DWORD)object->lpVtbl->EnumFormatEtc(object, DATADIR_GET, &enumerator);
    report(log, "  EnumFormatEtc(GET)", status);
    if (status == 0 && enumerator != 0) {
        fetched = 99;
        _fmemset(&format, 0x11, sizeof(format));
        status = (DWORD)enumerator->lpVtbl->Next(enumerator, 1, &format, &fetched);
        length = wsprintf(line, "  Next %08lX fetched %lu format %u\r\n",
                          status, fetched, format.cfFormat);
        _lwrite(log, line, length);
        clone = 0;
        report(log, "  Clone at cursor", (DWORD)enumerator->lpVtbl->Clone(enumerator, &clone));
        if (clone != 0) {
            fetched = 99;
            _fmemset(&format, 0x11, sizeof(format));
            status = (DWORD)clone->lpVtbl->Next(clone, 1, &format, &fetched);
            length = wsprintf(line, "  Clone Next %08lX fetched %lu format %u\r\n",
                              status, fetched, format.cfFormat);
            _lwrite(log, line, length);
            clone->lpVtbl->Release(clone);
        }
        report(log, "  Reset", (DWORD)enumerator->lpVtbl->Reset(enumerator));
        report(log, "  Skip 1", (DWORD)enumerator->lpVtbl->Skip(enumerator, 1));
        report(log, "  Skip 100", (DWORD)enumerator->lpVtbl->Skip(enumerator, 100));
        enumerator->lpVtbl->Reset(enumerator);
        { unsigned i;
        for (i = 0; i < 8; ++i) {
            fetched = 99;
            _fmemset(&format, 0x11, sizeof(format));
            status = (DWORD)enumerator->lpVtbl->Next(enumerator, 1, &format, &fetched);
            length = wsprintf(line, "  List Next %08lX fetched %lu format %u\r\n",
                              status, fetched, format.cfFormat);
            _lwrite(log, line, length);
            if (status != 0 || !fetched || format.cfFormat == 0)
                break;
            if (format.cfFormat == 13)
                break;
        }
        }
        enumerator->lpVtbl->Release(enumerator);
    }
    enumerator = 0;
    report(log, "  EnumFormatEtc(SET)",
           (DWORD)object->lpVtbl->EnumFormatEtc(object, DATADIR_SET, &enumerator));
    if (enumerator != 0)
        enumerator->lpVtbl->Release(enumerator);
    report(log, "  release", object->lpVtbl->Release(object));
}

static void report_get(HFILE log, LPCSTR name, GetClipboard get)
{
    char line[96];
    DataObject marker = (DataObject)0x22221111UL;
    DataObject value = marker;
    DWORD status = get(&value);
    unsigned output = value == marker ? 0 : (value == 0 ? 1 : 2);
    int length = wsprintf(line, "%s %08lX %u\r\n", name, status, output);
    _lwrite(log, line, length);
    if (status == 0 && output == 2)
        inspect_data_object(log, value);
}

static int child_probe(Initialize initialize, Uninitialize uninitialize,
                       Flush flush, GetClipboard get)
{
    HFILE log = _lcreat("C:\\CLPCH.TXT", 0);
    if (log == HFILE_ERROR)
        return 13;
    report(log, "child sees CF_TEXT", IsClipboardFormatAvailable(CF_TEXT));
    report(log, "child before initialization", flush());
    report_get(log, "child GetClipboard before initialization", get);
    report(log, "child OleInitialize", initialize(0));
    report(log, "child after OleInitialize", flush());
    report_get(log, "child GetClipboard after OleInitialize", get);
    uninitialize();
    report(log, "child after OleUninitialize", flush());
    _lwrite(log, "child done\r\n", 12);
    _lclose(log);
    return 0;
}

static BOOL collect_child(HFILE log)
{
    DWORD start;
    if (WinExec("C:\\CLIP16.EXE child", SW_HIDE) < 32)
        return FALSE;
    start = GetTickCount();
    do {
        HFILE child;
        Yield();
        child = _lopen("C:\\CLPCH.TXT", OF_READ | OF_SHARE_DENY_NONE);
        if (child != HFILE_ERROR) {
            char text[2048];
            UINT length = _lread(child, text, sizeof(text) - 1);
            _lclose(child);
            if (length < sizeof(text)) {
                text[length] = 0;
                if (strstr(text, "child done\r\n")) {
                    _lwrite(log, text, length);
                    return TRUE;
                }
            }
        }
    } while (GetTickCount() - start < 10000UL);
    return FALSE;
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
    if (lstrcmp(cmd, "child") == 0) {
        int result = child_probe(initialize, uninitialize, flush, get);
        FreeLibrary(library);
        return result;
    }
    owner = CreateWindow("STATIC", "", WS_POPUP, 0, 0, 0, 0, 0, 0,
                         instance, 0);
    if (!owner || !OpenClipboard(owner))
        return 4;
    if (!EmptyClipboard() || !CloseClipboard())
        return 5;
    log = _lcreat("C:\\CLP16.TXT", 0);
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
    report(log, "after CoUninitialize", flush());
    FreeLibrary(compobj);
    report(log, "initialize", initialize(0));
    report(log, "initialized empty", flush());
    report_get(log, "GetClipboard initialized empty", get);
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
    if (!collect_child(log))
        return 14;
    if (!OpenClipboard(owner))
        return 10;
    text = GetClipboardData(CF_TEXT);
    bytes = GlobalLock(text);
    report(log, "CF_TEXT preserved",
           bytes && _fmemcmp(bytes, marker, sizeof(marker)) == 0);
    if (bytes)
        GlobalUnlock(text);
    report(log, "while open", flush());
    CloseClipboard();
    uninitialize();
    report(log, "uninitialized CF_TEXT", flush());
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    DestroyWindow(owner);
    FreeLibrary(library);
    return 0;
}
