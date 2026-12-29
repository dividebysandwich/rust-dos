#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static void report(HANDLE log, const char *name, DWORD result)
{
    char line[160];
    DWORD written;
    int length = wsprintfA(line, "%s %08lX\r\n", name, result);
    WriteFile(log, line, length, &written, 0);
}

static HANDLE logfile(const char *name)
{
    return CreateFileA(name, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                       0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
}

static HGLOBAL publish(HWND owner, UINT format, UINT flags, const char *text, int empty)
{
    HGLOBAL h;
    char *bytes;
    if (!OpenClipboard(owner))
        return 0;
    if (empty)
        EmptyClipboard();
    h = GlobalAlloc(flags, lstrlenA(text) + 1);
    bytes = GlobalLock(h);
    if (!bytes) {
        CloseClipboard();
        return 0;
    }
    lstrcpyA(bytes, text);
    GlobalUnlock(h);
    if (!SetClipboardData(format, h)) {
        GlobalFree(h);
        h = 0;
    }
    CloseClipboard();
    return h;
}

static void read_text(HANDLE log, HWND owner, UINT format, const char *expected)
{
    HGLOBAL first, second;
    const char *bytes;
    if (!OpenClipboard(owner)) {
        report(log, "reader could not open clipboard", 1);
        return;
    }
    first = GetClipboardData(format);
    second = GetClipboardData(format);
    report(log, "reader found handle", first != 0);
    report(log, "repeated read returns same handle", first != 0 && first == second);
    bytes = GlobalLock(first);
    report(log, "read marker", bytes && lstrcmpA(bytes, expected) == 0);
    if (bytes)
        GlobalUnlock(first);
    CloseClipboard();
}

static void child_log(HANDLE log, const char *prog, const char *path)
{
    DWORD start;
    if (WinExec(prog, SW_HIDE) < 32)
        return;
    start = GetTickCount();
    do {
        HANDLE file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                  0, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, 0);
        if (file != INVALID_HANDLE_VALUE) {
            char buffer[512];
            DWORD count, written;
            if (ReadFile(file, buffer, sizeof(buffer), &count, 0) && count >= 12
                && buffer[count - 12] == 'c' && buffer[count - 3] == 'e') {
                WriteFile(log, buffer, count, &written, 0);
                CloseHandle(file);
                return;
            }
            CloseHandle(file);
        }
        Sleep(25);
    } while (GetTickCount() - start < 10000UL);
}

void __cdecl entry(void)
{
    const char *cmd = GetCommandLineA();
    HANDLE log;
    HWND owner = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 0, 0,
                                  0, 0, GetModuleHandleA(0), 0);
    HGLOBAL first, second;
    DWORD out;
    while (*cmd && *cmd != ' ')
        ++cmd;
    if (*cmd)
        ++cmd;
    if (lstrcmpiA(cmd, "set") == 0) {
        log = logfile("C:\\W32SET.TXT");
        report(log, "child publishes", publish(owner, CF_TEXT, GMEM_MOVEABLE, "from a child", 1) != 0);
        CloseHandle(log);
        ExitProcess(0);
    }
    log = logfile("C:\\CLP32.TXT");
    first = publish(owner, CF_TEXT, GMEM_MOVEABLE, "first", 1);
    report(log, "Set returns a handle", first != 0);
    if (OpenClipboard(owner)) {
        report(log, "publisher reads original handle", GetClipboardData(CF_TEXT) == first);
        CloseClipboard();
    }
    read_text(log, owner, CF_TEXT, "first");
    second = publish(owner, CF_TEXT, GMEM_MOVEABLE, "second", 0);
    report(log, "replacement accepted", second != 0);
    report(log, "size of replaced original", (DWORD)GlobalSize(first));
    if (OpenClipboard(owner)) {
        EmptyClipboard();
        report(log, "size of emptied original", (DWORD)GlobalSize(second));
        CloseClipboard();
    }

    first = publish(owner, CF_TEXT, GMEM_MOVEABLE, "copies", 1);
    if (OpenClipboard(owner)) {
        HGLOBAL read_a = GetClipboardData(CF_TEXT);
        HGLOBAL read_b = GetClipboardData(CF_TEXT);
        report(log, "read copy size before closure", (DWORD)GlobalSize(read_a));
        report(log, "copies are distinct", read_a != read_b);
        report(log, "caller can free second copy", GlobalFree(read_b) == 0);
        CloseClipboard();
        report(log, "read copy size after closure", (DWORD)GlobalSize(read_a));
        if (OpenClipboard(owner)) {
            EmptyClipboard();
            report(log, "read copy size after clearing", (DWORD)GlobalSize(read_a));
            CloseClipboard();
        }
        report(log, "source size after clearing", (DWORD)GlobalSize(first));
    }

    first = publish(owner, CF_TEXT, GMEM_FIXED, "fixed", 1);
    report(log, "fixed handle accepted", first != 0);
    if (first) {
        read_text(log, owner, CF_TEXT, "fixed");
        if (OpenClipboard(owner)) {
            EmptyClipboard();
            report(log, "size of emptied fixed source", (DWORD)GlobalSize(first));
            CloseClipboard();
        }
    }

    if (WinExec("C:\\CLP32.EXE set", SW_HIDE) >= 32) {
        DWORD start = GetTickCount();
        while (GetFileAttributesA("C:\\W32SET.TXT") == 0xFFFFFFFFUL
               && GetTickCount() - start < 10000UL) {
            Sleep(30);
        }
        Sleep(100);
        read_text(log, owner, CF_TEXT, "from a child");
    }
    publish(owner, CF_TEXT, GMEM_MOVEABLE, "from win32", 1);
    child_log(log, "C:\\CLP16MIX.EXE read", "C:\\W16READ.TXT");
    child_log(log, "C:\\CLP16MIX.EXE send", "C:\\W16SEND.TXT");
    if (OpenClipboard(owner)) {
        HGLOBAL mixed_a = GetClipboardData(CF_TEXT);
        HGLOBAL mixed_b = GetClipboardData(CF_TEXT);
        const char *bytes = GlobalLock(mixed_a);
        report(log, "Win32 reads exited Win16 publisher", bytes && lstrcmpA(bytes, "from win16") == 0);
        if (bytes)
            GlobalUnlock(mixed_a);
        report(log, "Win32 gets distinct copies of Win16 text", mixed_a && mixed_b && mixed_a != mixed_b);
        report(log, "Win32 can free a copy of Win16 text", GlobalFree(mixed_b) == 0);
        CloseClipboard();
        report(log, "Win32 converted copy size after closure", (DWORD)GlobalSize(mixed_a));
    }
    WriteFile(log, "done\r\n", 6, &out, 0);
    CloseHandle(log);
    DestroyWindow(owner);
    ExitProcess(0);
}
