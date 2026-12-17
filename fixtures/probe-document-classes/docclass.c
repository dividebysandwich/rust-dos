/* DOCCLASS.EXE: the file types that WordPad and Notepad open on Windows
   98 SE, for #4048. Metal Gear Solid's setup opens its readme.rtf with
   ShellExecuteExA.

   First the registry: each extension key's default value, the whole
   tree of each type they name, and WordPad's App Paths key. Then what
   FindExecutableA and ShellExecuteExA answer for a file of each
   extension, and the window that opens: its class, its title, the name
   of its process's program and whether the document's text is in it.
   Then the titles of Notepad and WordPad (through WRITE.EXE) over files
   of each other's and of no one's types, WORDPAD.EXE started by its name
   alone, and the print verb on a machine without a printer.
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

/* Write `text` to the file `path`. */
static void make(const char *path, const char *text)
{
    DWORD w;
    HANDLE file = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(file, text, lstrlenA(text), &w, 0);
    CloseHandle(file);
}

/* The window with `part` in its title that opens, which is closed. */
static void window(const char *part)
{
    int i;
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

static void open(const char *path, const char *part, const char *verb, const char *text)
{
    SHELLEXECUTEINFOA info;
    char found[MAX_PATH];
    DWORD w, size;
    volatile BYTE *bytes = (volatile BYTE *)&info; /* no memset */
    HINSTANCE r;
    BOOL ok;
    make(path, text);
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
    window(part);
}

/* Start `line` with a file of `text` at `path`, and log its window. */
static void launch(const char *program, const char *path, const char *part, const char *text)
{
    char line[2 * MAX_PATH];
    make(path, text);
    wsprintfA(line, "%s %s", program, path);
    put("%s: WinExec %s\r\n", line, WinExec(line, SW_SHOWNORMAL) > 31 ? "ran" : "failed");
    window(part);
}

static DWORD printer;
static HWND logged[16];
static int logs;

/* A window of the process `printer`: logged once. Dialog boxes are
   cancelled. */
static BOOL CALLBACK printing(HWND hwnd, LPARAM unused)
{
    char title[200], class_name[64];
    DWORD pid;
    int i;
    (void)unused;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != printer || !IsWindowVisible(hwnd))
        return TRUE;
    GetWindowTextA(hwnd, title, sizeof(title));
    GetClassNameA(hwnd, class_name, sizeof(class_name));
    for (i = 0; i < logs && logged[i] != hwnd; i++)
        ;
    if (i == logs && logs < 16) {
        logged[logs++] = hwnd;
        put("  window class %s, title \"%s\"\r\n", class_name, title);
    }
    if (!lstrcmpA(class_name, "#32770")) {
        PostMessageA(hwnd, WM_COMMAND, IDCANCEL, 0);
        PostMessageA(hwnd, WM_COMMAND, IDOK, 0);
    }
    return TRUE;
}

/* The print verb of the file `path`: the windows its program shows, and
   whether it ends by itself in 15 s. */
static void print(const char *path, const char *text)
{
    SHELLEXECUTEINFOA info;
    volatile BYTE *bytes = (volatile BYTE *)&info;
    DWORD size;
    int i;
    /* GetProcessId isn't there on Windows 98: the process is found by
       the snapshot's newest one. */
    PROCESSENTRY32 e;
    HANDLE snap;
    make(path, text);
    for (size = 0; size < sizeof(info); size++)
        bytes[size] = 0;
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = "print";
    info.lpFile = path;
    info.nShow = SW_SHOWNORMAL;
    i = ShellExecuteExA(&info);
    put("%s: ShellExecuteExA verb print: %d, hInstApp %s, process %s\r\n", path, i,
        (DWORD)info.hInstApp > 32 ? "above 32" : "an error", info.hProcess ? "yes" : "no");
    if (!info.hProcess)
        return;
    printer = logs = 0;
    for (i = 0; i < 150; i++) {
        if (!printer) {
            snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            e.dwSize = sizeof(e);
            if (Process32First(snap, &e))
                do
                    if (e.th32ParentProcessID == GetCurrentProcessId())
                        printer = e.th32ProcessID;
                while (Process32Next(snap, &e));
            CloseHandle(snap);
        }
        if (!WaitForSingleObject(info.hProcess, 100))
            break;
        EnumWindows(printing, 0);
    }
    put("  %s\r\n", i < 150 ? "the program ended" : "the program went on");
    if (i == 150)
        for (i = 0; i < logs; i++)
            PostMessageA(logged[i], WM_CLOSE, 0, 0);
    WaitForSingleObject(info.hProcess, 5000);
    CloseHandle(info.hProcess);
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
    launch("NOTEPAD.EXE", "C:\\PRB\\note.rtf", "note", rtf);
    launch("NOTEPAD.EXE", "C:\\PRB\\note.reg", "note", plain);
    launch("NOTEPAD.EXE", "C:\\PRB\\note.log", "note", plain);
    launch("NOTEPAD.EXE", "C:\\PRB\\note.zzq", "note", plain);
    launch("WRITE.EXE", "C:\\PRB\\writ.rtf", "writ", rtf);
    launch("WRITE.EXE", "C:\\PRB\\writ.txt", "writ", plain);
    launch("WRITE.EXE", "C:\\PRB\\writ.log", "writ", plain);
    launch("WRITE.EXE", "C:\\PRB\\writ.zzq", "writ", plain);
    put("WORDPAD.EXE by name: ShellExecuteA %s\r\n",
        (DWORD)ShellExecuteA(0, 0, "WORDPAD.EXE", 0, 0, SW_SHOWNORMAL) > 32 ? "ran" : "failed");
    window("WordPad");
    print("C:\\PRB\\print.txt", plain);
    print("C:\\PRB\\print.rtf", rtf);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
