/* IME.EXE: what USER32's WINNLSGetEnableStatus, WINNLSEnableIME and
 * WINNLSGetIMEHotkey give, and the names of the Start menu's folders,
 * into C:\PRB\IME.TXT, each line with the file closed after it. Built
 * with MinGW-w64: README.md. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

static BOOL (WINAPI *enable)(HWND, BOOL);
static BOOL (WINAPI *status)(HWND);
static UINT (WINAPI *hotkey)(HWND);

static void say(const char *format, ...)
{
    char line[600];
    DWORD done;
    va_list args;
    HANDLE f = CreateFileA("C:\\PRB\\IME.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, OPEN_ALWAYS, 0, NULL);
    va_start(args, format);
    vsprintf(line, format, args);
    va_end(args);
    strcat(line, "\r\n");
    SetFilePointer(f, 0, NULL, FILE_END);
    WriteFile(f, line, strlen(line), &done, NULL);
    CloseHandle(f);
}

static void ask(const char *name, HWND hwnd)
{
    BOOL got;
    SetLastError(77);
    got = status(hwnd);
    say("status(%s) = %d, error %lu", name, got, GetLastError());
}

static void set(const char *name, HWND hwnd, BOOL on)
{
    BOOL got;
    SetLastError(77);
    got = enable(hwnd, on);
    say("enable(%s, %d) = %d, error %lu", name, on, got, GetLastError());
}

static void all(const char *name, HWND hwnd)
{
    ask(name, hwnd);
    set(name, hwnd, FALSE);
    ask(name, hwnd);
    set(name, hwnd, FALSE);
    set(name, hwnd, TRUE);
    ask(name, hwnd);
    set(name, hwnd, 5);
    ask(name, hwnd);
    set(name, hwnd, FALSE);
    ask("0", NULL);
    set(name, hwnd, TRUE);
}

static void folder(const char *name)
{
    static const char key[] =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders";
    HKEY k;
    BYTE data[300];
    char hex[600] = "";
    DWORD size = sizeof data, i;
    if (RegOpenKeyExA(HKEY_CURRENT_USER, key, 0, KEY_READ, &k))
        return;
    if (RegQueryValueExA(k, name, NULL, NULL, data, &size) == 0) {
        for (i = 0; i < size && data[i]; i++)
            sprintf(hex + strlen(hex), data[i] < 0x7F ? "%c" : "<%02X>", data[i]);
        say("%s = %s", name, hex);
    }
    RegCloseKey(k);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *folders[] = {"Desktop", "Programs", "Start Menu",
        "Startup", "SendTo", "Recent", "Favorites", "Personal", "Templates",
        "NetHood", "Fonts", "AppData", "Cache", "Cookies", "History"};
    HMODULE user = GetModuleHandleA("USER32.DLL");
    HWND hwnd;
    int i;

    enable = (void *)GetProcAddress(user, "WINNLSEnableIME");
    status = (void *)GetProcAddress(user, "WINNLSGetEnableStatus");
    hotkey = (void *)GetProcAddress(user, "WINNLSGetIMEHotkey");
    say("version %08lX ACP %u DBCS %d functions %d %d %d", GetVersion(), GetACP(),
        GetSystemMetrics(SM_DBCSENABLED), !!enable, !!status, !!hotkey);
    say("hotkey(0) = %X", hotkey(NULL));
    all("0", NULL);
    hwnd = CreateWindowA("STATIC", "ime", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0,
                         200, 100, NULL, NULL, inst, NULL);
    say("a window");
    ask("0", NULL);
    all("window", hwnd);
    all("0", NULL);
    ask("desktop", GetDesktopWindow());
    ask("1234", (HWND)0x1234);
    set("1234", (HWND)0x1234, FALSE);
    ask("0", NULL);
    set("0", NULL, TRUE);
    say("hotkey(window) = %X", hotkey(hwnd));
    for (i = 0; i < 15; i++)
        folder(folders[i]);
    say("done");
    return 0;
}
