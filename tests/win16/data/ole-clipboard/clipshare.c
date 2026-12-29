#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>
#include <dvobj.h>

typedef DWORD (FAR PASCAL *Init)(void FAR *);
typedef DWORD (FAR PASCAL *GetClip)(LPDATAOBJECT FAR *);
typedef void (FAR PASCAL *Uninit)(void);

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[120];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static HGLOBAL publish(LPCSTR text)
{
    HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, lstrlen(text) + 1);
    char FAR *p = GlobalLock(h);
    if (!p)
        return 0;
    lstrcpy(p, text);
    GlobalUnlock(h);
    if (SetClipboardData(CF_TEXT, h))
        return h;
    GlobalFree(h);
    return 0;
}

static void inspect(HFILE log, LPDATAOBJECT object)
{
    FORMATETC fmt;
    STGMEDIUM medium;
    DWORD result;
    LPENUMFORMATETC formats = 0;
    char FAR *text;

    memset(&fmt, 0, sizeof(fmt));
    fmt.cfFormat = CF_TEXT;
    fmt.dwAspect = DVASPECT_CONTENT;
    fmt.lindex = -1;
    fmt.tymed = TYMED_HGLOBAL;
    report(log, "QueryGetData", (DWORD)object->lpVtbl->QueryGetData(object, &fmt));
    memset(&medium, 0, sizeof(medium));
    result = (DWORD)object->lpVtbl->GetData(object, &fmt, &medium);
    report(log, "GetData", result);
    if (result == 0) {
        text = GlobalLock(medium.u.hGlobal);
        report(log, "text (1 first, 2 second)", text == 0 ? 0
               : (lstrcmp(text, "first") == 0 ? 1
               : (lstrcmp(text, "second") == 0 ? 2 : 3)));
        if (text)
            GlobalUnlock(medium.u.hGlobal);
        GlobalFree(medium.u.hGlobal);
    }
    medium.tymed = TYMED_HGLOBAL;
    medium.u.hGlobal = GlobalAlloc(GMEM_MOVEABLE, 64);
    report(log, "GetDataHere", (DWORD)object->lpVtbl->GetDataHere(object, &fmt, &medium));
    GlobalFree(medium.u.hGlobal);
    report(log, "EnumFormatEtc", (DWORD)object->lpVtbl->EnumFormatEtc(object, DATADIR_GET, &formats));
    if (formats)
        formats->lpVtbl->Release(formats);
}

static BOOL collect(HFILE log, LPCSTR command, LPCSTR file)
{
    DWORD start;
    if (command && WinExec(command, SW_HIDE) < 32)
        return FALSE;
    start = GetTickCount();
    do {
        HFILE child;
        Yield();
        child = _lopen(file, OF_READ | OF_SHARE_DENY_NONE);
        if (child != HFILE_ERROR) {
            char text[1024];
            UINT length = _lread(child, text, sizeof(text) - 1);
            _lclose(child);
            if (length < sizeof(text)) {
                text[length] = 0;
                if (strstr(text, "child complete\r\n")) {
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
    HINSTANCE ole = LoadLibrary("OLE2.DLL");
    LPDATAOBJECT retained = 0, queried = 0;
    HFILE log;
    HWND owner;
    DWORD result;
    Init init;
    GetClip get;
    Uninit uninit;
    (void)previous;
    (void)show;
    if (ole < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    get = (GetClip)GetProcAddress(ole, MAKEINTRESOURCE(50));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    owner = CreateWindow("STATIC", "", WS_POPUP, 0, 0, 0, 0, 0, 0,
                         instance, 0);
    if (!init || !get || !uninit || !owner)
        return 2;
    if (lstrcmp(cmd, "locked") == 0) {
        log = _lcreat("C:\\LOCKED.TXT", 0);
        result = OpenClipboard(owner);
        report(log, "child raw open", result);
        if (result)
            CloseClipboard();
        report(log, "child initialize", init(0));
        queried = (LPDATAOBJECT)0x11112222UL;
        result = get(&queried);
        report(log, "child GetClipboard under lock", result);
        report(log, "child lock failure clears output", queried == 0);
        if (result == 0 && queried) {
            inspect(log, queried);
            queried->lpVtbl->Release(queried);
        }
        uninit();
        _lwrite(log, "child complete\r\n", 16);
    } else if (lstrcmp(cmd, "hold") == 0) {
        DWORD start;
        HFILE release;
        log = _lcreat("C:\\HELD.TXT", 0);
        result = OpenClipboard(owner);
        report(log, "child holds clipboard", result);
        _lwrite(log, "child complete\r\n", 16);
        _lclose(log);
        start = GetTickCount();
        do {
            Yield();
            release = _lopen("C:\\REL.TXT", OF_READ | OF_SHARE_DENY_NONE);
            if (release != HFILE_ERROR) {
                _lclose(release);
                break;
            }
        } while (GetTickCount() - start < 10000UL);
        CloseClipboard();
        log = _lcreat("C:\\CLOSED.TXT", 0);
        _lwrite(log, "child complete\r\n", 16);
    } else if (lstrcmp(cmd, "replace") == 0) {
        log = _lcreat("C:\\REPLACE.TXT", 0);
        report(log, "child opens", OpenClipboard(owner));
        report(log, "child publishes without emptying", publish("second") != 0);
        report(log, "child remains a non-owner", GetClipboardOwner() != owner);
        report(log, "child takes ownership", EmptyClipboard());
        report(log, "child publishes after emptying", publish("second") != 0);
        CloseClipboard();
        _lwrite(log, "child complete\r\n", 16);
    } else {
        log = _lcreat("C:\\CLPSHR.TXT", 0);
        report(log, "parent initialize", init(0));
        if (!OpenClipboard(owner) || !EmptyClipboard() || !publish("first"))
            return 3;
        CloseClipboard();
        report(log, "parent GetClipboard", get(&retained));
        if (retained) {
            inspect(log, retained);
            if (!OpenClipboard(owner))
                return 4;
            result = get(&queried);
            report(log, "GetClipboard while caller holds lock", result);
            if (result == 0 && queried)
                queried->lpVtbl->Release(queried);
            if (!collect(log, "C:\\CLPSHR.EXE locked", "C:\\LOCKED.TXT"))
                return 5;
            CloseClipboard();
            if (!collect(log, "C:\\CLPSHR.EXE hold", "C:\\HELD.TXT"))
                return 7;
            report(log, "parent retained object while child holds lock", 0);
            inspect(log, retained);
            _lclose(_lcreat("C:\\REL.TXT", 0));
            if (!collect(log, 0, "C:\\CLOSED.TXT"))
                return 8;
            if (!collect(log, "C:\\CLPSHR.EXE replace", "C:\\REPLACE.TXT"))
                return 6;
            report(log, "parent retained object after replacement", 0);
            inspect(log, retained);
            retained->lpVtbl->Release(retained);
        }
        uninit();
        _lwrite(log, "done\r\n", 6);
    }
    _lclose(log);
    DestroyWindow(owner);
    FreeLibrary(ole);
    return 0;
}
