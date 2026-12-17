/* DOCCLASS.EXE: the file types that WordPad and Notepad open on Windows
   98 SE, for #4048. Metal Gear Solid's setup opens its readme.rtf with
   ShellExecuteExA.

   First the registry: each extension key's default value, the whole
   tree of each type they name, and WordPad's App Paths key. Then what
   FindExecutableA and ShellExecuteExA answer for a file of each
   extension, and the window that opens: its class, its title, the name
   of its process's program and whether the document's text is in it.
   The last error is set to 1234 before each call. Writes
   C:\PRB\DOCCLASS.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <shellapi.h>
#include <tlhelp32.h>

static HANDLE log;
static HWND frame;
static char pattern[64];
static const char marker[] = "Viewer probe paragraph";
static const char rtf[] =
    "{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}\\f0 Viewer probe paragraph\\par Second line}";
static const char plain[] = "Viewer probe paragraph\r\nSecond line";

static void put(const char *fmt, ...)
{
    static char line[1100];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* Windows 98's wvsprintf has no "%*s". */
static const char *indent(int depth)
{
    static const char spaces[] = "                ";
    return spaces + sizeof(spaces) - 1 - 2 * min(depth, 8);
}

static void value(HKEY key, DWORD i, int depth)
{
    static char name[260], hex[200];
    static BYTE data[600];
    DWORD n = sizeof(name), size = sizeof(data) - 1, type, k;
    if (RegEnumValueA(key, i, name, &n, 0, &type, data, &size))
        return;
    data[size] = 0;
    if (type == REG_SZ || type == REG_EXPAND_SZ) {
        put("%s\"%s\" type %lu = \"%s\"\r\n", indent(depth), name, type, data);
        return;
    }
    hex[0] = 0;
    for (k = 0; k < size && k < 60; k++)
        wsprintfA(hex + 3 * k, "%02X ", data[k]);
    put("%s\"%s\" type %lu = %s\r\n", indent(depth), name, type, hex);
}

static void tree(HKEY parent, const char *name, int depth)
{
    HKEY key;
    DWORD i, n;
    char sub[200];
    LONG r = RegOpenKeyExA(parent, name, 0, KEY_READ, &key);
    if (r) {
        put("%s[%s] error %ld\r\n", indent(depth), name, r);
        return;
    }
    put("%s[%s]\r\n", indent(depth), name);
    if (RegQueryInfoKeyA(key, 0, 0, 0, 0, 0, 0, &n, 0, 0, 0, 0))
        n = 0;
    for (i = 0; i < n; i++)
        value(key, i, depth + 1);
    for (i = 0; n = sizeof(sub), !RegEnumKeyExA(key, i, sub, &n, 0, 0, 0, 0); i++)
        tree(key, sub, depth + 1);
    RegCloseKey(key);
}

static BOOL CALLBACK find_frame(HWND hwnd, LPARAM unused)
{
    char title[200];
    int i;
    (void)unused;
    if (!IsWindowVisible(hwnd) || !GetWindowTextA(hwnd, title, sizeof(title)))
        return TRUE;
    for (i = 0; title[i]; i++)
        if (CompareStringA(LOCALE_SYSTEM_DEFAULT, NORM_IGNORECASE, title + i,
                           min(lstrlenA(pattern), lstrlenA(title + i)), pattern,
                           lstrlenA(pattern)) == CSTR_EQUAL) {
            frame = hwnd;
            return FALSE;
        }
    return TRUE;
}

static BOOL CALLBACK find_text(HWND hwnd, LPARAM found)
{
    static char text[200];
    LRESULT n = SendMessageA(hwnd, WM_GETTEXT, sizeof(text), (LPARAM)text);
    if (n < (LRESULT)sizeof(marker) - 1)
        return TRUE;
    text[sizeof(marker) - 1] = 0;
    if (lstrcmpA(text, marker))
        return TRUE;
    *(BOOL *)found = TRUE;
    return FALSE;
}

/* The program of the process that owns `hwnd`, without its folder. */
static void program(HWND hwnd, char *to)
{
    PROCESSENTRY32 e;
    DWORD pid;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    lstrcpyA(to, "?");
    GetWindowThreadProcessId(hwnd, &pid);
    e.dwSize = sizeof(e);
    if (Process32First(snap, &e))
        do
            if (e.th32ProcessID == pid) {
                char *p = e.szExeFile, *last = p;
                for (; *p; p++)
                    if (*p == '\\')
                        last = p + 1;
                lstrcpyA(to, last);
            }
        while (Process32Next(snap, &e));
    CloseHandle(snap);
}

static void open(const char *path, const char *part, const char *verb, const char *text)
{
    SHELLEXECUTEINFOA info;
    char found[MAX_PATH];
    DWORD w, size;
    volatile BYTE *bytes = (volatile BYTE *)&info; /* no memset */
    HINSTANCE r;
    BOOL ok;
    int i;
    HANDLE file = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(file, text, lstrlenA(text), &w, 0);
    CloseHandle(file);
    found[0] = 0;
    r = FindExecutableA(path, 0, found);
    put("%s: FindExecutableA %lu \"%s\"\r\n", path, (DWORD)r > 32 ? 33 : (DWORD)r, found);
    for (size = 0; size < sizeof(info); size++)
        bytes[size] = 0;
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb;
    info.lpFile = path;
    info.nShow = SW_SHOWNORMAL;
    SetLastError(1234);
    ok = ShellExecuteExA(&info);
    w = GetLastError();
    put("  ShellExecuteExA verb %s: %d, hInstApp %lu, process %s, error %lu\r\n",
        verb ? verb : "null", ok, (DWORD)info.hInstApp > 32 ? 33 : (DWORD)info.hInstApp,
        info.hProcess ? "yes" : "no", ok ? 0 : w);
    if (!ok)
        return;
    frame = 0;
    lstrcpyA(pattern, part);
    for (i = 0; i < 150 && !frame; i++) {
        Sleep(100);
        EnumWindows(find_frame, 0);
    }
    if (!frame) {
        put("  no window\r\n");
        return;
    }
    Sleep(1000);
    {
        char title[200], class_name[64], exe[MAX_PATH];
        BOOL shown = FALSE;
        GetWindowTextA(frame, title, sizeof(title));
        GetClassNameA(frame, class_name, sizeof(class_name));
        program(frame, exe);
        EnumChildWindows(frame, find_text, (LPARAM)&shown);
        put("  window class %s, title \"%s\", program %s, text %s\r\n", class_name, title, exe,
            shown ? "yes" : "no");
    }
    PostMessageA(frame, WM_CLOSE, 0, 0);
    for (i = 0; i < 100 && IsWindow(frame); i++)
        Sleep(100);
    put("  closed %d\r\n", !IsWindow(frame));
}

void start(void)
{
    static const char *const extensions[] = {".rtf", ".doc", ".wri", ".txt", ".ini",
                                             ".inf", ".log", ".zzq"};
    static const char *const apps =
        "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\WORDPAD.EXE";
    char type[200];
    LONG n;
    int i;
    log = CreateFileA("C:\\PRB\\DOCCLASS.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    for (i = 0; i < sizeof(extensions) / sizeof(*extensions); i++) {
        tree(HKEY_CLASSES_ROOT, extensions[i], 0);
        n = sizeof(type);
        if (!RegQueryValueA(HKEY_CLASSES_ROOT, extensions[i], type, &n) && type[0])
            tree(HKEY_CLASSES_ROOT, type, 0);
    }
    tree(HKEY_LOCAL_MACHINE, apps, 0);
    put("C:\\Program Files\\Accessories\\WORDPAD.EXE: %s\r\n",
        GetFileAttributesA("C:\\Program Files\\Accessories\\WORDPAD.EXE") == 0xFFFFFFFF
            ? "missing" : "present");
    if (GetShortPathNameA("C:\\Program Files\\Accessories\\WORDPAD.EXE", type, sizeof(type)))
        put("short path %s\r\n", type);
    open("C:\\PRB\\README.RTF", "readme", 0, rtf);
    open("C:\\PRB\\read me.rtf", "read me", "open", rtf);
    open("C:\\PRB\\read me.doc", "read me", 0, rtf);
    open("C:\\PRB\\read me.wri", "read me", 0, rtf);
    open("C:\\PRB\\plain.rtf", "plain", 0, plain);
    open("C:\\PRB\\read me.txt", "read me", 0, plain);
    open("C:\\PRB\\README.TXT", "readme", 0, plain);
    open("C:\\PRB\\read me.ini", "read me", 0, plain);
    open("C:\\PRB\\read me.inf", "read me", 0, plain);
    open("C:\\PRB\\read me.log", "read me", 0, plain);
    open("C:\\PRB\\read me.zzq", "read me", 0, plain);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
