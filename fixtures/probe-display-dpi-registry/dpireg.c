/* DPIREG.EXE: what Windows 98 SE's registry holds for the display's
   resolution in dots per inch and for the desktop's window metrics,
   the values Rowan's Battle of Britain reads to lay out its dialogs:
   HKEY_CURRENT_CONFIG\Display\Settings and
   HKEY_CURRENT_USER\Control Panel\desktop\WindowMetrics. Also what
   GetDeviceCaps and GetSystemMetrics give, to compare. Writes
   C:\PRB\PRB.TXT. Built without the C runtime (build.sh). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

/* Every value of the key, with its type and data. */
static void key(const char *what, HKEY root, const char *path)
{
    HKEY k;
    DWORD i;
    LONG r = RegOpenKeyExA(root, path, 0, KEY_READ, &k);
    if (r != 0) {
        put("%s: open error %ld\r\n", what, r);
        return;
    }
    put("%s: open\r\n", what);
    for (i = 0;; i++) {
        char name[260];
        BYTE data[260];
        DWORD nsize = sizeof(name), dsize = sizeof(data) - 1, type = 0, j;
        r = RegEnumValueA(k, i, name, &nsize, 0, &type, data, &dsize);
        if (r != 0) {
            put("%s: end at %lu (%ld)\r\n", what, i, r);
            break;
        }
        if (type == REG_SZ) {
            data[dsize] = 0;
            put("%s: \"%s\" REG_SZ \"%s\"\r\n", what, name, (char *)data);
        } else if (type == REG_DWORD && dsize == 4) {
            put("%s: \"%s\" REG_DWORD %lu\r\n", what, name, *(DWORD *)data);
        } else {
            put("%s: \"%s\" type %lu, %lu bytes:", what, name, type, dsize);
            for (j = 0; j < dsize; j++)
                put(" %02X", data[j]);
            put("\r\n");
        }
    }
    RegCloseKey(k);
}

/* One value read as the game reads it: RegQueryValueExA into a
   buffer, with its result, type and size. */
static void one(const char *what, HKEY root, const char *path, const char *name)
{
    HKEY k;
    BYTE data[64];
    DWORD size = 9, type = 0;
    LONG r = RegOpenKeyExA(root, path, 0, KEY_ALL_ACCESS, &k);
    if (r != 0) {
        put("%s %s: open error %ld\r\n", what, name, r);
        return;
    }
    r = RegQueryValueExA(k, name, 0, &type, data, &size);
    if (r == 0 && type == REG_SZ) {
        data[size < sizeof(data) ? size : sizeof(data) - 1] = 0;
        put("%s %s: 0, REG_SZ, size %lu, \"%s\"\r\n", what, name, size, (char *)data);
    } else {
        put("%s %s: %ld, type %lu, size %lu\r\n", what, name, r, type, size);
    }
    RegCloseKey(k);
}

void start(void)
{
    HDC dc;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    key("HKCC Display\\Settings", HKEY_CURRENT_CONFIG, "Display\\Settings");
    key("HKLM Config\\0001\\Display\\Settings", HKEY_LOCAL_MACHINE,
        "Config\\0001\\Display\\Settings");
    key("HKCU WindowMetrics", HKEY_CURRENT_USER, "Control Panel\\desktop\\WindowMetrics");
    one("HKCC", HKEY_CURRENT_CONFIG, "Display\\Settings", "DPILogicalX");
    one("HKCC", HKEY_CURRENT_CONFIG, "Display\\Settings", "DPILogicalY");
    one("HKCU", HKEY_CURRENT_USER, "Control Panel\\desktop\\WindowMetrics", "ScrollWidth");
    one("HKCU", HKEY_CURRENT_USER, "Control Panel\\desktop\\WindowMetrics", "ScrollHeight");
    dc = GetDC(0);
    put("GetDeviceCaps LOGPIXELSX %d LOGPIXELSY %d\r\n", GetDeviceCaps(dc, LOGPIXELSX),
        GetDeviceCaps(dc, LOGPIXELSY));
    ReleaseDC(0, dc);
    put("GetSystemMetrics SM_CXVSCROLL %d SM_CYHSCROLL %d\r\n", GetSystemMetrics(SM_CXVSCROLL),
        GetSystemMetrics(SM_CYHSCROLL));
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
