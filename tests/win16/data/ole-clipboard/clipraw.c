#include <windows.h>
#include <string.h>

static const char marker[] = "authored Win16 clipboard marker";

static void report(HFILE log, LPCSTR name, WORD value)
{
    char line[80];
    int length = wsprintf(line, "%s %u\r\n", name, value);
    _lwrite(log, line, length);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HFILE log;
    HWND owner;
    HGLOBAL text, received;
    char FAR *bytes;
    (void)previous;
    (void)cmd;
    (void)show;
    log = _lcreat("C:\\CLPRAW.TXT", 0);
    if (log == HFILE_ERROR)
        return 2;
    owner = CreateWindow("STATIC", "", WS_POPUP, 0, 0, 0, 0, 0, 0,
                         instance, 0);
    text = GlobalAlloc(GMEM_MOVEABLE, sizeof(marker));
    bytes = GlobalLock(text);
    if (!owner || !bytes)
        return 3;
    _fmemcpy(bytes, marker, sizeof(marker));
    GlobalUnlock(text);

    report(log, "set while closed", SetClipboardData(CF_TEXT, text) != 0);
    if (!OpenClipboard(owner) || !EmptyClipboard())
        return 4;
    report(log, "set returns original", SetClipboardData(CF_TEXT, text) == text);
    received = GetClipboardData(CF_TEXT);
    report(log, "get returns original", received == text);
    bytes = GlobalLock(received);
    report(log, "get returns marker",
           bytes && _fmemcmp(bytes, marker, sizeof(marker)) == 0);
    if (bytes)
        GlobalUnlock(received);
    CloseClipboard();
    report(log, "get while closed", GetClipboardData(CF_TEXT) != 0);
    if (!OpenClipboard(owner) || !EmptyClipboard())
        return 5;
    report(log, "empty frees original", GlobalSize(text) == 0);
    report(log, "empty removes format", !IsClipboardFormatAvailable(CF_TEXT));
    CloseClipboard();

    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    DestroyWindow(owner);
    return 0;
}
