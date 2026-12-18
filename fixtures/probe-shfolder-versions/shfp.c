/* SHGetFolderPathA of Windows 98 SE's own SHFOLDER.DLL and of the one
   Windows Installer 1.2 (INSTMSIA.EXE) installs, for the folders Windows
   Installer resolves. Started without arguments, it first starts itself
   again with "new" and waits: that run loads C:\SHFP\NEW\SHFOLDER.DLL
   by its path. Then it asks the system's SHFOLDER.DLL. Each logs, for every
   CSIDL, with and without CSIDL_FLAG_CREATE, the result, the path, and
   whether the path is there afterwards; then SHELL32's
   SHGetSpecialFolderLocation and SHGetSpecialFolderPathA for the same
   folders, and the Shell Folders and User Shell Folders values written.
   Appends to C:\SHFP\SHFP.TXT; the first run shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

typedef HRESULT(WINAPI *GetFolderPath)(HWND, int, HANDLE, DWORD, LPSTR);
typedef HRESULT(WINAPI *GetLocation)(HWND, int, void **);
typedef BOOL(WINAPI *SpecialPath)(HWND, LPSTR, int, BOOL);

static char text[32768];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file = CreateFileA("C:\\SHFP\\SHFP.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
    out = text;
}

static const int folders[] = {0x05, 0x1A, 0x1C, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28,
                              0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31};

static void values(HKEY root, const char *rootname, const char *key)
{
    HKEY k;
    DWORD i, nlen, dlen, type;
    char name[256], data[512];
    if (RegOpenKeyExA(root, key, 0, KEY_READ, &k) != ERROR_SUCCESS) {
        out += wsprintfA(out, "  %s\\%s: none\r\n", rootname, key);
        return;
    }
    for (i = 0;; i++) {
        nlen = sizeof name;
        dlen = sizeof data;
        if (RegEnumValueA(k, i, name, &nlen, NULL, &type, (BYTE *)data, &dlen) != ERROR_SUCCESS)
            break;
        data[dlen < sizeof data ? dlen : sizeof data - 1] = 0;
        out += wsprintfA(out, "  %s\\...\\%s: \"%s\" = %lu \"%s\"\r\n", rootname,
                         key + 51, name, type, data);
    }
    RegCloseKey(k);
}

static void run(const char *which, HMODULE dll)
{
    GetFolderPath get = (GetFolderPath)GetProcAddress(dll, "SHGetFolderPathA");
    HMODULE shell = LoadLibraryA("SHELL32.DLL");
    GetLocation location = (GetLocation)GetProcAddress(shell, "SHGetSpecialFolderLocation");
    SpecialPath path = (SpecialPath)GetProcAddress(shell, "SHGetSpecialFolderPathA");
    char name[MAX_PATH];
    unsigned i;
    int create;
    GetModuleFileNameA(dll, name, sizeof name);
    out += wsprintfA(out, "%s: %s at %08lx, SHGetFolderPathA %08lx\r\n", which, name,
                     (DWORD)dll, (DWORD)get);
    if (!get) {
        save();
        return;
    }
    for (create = 0; create <= 1; create++) {
        for (i = 0; i < sizeof folders / sizeof folders[0]; i++) {
            char buf[MAX_PATH + 8];
            HRESULT hr;
            int csidl = folders[i] | (create ? 0x8000 : 0);
            lstrcpyA(buf, "<untouched>");
            hr = get(NULL, csidl, NULL, 0, buf);
            out += wsprintfA(out, "  SHGetFolderPathA(%04x) = %08lx \"%s\" attr %08lx\r\n",
                             csidl, (DWORD)hr, buf,
                             buf[0] && buf[0] != '<' ? GetFileAttributesA(buf) : 0xFFFFFFFF);
        }
        save();
    }
    for (i = 0; i < sizeof folders / sizeof folders[0]; i++) {
        void *pidl = NULL;
        char buf[MAX_PATH + 8];
        HRESULT hr = location ? location(NULL, folders[i], &pidl) : (HRESULT)-1;
        BOOL ok;
        lstrcpyA(buf, "<untouched>");
        ok = path ? path(NULL, buf, folders[i], FALSE) : 0;
        out += wsprintfA(out,
                         "  SHGetSpecialFolderLocation(%02x) = %08lx, pidl %s; "
                         "SHGetSpecialFolderPathA = %d \"%s\"\r\n",
                         folders[i], (DWORD)hr, pidl ? "set" : "null", ok, buf);
    }
    values(HKEY_CURRENT_USER, "HKCU",
           "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders");
    values(HKEY_CURRENT_USER, "HKCU",
           "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders");
    values(HKEY_LOCAL_MACHINE, "HKLM",
           "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders");
    values(HKEY_LOCAL_MACHINE, "HKLM",
           "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders");
    save();
}

void entry(void)
{
    const char *line = GetCommandLineA();
    int child = 0;
    const char *p;
    for (p = line; *p; p++)
        if (p[0] == 'n' && p[1] == 'e' && p[2] == 'w')
            child = 1;
    if (!child) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char name[MAX_PATH], cmd[MAX_PATH + 8];
        out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
        save();
        GetModuleFileNameA(NULL, name, sizeof name);
        wsprintfA(cmd, "%s new", name);
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 60000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        } else {
            out += wsprintfA(out, "CreateProcessA failed %lu\r\n", GetLastError());
        }
        run("system", LoadLibraryA("SHFOLDER.DLL"));
        out += wsprintfA(out, "done\r\n");
        save();
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    } else {
        HMODULE dll = LoadLibraryA("C:\\SHFP\\NEW\\SHFOLDER.DLL");
        if (!dll)
            out += wsprintfA(out, "LoadLibraryA(new) failed %lu\r\n", GetLastError());
        else
            run("new", dll);
        save();
    }
    ExitProcess(0);
}
