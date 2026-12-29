#include <windows.h>
#include <string.h>

typedef DWORD (FAR PASCAL *Initialize)(void FAR *);
typedef void (FAR PASCAL *Uninitialize)(void);
typedef DWORD (FAR PASCAL *Flush)(void);

static const char marker[] = "authored Win16 clipboard marker";

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[80];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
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
    HFILE log;
    (void)previous;
    (void)cmd;
    (void)show;

    library = LoadLibrary("OLE2.DLL");
    if (library < 32)
        return 2;
    initialize = (Initialize)GetProcAddress(library, MAKEINTRESOURCE(2));
    uninitialize = (Uninitialize)GetProcAddress(library, MAKEINTRESOURCE(3));
    flush = (Flush)GetProcAddress(library, MAKEINTRESOURCE(76));
    if (!initialize || !uninitialize || !flush)
        return 3;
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
    co_uninitialize();
    report(log, "after CoUninitialize", flush());
    FreeLibrary(compobj);
    report(log, "initialize", initialize(0));
    report(log, "initialized empty", flush());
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
