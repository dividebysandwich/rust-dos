/* More of what Windows Installer 1.2's SHFOLDER.DLL (5.0.2919.200) does
   on Windows 98 SE, for what shfp.c left open. Run from C:\SHFP\SHFP2.EXE
   with that DLL at C:\SHFP\NEW\SHFOLDER.DLL and C:\SHFP\BES\SHFOLDER.DLL,
   and this program also at C:\SHFP\BES\SHFP2.EXE. It logs:
   - "beside": C:\SHFP\BES\SHFP2.EXE started with "beside", which loads
     SHFOLDER.DLL by its bare name and logs the file it got;
   - "all": SHGetFolderPathA without CSIDL_FLAG_CREATE for CSIDLs 00h to
     3Bh;
   - "again": 2Bh, 2Fh and 30h with the flag, then without it, once the
     folders and their Shell Folders values are there;
   - "gone": 30h without the flag after its folder is removed (the value
     stays), then with it;
   - "values": 30h with HKCU's Shell Folders "Administrative Tools" set
     to a folder that isn't there; with User Shell Folders' value as
     REG_EXPAND_SZ "%windir%\ADMY", as "" and as "ADMZ";
   - "common programs": 2Fh with its Shell Folders value and folder
     removed and HKLM's "Common Programs" set to C:\CP2;
   - "common files": 2Bh with CommonFilesDir set to C:\CF2 (not there),
     without and with the flag, and with CommonFilesDir removed;
   - "other forms": SHGetFolderPathW for 8030h and 2Bh, 30h with dwFlags
     1, and 30h with a token of 1.
   Each line gives the result, the path and its attributes, and the
   registry value afterwards where one is changed. Appends to
   C:\SHFP\SHFP2.TXT; the first run shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

typedef HRESULT(WINAPI *GetFolderPathA)(HWND, int, HANDLE, DWORD, LPSTR);
typedef HRESULT(WINAPI *GetFolderPathW)(HWND, int, HANDLE, DWORD, LPWSTR);

static char text[32768];
static char *out = text;
static GetFolderPathA get;

#define SHELL "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders"
#define USER "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders"
#define CURRENT "Software\\Microsoft\\Windows\\CurrentVersion"

static void save(void)
{
    DWORD written;
    HANDLE file = CreateFileA("C:\\SHFP\\SHFP2.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
    out = text;
}

static void call(int csidl, HANDLE token, DWORD flags)
{
    char buf[MAX_PATH + 8];
    HRESULT hr;
    lstrcpyA(buf, "<untouched>");
    hr = get(NULL, csidl, token, flags, buf);
    out += wsprintfA(out, "  SHGetFolderPathA(%04x, token %lx, flags %lx) = %08lx \"%s\" "
                     "attr %08lx\r\n", csidl, (DWORD)token, flags, (DWORD)hr, buf,
                     buf[0] && buf[0] != '<' ? GetFileAttributesA(buf) : 0xFFFFFFFF);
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

static void set(HKEY root, const char *key, const char *name, DWORD type, const char *data)
{
    HKEY k;
    if (RegCreateKeyExA(root, key, 0, NULL, 0, KEY_ALL_ACCESS, NULL, &k, NULL) !=
        ERROR_SUCCESS)
        return;
    if (data)
        RegSetValueExA(k, name, 0, type, (const BYTE *)data, lstrlenA(data) + 1);
    else
        RegDeleteValueA(k, name);
    RegCloseKey(k);
}

static void beside(void)
{
    char name[MAX_PATH];
    HMODULE dll = LoadLibraryA("SHFOLDER.DLL");
    name[0] = 0;
    if (dll)
        GetModuleFileNameA(dll, name, sizeof name);
    out += wsprintfA(out, "beside: LoadLibraryA(\"SHFOLDER.DLL\") = %08lx, file %s\r\n",
                     (DWORD)dll, name);
    save();
}

void entry(void)
{
    const char *p;
    HMODULE dll;
    GetFolderPathW getw;
    int csidl;
    for (p = GetCommandLineA(); *p; p++)
        if (p[0] == 'b' && p[1] == 'e' && p[2] == 's' && p[3] == 'i') {
            beside();
            ExitProcess(0);
        }
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char cmd[] = "C:\\SHFP\\BES\\SHFP2.EXE beside";
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        save();
        if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, "C:\\", &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 60000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        } else {
            out += wsprintfA(out, "beside: CreateProcessA failed %lu\r\n", GetLastError());
        }
    }
    dll = LoadLibraryA("C:\\SHFP\\NEW\\SHFOLDER.DLL");
    get = (GetFolderPathA)GetProcAddress(dll, "SHGetFolderPathA");
    getw = (GetFolderPathW)GetProcAddress(dll, "SHGetFolderPathW");
    out += wsprintfA(out, "new DLL %08lx, A %08lx, W %08lx\r\n", (DWORD)dll, (DWORD)get,
                     (DWORD)getw);
    if (!get) {
        save();
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
        ExitProcess(0);
    }

    out += wsprintfA(out, "all:\r\n");
    for (csidl = 0; csidl <= 0x3B; csidl++)
        call(csidl, NULL, 0);
    save();

    out += wsprintfA(out, "again:\r\n");
    call(0x802B, NULL, 0);
    call(0x802F, NULL, 0);
    call(0x8030, NULL, 0);
    call(0x2B, NULL, 0);
    call(0x2F, NULL, 0);
    call(0x30, NULL, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    show(HKEY_LOCAL_MACHINE, SHELL, "Common Administrative Tools");
    save();

    out += wsprintfA(out, "gone:\r\n");
    out += wsprintfA(out, "  RemoveDirectoryA = %d\r\n",
                     RemoveDirectoryA("C:\\WINDOWS\\Start Menu\\Programs\\Administrative Tools"));
    call(0x30, NULL, 0);
    call(0x8030, NULL, 0);
    save();

    out += wsprintfA(out, "values:\r\n");
    set(HKEY_CURRENT_USER, SHELL, "Administrative Tools", REG_SZ, "C:\\ADMX");
    call(0x30, NULL, 0);
    call(0x8030, NULL, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    set(HKEY_CURRENT_USER, USER, "Administrative Tools", REG_EXPAND_SZ, "%windir%\\ADMY");
    call(0x8030, NULL, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    set(HKEY_CURRENT_USER, USER, "Administrative Tools", REG_SZ, "");
    call(0x8030, NULL, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    set(HKEY_CURRENT_USER, USER, "Administrative Tools", REG_SZ, "ADMZ");
    call(0x8030, NULL, 0);
    show(HKEY_CURRENT_USER, SHELL, "Administrative Tools");
    set(HKEY_CURRENT_USER, USER, "Administrative Tools", REG_SZ, NULL);
    save();

    out += wsprintfA(out, "common programs:\r\n");
    set(HKEY_LOCAL_MACHINE, SHELL, "Common Administrative Tools", REG_SZ, NULL);
    RemoveDirectoryA("C:\\WINDOWS\\All Users\\Start Menu\\Programs\\Administrative Tools");
    set(HKEY_LOCAL_MACHINE, SHELL, "Common Programs", REG_SZ, "C:\\CP2");
    call(0x2F, NULL, 0);
    call(0x802F, NULL, 0);
    show(HKEY_LOCAL_MACHINE, SHELL, "Common Administrative Tools");
    save();

    out += wsprintfA(out, "common files:\r\n");
    set(HKEY_LOCAL_MACHINE, CURRENT, "CommonFilesDir", REG_SZ, "C:\\CF2");
    call(0x2B, NULL, 0);
    call(0x802B, NULL, 0);
    set(HKEY_LOCAL_MACHINE, CURRENT, "CommonFilesDir", REG_SZ, NULL);
    call(0x2B, NULL, 0);
    call(0x802B, NULL, 0);
    save();

    out += wsprintfA(out, "other forms:\r\n");
    if (getw) {
        WCHAR wbuf[MAX_PATH + 8];
        char abuf[MAX_PATH + 8];
        HRESULT hr;
        int c;
        for (c = 0; c < 2; c++) {
            int id = c ? 0x2B : 0x8030;
            wbuf[0] = 0;
            hr = getw(NULL, id, NULL, 0, wbuf);
            abuf[0] = 0;
            WideCharToMultiByte(CP_ACP, 0, wbuf, -1, abuf, sizeof abuf, NULL, NULL);
            out += wsprintfA(out, "  SHGetFolderPathW(%04x) = %08lx \"%s\"\r\n", id,
                             (DWORD)hr, abuf);
        }
    }
    call(0x30, NULL, 1);
    call(0x30, (HANDLE)1, 0);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
