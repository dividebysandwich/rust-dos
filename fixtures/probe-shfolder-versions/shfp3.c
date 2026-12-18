/* What shfp.c and shfp2.c left open about the two SHFOLDER.DLLs on
   Windows 98 SE. Run from C:\SHFP\SHFP3.EXE with Windows Installer
   1.2's DLL (5.0.2919.200) at C:\SHFP\NEW\SHFOLDER.DLL. It logs:
   - "tokens": SHGetFolderPathA of the system's own DLL
     (C:\WINDOWS\SYSTEM\SHFOLDER.DLL) and of the newer one, for CSIDLs
     05h, 1Ah, 1Ch, 24h, 26h, 2Bh and 30h, each with token 1, token
     FFFFFFFF, dwFlags 1, dwFlags 2 and dwFlags FFFFFFFF, and for 8030h
     with token 1;
   - "moved": with User Shell Folders' "Programs" (HKCU) and "Common
     Programs" (HKLM) set to C:\PRG2 and C:\CPRG2, SHGetSpecialFolderPathA
     of SHELL32 for 02h and 17h, then the newer DLL's 802Fh and 8030h;
   - "default": with User Shell Folders' "Administrative Tools" set to
     C:\ADMQ, the newer DLL's 30h with dwFlags 0 and then 1, and
     Shell Folders' value after each.
   Appends to C:\SHFP\SHFP3.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

typedef HRESULT(WINAPI *GetFolderPathA)(HWND, int, HANDLE, DWORD, LPSTR);
typedef BOOL(WINAPI *SpecialFolderPathA)(HWND, LPSTR, int, BOOL);

static char text[32768];
static char *out = text;

#define SHELL "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders"
#define USER "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders"

static void save(void)
{
    DWORD written;
    HANDLE file = CreateFileA("C:\\SHFP\\SHFP3.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
    out = text;
}

static void call(GetFolderPathA get, int csidl, DWORD token, DWORD flags)
{
    char buf[MAX_PATH + 8];
    HRESULT hr;
    lstrcpyA(buf, "<untouched>");
    hr = get(NULL, csidl, (HANDLE)token, flags, buf);
    out += wsprintfA(out, "  SHGetFolderPathA(%04x, token %lx, flags %lx) = %08lx \"%s\"\r\n",
                     csidl, token, flags, (DWORD)hr, buf);
}

static void show(HKEY root, const char *key, const char *name)
{
    HKEY k;
    char data[512];
    DWORD len = sizeof data, type = 0;
    LONG r = RegOpenKeyExA(root, key, 0, KEY_READ, &k);
    if (r == ERROR_SUCCESS) {
        r = RegQueryValueExA(k, name, NULL, &type, (BYTE *)data, &len);
        RegCloseKey(k);
    }
    if (r == ERROR_SUCCESS) {
        data[len < sizeof data ? len : sizeof data - 1] = 0;
        out += wsprintfA(out, "    value \"%s\" = %lu \"%s\"\r\n", name, type, data);
    } else {
        out += wsprintfA(out, "    value \"%s\": none (%ld)\r\n", name, r);
    }
}

static void set(HKEY root, const char *key, const char *name, const char *data)
{
    HKEY k;
    if (RegCreateKeyExA(root, key, 0, NULL, 0, KEY_ALL_ACCESS, NULL, &k, NULL) !=
        ERROR_SUCCESS)
        return;
    RegSetValueExA(k, name, 0, REG_SZ, (const BYTE *)data, lstrlenA(data) + 1);
    RegCloseKey(k);
}

static void tokens(const char *what, GetFolderPathA get)
{
    static const int csidls[] = {0x05, 0x1A, 0x1C, 0x24, 0x26, 0x2B, 0x30};
    unsigned i;
    out += wsprintfA(out, " %s:\r\n", what);
    for (i = 0; i < sizeof csidls / sizeof csidls[0]; i++) {
        call(get, csidls[i], 1, 0);
        call(get, csidls[i], 0xFFFFFFFF, 0);
        call(get, csidls[i], 0, 1);
        call(get, csidls[i], 0, 2);
        call(get, csidls[i], 0, 0xFFFFFFFF);
    }
    call(get, 0x8030, 1, 0);
    save();
}

void entry(void)
{
    HMODULE system = LoadLibraryA("C:\\WINDOWS\\SYSTEM\\SHFOLDER.DLL");
    HMODULE newer = LoadLibraryA("C:\\SHFP\\NEW\\SHFOLDER.DLL");
    HMODULE shell = LoadLibraryA("SHELL32.DLL");
    GetFolderPathA old_get = (GetFolderPathA)GetProcAddress(system, "SHGetFolderPathA");
    GetFolderPathA get = (GetFolderPathA)GetProcAddress(newer, "SHGetFolderPathA");
    SpecialFolderPathA special =
        (SpecialFolderPathA)GetProcAddress(shell, "SHGetSpecialFolderPathA");
    char buf[MAX_PATH + 8];
    out += wsprintfA(out, "GetVersion %08lx\r\nsystem DLL %08lx (%08lx), newer DLL %08lx "
                     "(%08lx), SHELL32 %08lx (%08lx)\r\n", GetVersion(), (DWORD)system,
                     (DWORD)old_get, (DWORD)newer, (DWORD)get, (DWORD)shell, (DWORD)special);
    if (system == newer || !old_get || !get) {
        save();
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
        ExitProcess(0);
    }
    out += wsprintfA(out, "tokens:\r\n");
    tokens("system DLL", old_get);
    tokens("newer DLL", get);

    out += wsprintfA(out, "moved:\r\n");
    CreateDirectoryA("C:\\PRG2", NULL);
    CreateDirectoryA("C:\\CPRG2", NULL);
    set(HKEY_CURRENT_USER, USER, "Programs", "C:\\PRG2");
    set(HKEY_LOCAL_MACHINE, USER, "Common Programs", "C:\\CPRG2");
    if (special) {
        int c;
        for (c = 0; c < 2; c++) {
            int id = c ? 0x17 : 0x02;
            BOOL ok;
            buf[0] = 0;
            ok = special(NULL, buf, id, FALSE);
            out += wsprintfA(out, "  SHGetSpecialFolderPathA(%02x) = %d \"%s\"\r\n", id, ok,
                             buf);
        }
    }
    call(get, 0x802F, 0, 0);
    call(get, 0x8030, 0, 0);
    show(HKEY_LOCAL_MACHINE, SHELL, "Common Administrative Tools");
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    save();

    out += wsprintfA(out, "default:\r\n");
    CreateDirectoryA("C:\\ADMQ", NULL);
    set(HKEY_CURRENT_USER, USER, "Administrative Tools", "C:\\ADMQ");
    call(get, 0x30, 0, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    call(get, 0x30, 0, 1);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
