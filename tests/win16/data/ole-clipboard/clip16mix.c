#include <windows.h>
#include <string.h>

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[120];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HWND owner = CreateWindow("STATIC", "", WS_POPUP, 0, 0, 0, 0, 0, 0,
                              instance, 0);
    HGLOBAL h, second;
    HFILE log;
    char FAR *bytes;
    (void)previous;
    (void)show;
    if (!owner || !OpenClipboard(owner))
        return 2;
    if (lstrcmp(cmd, "read") == 0) {
        log = _lcreat("C:\\W16READ.TXT", 0);
        h = GetClipboardData(CF_TEXT);
        second = GetClipboardData(CF_TEXT);
        report(log, "Win16 receives stable raw handle", h != 0 && h == second);
        bytes = GlobalLock(h);
        report(log, "Win16 reads Win32 publisher text",
               bytes && lstrcmp(bytes, "from win32") == 0);
        if (bytes)
            GlobalUnlock(h);
        report(log, "Win16 reports ANSI", IsClipboardFormatAvailable(CF_TEXT));
        report(log, "Win16 reports OEM", IsClipboardFormatAvailable(CF_OEMTEXT));
        report(log, "Win16 reports locale", IsClipboardFormatAvailable(16));
        h = GetClipboardData(16);
        bytes = GlobalLock(h);
        if (bytes)
            report(log, "Win16 raw locale DWORD", *(DWORD FAR *)bytes);
        if (bytes)
            GlobalUnlock(h);
    } else {
        static const char marker[] = "from win16";
        log = _lcreat("C:\\W16SEND.TXT", 0);
        if (!EmptyClipboard())
            return 3;
        h = GlobalAlloc(GMEM_MOVEABLE, sizeof(marker));
        bytes = GlobalLock(h);
        if (!bytes)
            return 4;
        _fmemcpy(bytes, marker, sizeof(marker));
        GlobalUnlock(h);
        report(log, "Win16 publishes original handle",
               SetClipboardData(CF_TEXT, h) == h);
    }
    CloseClipboard();
    _lwrite(log, "child done\r\n", 12);
    _lclose(log);
    DestroyWindow(owner);
    return 0;
}
