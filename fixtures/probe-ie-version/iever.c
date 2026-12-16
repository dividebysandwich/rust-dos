/* Logs what HKLM\Software\Microsoft\Internet Explorer holds: the
 * Version value that a program reads to find Internet Explorer's version
 * (RegOpenKeyExA, RegQueryValueExA), then each of the key's values with
 * its type and data, and the names of its subkeys. Writes IEVER.TXT
 * in the current directory and ends with "done". */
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
        RegCloseKey(key);
    }
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
