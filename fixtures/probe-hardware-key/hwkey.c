/* Dumps HKLM\Hardware as Windows made it, checks how a path with a
   backslash at its end opens, and what RegEnumValueA answers for a null
   key, which Impossible Creatures' ICConfig.exe asks for without end
   when the CentralProcessor key isn't there. Writes C:\PRB\HWKEY.TXT. */
#include <windows.h>

#define PATH "Hardware\\Description\\System\\CentralProcessor\\0"

static HANDLE out;

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void indent(int depth)
{
    while (depth-- > 0)
        put("  ");
}

static void value(HKEY key, DWORD i, int depth, LONG *rc)
{
    static char name[256], line[600];
    static BYTE data[1024];
    DWORD nlen = sizeof name, dlen = sizeof data, type = 0, k;
    char *p;

    *rc = RegEnumValueA(key, i, name, &nlen, NULL, &type, data, &dlen);
    if (*rc != ERROR_SUCCESS)
        return;
    indent(depth);
    if (type == REG_SZ && dlen && dlen < 256 && !data[dlen - 1])
        wsprintfA(line, "value \"%s\" type %lu len %lu = \"%s\"\r\n", name, type, dlen, data);
    else {
        wsprintfA(line, "value \"%s\" type %lu len %lu =", name, type, dlen);
        p = line + lstrlenA(line);
        for (k = 0; k < dlen && k < 64; k++)
            p += wsprintfA(p, " %02X", data[k]);
        lstrcpyA(p, "\r\n");
    }
    put(line);
}

static void tree(HKEY parent, const char *name, int depth)
{
    char line[300], child[256];
    HKEY key;
    DWORD i, len;
    LONG rc = RegOpenKeyExA(parent, name, 0, KEY_READ, &key);

    indent(depth);
    wsprintfA(line, "key \"%s\" open %ld\r\n", name, rc);
    put(line);
    if (rc != ERROR_SUCCESS)
        return;
    for (i = 0;; i++) {
        value(key, i, depth + 1, &rc);
        if (rc != ERROR_SUCCESS)
            break;
    }
    indent(depth + 1);
    wsprintfA(line, "values end with %ld\r\n", rc);
    put(line);
    for (i = 0;; i++) {
        len = sizeof child;
        rc = RegEnumKeyExA(key, i, child, &len, NULL, NULL, NULL, NULL);
        if (rc != ERROR_SUCCESS)
            break;
        tree(key, child, depth + 1);
    }
    RegCloseKey(key);
}

static void open_path(const char *path)
{
    char line[300];
    HKEY key = NULL;
    LONG rc = RegOpenKeyExA(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &key);

    wsprintfA(line, "open \"%s\" = %ld, handle %s\r\n", path, rc, key ? "set" : "null");
    put(line);
    if (rc == ERROR_SUCCESS)
        RegCloseKey(key);
}

void start(void)
{
    char line[300], name[128];
    BYTE data[128];
    DWORD nlen, dlen, type, i;
    LONG rc;
    OSVERSIONINFOA v;
    SYSTEM_INFO si;

    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\HWKEY.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    wsprintfA(line, "Windows %lu.%02lu build %lu platform %lu\r\n", v.dwMajorVersion,
              v.dwMinorVersion, v.dwBuildNumber & 0xFFFF, v.dwPlatformId);
    put(line);
    GetSystemInfo(&si);
    wsprintfA(line, "processor type %lu level %u revision %04X\r\n", si.dwProcessorType,
              si.wProcessorLevel, si.wProcessorRevision);
    put(line);

    open_path(PATH);
    open_path(PATH "\\");
    open_path(PATH "\\\\");
    open_path("\\" PATH);
    for (i = 0; i < 3; i++) {
        nlen = sizeof name;
        dlen = sizeof data;
        rc = RegEnumValueA(NULL, i, name, &nlen, NULL, &type, data, &dlen);
        wsprintfA(line, "RegEnumValueA(NULL, %lu) = %ld\r\n", i, rc);
        put(line);
    }
    tree(HKEY_LOCAL_MACHINE, "Hardware", 0);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
