/* Logs what HKLM\Software\Microsoft\Internet Explorer holds: the
 * Version value that a program reads to find Internet Explorer's version
 * (RegOpenKeyExA, RegQueryValueExA), then each of the key's values with
 * its type and data, and the names of its subkeys. A product id's digits
 * are logged as '#', and whether Internet Explorer's ProductID is the
 * one Windows keeps under CurrentVersion. Then, for each DLL that
 * Internet Explorer may bring, whether it is in the system folder, its
 * file version and whether LoadLibraryA loads it. Writes IEVER.TXT in
 * the current directory and ends with "done". */
#include <windows.h>

static HANDLE out;

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void putf(const char *fmt, ...)
{
    char buf[1100];
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    put(buf);
}

/* A product id, with its digits as '#' so that the log doesn't hold
 * them. */
static void put_masked(const BYTE *data, DWORD size)
{
    char text[600];
    DWORD i, n = size < sizeof(text) - 1 ? size : sizeof(text) - 1;
    for (i = 0; i < n; i++)
        text[i] = data[i] >= '0' && data[i] <= '9' ? '#' : data[i];
    text[n] = 0;
    putf(" masked \"%s\"", text);
}

static void put_data(DWORD type, const BYTE *data, DWORD size)
{
    DWORD i;
    if (type == REG_SZ || type == REG_EXPAND_SZ) {
        char text[600];
        DWORD n = size < sizeof(text) - 1 ? size : sizeof(text) - 1;
        CopyMemory(text, data, n);
        text[n] = 0;
        putf(" \"%s\"", text);
    }
    put(" hex:");
    for (i = 0; i < size; i++)
        putf("%s%02x", i ? "," : "", data[i]);
}

/* Whether Internet Explorer's ProductID is the ProductId of
 * HKLM\Software\Microsoft\Windows\CurrentVersion. */
static void product_id(HKEY ie)
{
    static const char path[] = "Software\\Microsoft\\Windows\\CurrentVersion";
    BYTE mine[256], windows[256];
    DWORD mine_size = sizeof(mine), windows_size = sizeof(windows), type;
    LONG r1, r2;
    HKEY key;

    r1 = RegQueryValueExA(ie, "ProductID", NULL, &type, mine, &mine_size);
    r2 = RegOpenKeyExA(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &key);
    if (r2 == ERROR_SUCCESS) {
        r2 = RegQueryValueExA(key, "ProductId", NULL, &type, windows,
                              &windows_size);
        RegCloseKey(key);
    }
    putf("windows ProductId: %ld size %lu", r2, windows_size);
    if (r2 == ERROR_SUCCESS)
        put_masked(windows, windows_size);
    putf("\r\nProductID is ProductId: %s\r\n",
         r1 != ERROR_SUCCESS || r2 != ERROR_SUCCESS ? "n/a"
         : mine_size == windows_size
               && lstrcmpA((char *)mine, (char *)windows) == 0 ? "yes" : "no");
}

/* Each DLL's presence in the system folder, its file version and whether
 * LoadLibraryA loads it. */
static void dlls(void)
{
    static const char *const names[] = {
        "SHLWAPI.DLL", "WININET.DLL", "MSXML.DLL", "SHFOLDER.DLL",
        "SHDOCVW.DLL", "URLMON.DLL", "MSHTML.DLL", "COMCTL32.DLL",
        "SHELL32.DLL",
    };
    char path[MAX_PATH];
    static BYTE info[65536];
    VS_FIXEDFILEINFO *fixed;
    UINT len;
    DWORD i, attributes, handle, size;
    HMODULE module;

    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        GetSystemDirectoryA(path, sizeof(path) - 16);
        lstrcatA(path, "\\");
        lstrcatA(path, names[i]);
        attributes = GetFileAttributesA(path);
        putf("dll %s: %s", names[i],
             attributes == 0xFFFFFFFF ? "absent" : "present");
        size = GetFileVersionInfoSizeA(path, &handle);
        if (size && size <= sizeof(info)
            && GetFileVersionInfoA(path, 0, size, info)
            && VerQueryValueA(info, "\\", (void **)&fixed, &len)
            && len >= sizeof(*fixed))
            putf(" version %lu.%lu.%lu.%lu", fixed->dwFileVersionMS >> 16,
                 fixed->dwFileVersionMS & 0xFFFF,
                 fixed->dwFileVersionLS >> 16,
                 fixed->dwFileVersionLS & 0xFFFF);
        module = LoadLibraryA(names[i]);
        putf(" load %s\r\n", module ? "ok" : "fails");
        if (module)
            FreeLibrary(module);
    }
}

void start(void)
{
    static const char path[] = "Software\\Microsoft\\Internet Explorer";
    char name[256];
    BYTE data[512];
    DWORD i, name_len, size, type;
    LONG r;
    HKEY key;

    out = CreateFileA("IEVER.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);

    r = RegOpenKeyExA(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &key);
    putf("open HKLM\\%s: %ld\r\n", path, r);
    if (r == ERROR_SUCCESS) {
        size = sizeof(data);
        type = 0;
        r = RegQueryValueExA(key, "Version", NULL, &type, data, &size);
        putf("query Version: %ld type %lu size %lu", r, type, size);
        if (r == ERROR_SUCCESS)
            put_data(type, data, size);
        put("\r\n");

        for (i = 0;; i++) {
            name_len = sizeof(name);
            size = sizeof(data);
            r = RegEnumValueA(key, i, name, &name_len, NULL, &type, data,
                              &size);
            if (r != ERROR_SUCCESS) {
                putf("value %lu: end %ld\r\n", i, r);
                break;
            }
            putf("value %lu: \"%s\" type %lu size %lu", i, name, type, size);
            if (lstrcmpiA(name, "ProductID") == 0)
                put_masked(data, size);
            else
                put_data(type, data, size);
            put("\r\n");
        }
        for (i = 0;; i++) {
            name_len = sizeof(name);
            r = RegEnumKeyExA(key, i, name, &name_len, NULL, NULL, NULL, NULL);
            if (r != ERROR_SUCCESS) {
                putf("subkey %lu: end %ld\r\n", i, r);
                break;
            }
            putf("subkey %lu: \"%s\"\r\n", i, name);
        }
        product_id(key);
        RegCloseKey(key);
    }
    dlls();
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
