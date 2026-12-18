/* SADEV.EXE: what Windows 98 SE's SETUPAPI.DLL gives for the six
   functions that DirectX 9.0c's dxupdate.dll looks up and needs before
   it installs anything (#4590): SetupCopyOEMInfA, which it gives each
   driver INF it installs, and the device information functions it
   marks a device's driver for reinstalling with
   (SetupDiGetClassDevsA, SetupDiEnumDeviceInfo,
   SetupDiGetDeviceRegistryPropertyA, SetupDiSetDeviceRegistryPropertyA,
   SetupDiDestroyDeviceInfoList). Each call is made the way dxupdate.dll
   makes it, and then with the arguments around it. The probe logs what
   each returned, the last error, what it wrote, and the files and
   registry values the calls made or changed. Writes C:\SADEV\SADEV.TXT.
   Built without the C runtime (build.cmd). */
#include <windows.h>
#include <setupapi.h>

static HANDLE log;

int memcmp(const void *a, const void *b, unsigned int n);

static void put(const char *fmt, ...)
{
    char line[2048];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void write_file(const char *path, const char *text)
{
    DWORD w;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, text, lstrlenA(text), &w, 0);
    CloseHandle(h);
}

/* The size of a file, and whether its bytes are those of `text`. */
static void check_file(const char *path, const char *text)
{
    char buf[2048];
    DWORD n = 0;
    HANDLE h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (h == INVALID_HANDLE_VALUE) {
        put("  file %s: not there (%lu)\r\n", path, GetLastError());
        return;
    }
    ReadFile(h, buf, sizeof buf, &n, 0);
    CloseHandle(h);
    put("  file %s: %lu bytes, %s\r\n", path, n,
        text ? ((DWORD)lstrlenA(text) == n && !memcmp(buf, text, n) ? "same as its source"
                                                                     : "differs from its source")
             : "");
}

int memcmp(const void *a, const void *b, unsigned int n)
{
    const unsigned char *p = a, *q = b;
    while (n--) {
        if (*p != *q)
            return *p - *q;
        p++, q++;
    }
    return 0;
}

#pragma function(memset)
void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

/* The files in a folder that match `pattern`. */
static void list(const char *pattern)
{
    WIN32_FIND_DATAA f;
    HANDLE h = FindFirstFileA(pattern, &f);
    put(" %s:", pattern);
    if (h != INVALID_HANDLE_VALUE) {
        do {
            if (!(f.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY))
                put(" %s (%lu)", f.cFileName, f.nFileSizeLow);
        } while (FindNextFileA(h, &f));
        FindClose(h);
    }
    put("\r\n");
}

static const char *INF_A = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=MEDIA\r\n"
                           "Provider=%Prov%\r\n"
                           "\r\n"
                           "[Strings]\r\n"
                           "Prov=\"Probe Maker\"\r\n";
static const char *INF_B = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=MEDIA\r\n"
                           "Provider=%Prov%\r\n"
                           "; another file with the same name\r\n"
                           "\r\n"
                           "[Strings]\r\n"
                           "Prov=\"Probe Maker\"\r\n";
static const char *INF_C = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=MEDIA\r\n";

typedef BOOL(WINAPI *COPYOEM)(PCSTR, PCSTR, DWORD, DWORD, PSTR, DWORD, PDWORD, PSTR *);
static COPYOEM copy_oem;

/* One SetupCopyOEMInfA call, with what it gave. */
static void copy(const char *what, const char *src, DWORD media, DWORD style, DWORD size,
                 int want_required, int want_component, const char *text)
{
    char dest[MAX_PATH];
    DWORD required = 0xDEAD;
    char *component = (char *)1;
    BOOL ok;
    lstrcpyA(dest, "(unchanged)");
    SetLastError(0x1234);
    ok = copy_oem(src, 0, media, style, size ? dest : 0, size, want_required ? &required : 0,
                  want_component ? &component : 0);
    put("%s: %d, error %lx, name \"%s\"", what, ok, GetLastError(), dest);
    if (want_required)
        put(", required %lu", required);
    if (want_component)
        put(", component %s", component == (char *)1 ? "(unchanged)"
                              : component ? component : "(null)");
    put("\r\n");
    if (ok && size >= MAX_PATH)
        check_file(dest, text);
}

static void hex_value(const BYTE *p, DWORD n)
{
    DWORD i;
    for (i = 0; i < n && i < 64; i++)
        put(" %02x", p[i]);
}

/* A registry value of the device's key under HKLM\Enum. */
static void enum_value(const char *id, const char *name)
{
    char key[512];
    BYTE data[512];
    DWORD type = 0, n = sizeof data;
    HKEY k;
    LONG r;
    wsprintfA(key, "Enum\\%s", id);
    r = RegOpenKeyExA(HKEY_LOCAL_MACHINE, key, 0, KEY_READ, &k);
    if (r) {
        put("  HKLM\\%s: open %ld\r\n", key, r);
        return;
    }
    r = RegQueryValueExA(k, name, 0, &type, data, &n);
    put("  HKLM\\%s %s: %ld, type %lu, %lu bytes:", key, name, r, type, n);
    if (!r)
        hex_value(data, n);
    put("\r\n");
    RegCloseKey(k);
}

static void show_property(HDEVINFO set, SP_DEVINFO_DATA *d, DWORD prop, const char *name)
{
    BYTE buf[1024];
    DWORD type = 0xDEAD, required = 0xDEAD;
    BOOL ok;
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, d, prop, &type, 0, 0, &required);
    put("  %s size: %d, error %lx, type %lx, required %lx\r\n", name, ok, GetLastError(), type,
        required);
    type = required = 0xDEAD;
    memset(buf, 0xAA, sizeof buf);
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, d, prop, &type, buf, sizeof buf, &required);
    put("  %s: %d, error %lx, type %lx, required %lx:", name, ok, GetLastError(), type, required);
    if (ok) {
        /* The bytes written: up to the last one that isn't the fill. */
        DWORD written = sizeof buf;
        while (written && buf[written - 1] == 0xAA)
            written--;
        if (type == REG_SZ || type == REG_MULTI_SZ) {
            DWORD i;
            put(" \"");
            for (i = 0; i < written; i++)
                put(buf[i] ? "%c" : "|", buf[i]);
            put("\"");
        } else {
            hex_value(buf, written);
        }
        put(" (%lu bytes written)", written);
    }
    put("\r\n");
}

static void devices(void)
{
    HDEVINFO set, present;
    SP_DEVINFO_DATA d;
    DWORD i, n, n_present;
    BOOL ok;
    char id[512];
    BYTE buf[1024];
    DWORD type, required;
    char target[512];
    DWORD old_flags = 0;

    put("[GetClassDevs]\r\n");
    SetLastError(0x1234);
    set = SetupDiGetClassDevsA(0, 0, 0, DIGCF_ALLCLASSES);
    put("all classes: %s, error %lx\r\n", set == INVALID_HANDLE_VALUE ? "INVALID" : "a handle",
        GetLastError());
    SetLastError(0x1234);
    present = SetupDiGetClassDevsA(0, 0, 0, DIGCF_ALLCLASSES | DIGCF_PRESENT);
    put("all classes, present: %s, error %lx\r\n",
        present == INVALID_HANDLE_VALUE ? "INVALID" : "a handle", GetLastError());
    SetLastError(0x1234);
    put("no class, no flags: %s, error %lx\r\n",
        SetupDiGetClassDevsA(0, 0, 0, 0) == INVALID_HANDLE_VALUE ? "INVALID" : "a handle",
        GetLastError());
    {
        /* A class (System devices, 4d36e97d-...), an enumerator, and
           flags past those SETUPAPI knows: how many devices each set has. */
        static const GUID system = {0x4d36e97d, 0xe325, 0x11ce, {0xbf, 0xc1, 0x08, 0x00, 0x2b,
                                                                   0xe1, 0x03, 0x18}};
        static const struct {
            const char *what;
            const GUID *guid;
            const char *enumerator;
            DWORD flags;
        } cases[] = {
            {"System class", &system, 0, 0},
            {"System class, present", &system, 0, DIGCF_PRESENT},
            {"System class with ALLCLASSES", &system, 0, DIGCF_ALLCLASSES},
            {"enumerator BIOS, all classes", 0, "BIOS", DIGCF_ALLCLASSES},
            {"enumerator bios, all classes", 0, "bios", DIGCF_ALLCLASSES},
            {"enumerator NONE, all classes", 0, "NONE", DIGCF_ALLCLASSES},
            {"enumerator BIOS, System class", &system, "BIOS", 0},
            {"all classes, flag 40h", 0, 0, DIGCF_ALLCLASSES | 0x40},
            {"all classes, DEVICEINTERFACE", 0, 0, DIGCF_ALLCLASSES | DIGCF_DEVICEINTERFACE},
            {"all classes, PROFILE", 0, 0, DIGCF_ALLCLASSES | DIGCF_PROFILE},
            {"all classes, DEFAULT", 0, 0, DIGCF_ALLCLASSES | DIGCF_DEFAULT},
        };
        int c;
        for (c = 0; c < sizeof cases / sizeof cases[0]; c++) {
            HDEVINFO h;
            SP_DEVINFO_DATA e;
            DWORD count = 0;
            char first[256], last[256];
            first[0] = last[0] = 0;
            SetLastError(0x1234);
            h = SetupDiGetClassDevsA(cases[c].guid, cases[c].enumerator, 0, cases[c].flags);
            put("%s: %s, error %lx", cases[c].what,
                h == INVALID_HANDLE_VALUE ? "INVALID" : "a handle", GetLastError());
            if (h != INVALID_HANDLE_VALUE) {
                for (;; count++) {
                    e.cbSize = sizeof e;
                    if (!SetupDiEnumDeviceInfo(h, count, &e))
                        break;
                    SetupDiGetDeviceInstanceIdA(h, &e, count ? last : first, 256, 0);
                }
                put(", %lu devices, first %s, last %s", count, first, last);
                SetupDiDestroyDeviceInfoList(h);
            }
            put("\r\n");
        }
    }

    put("[EnumDeviceInfo present]\r\n");
    for (n_present = 0;; n_present++) {
        memset(&d, 0, sizeof d);
        d.cbSize = sizeof d;
        if (!SetupDiEnumDeviceInfo(present, n_present, &d))
            break;
        id[0] = 0;
        SetupDiGetDeviceInstanceIdA(present, &d, id, sizeof id, 0);
        put(" %lu %s\r\n", n_present, id);
    }
    put("present: %lu, error %lx\r\n", n_present, GetLastError());

    put("[EnumDeviceInfo all]\r\n");
    target[0] = 0;
    for (n = 0;; n++) {
        memset(&d, 0xAA, sizeof d);
        d.cbSize = sizeof d;
        SetLastError(0x1234);
        ok = SetupDiEnumDeviceInfo(set, n, &d);
        if (!ok)
            break;
        id[0] = 0;
        SetupDiGetDeviceInstanceIdA(set, &d, id, sizeof id, 0);
        put("%lu: %d, error %lx, class {%08lx-%04x-%04x-...}, devinst %s, reserved %s: %s\r\n", n,
            ok, GetLastError(), d.ClassGuid.Data1, d.ClassGuid.Data2, d.ClassGuid.Data3,
            d.DevInst ? "set" : "0", d.Reserved ? "set" : "0", id);
        show_property(set, &d, SPDRP_HARDWAREID, "HARDWAREID");
        show_property(set, &d, SPDRP_CONFIGFLAGS, "CONFIGFLAGS");
        enum_value(id, "HardwareID");
        enum_value(id, "ConfigFlags");
        if (n < 3) {
            /* The other properties dxupdate.dll doesn't read, for a few. */
            show_property(set, &d, SPDRP_COMPATIBLEIDS, "COMPATIBLEIDS");
            show_property(set, &d, SPDRP_DEVICEDESC, "DEVICEDESC");
            show_property(set, &d, SPDRP_CLASS, "CLASS");
            show_property(set, &d, SPDRP_CLASSGUID, "CLASSGUID");
            show_property(set, &d, SPDRP_DRIVER, "DRIVER");
            show_property(set, &d, SPDRP_MFG, "MFG");
            enum_value(id, "CompatibleIDs");
        }
        if (!target[0]) {
            type = 0;
            if (SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, &type, buf, 4, 0))
                lstrcpyA(target, id), old_flags = *(DWORD *)buf;
        }
    }
    put("end at %lu: %d, error %lx\r\n", n, ok, GetLastError());

    put("[EnumDeviceInfo arguments]\r\n");
    memset(&d, 0, sizeof d);
    d.cbSize = 0;
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo(set, 0, &d);
    put("cbSize 0: %d, error %lx\r\n", ok, GetLastError());
    d.cbSize = sizeof d + 4;
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo(set, 0, &d);
    put("cbSize 32: %d, error %lx\r\n", ok, GetLastError());
    d.cbSize = sizeof d;
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo(set, n + 5, &d);
    put("index past the end: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo((HDEVINFO)0x12345678, 0, &d);
    put("bad handle: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo(INVALID_HANDLE_VALUE, 0, &d);
    put("INVALID_HANDLE_VALUE: %d, error %lx\r\n", ok, GetLastError());

    put("[GetDeviceRegistryProperty arguments]\r\n");
    d.cbSize = sizeof d;
    SetupDiEnumDeviceInfo(set, 0, &d);
    SetLastError(0x1234);
    required = 0xDEAD;
    ok = SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID, &type, buf, 2, &required);
    put("buffer of 2: %d, error %lx, required %lx\r\n", ok, GetLastError(), required);
    {
        /* Buffers around the size the query gives: a HardwareID of one ID
           (device 0) and of two (device 16), and a DeviceDesc. */
        static const struct {
            DWORD device, prop;
            int delta;
        } sizes[] = {
            {0, SPDRP_HARDWAREID, -3}, {0, SPDRP_HARDWAREID, -1},
            {0, SPDRP_HARDWAREID, 0},  {0, SPDRP_HARDWAREID, 1},
            {0, SPDRP_HARDWAREID, 2},  {16, SPDRP_HARDWAREID, -5},
            {16, SPDRP_HARDWAREID, -1}, {16, SPDRP_HARDWAREID, 0},
            {16, SPDRP_HARDWAREID, 1}, {16, SPDRP_HARDWAREID, 2},
            {0, SPDRP_DEVICEDESC, -3}, {0, SPDRP_DEVICEDESC, -1},
            {0, SPDRP_DEVICEDESC, 0},  {0, SPDRP_DEVICEDESC, 1},
            {0, SPDRP_CONFIGFLAGS, -1}, {0, SPDRP_CONFIGFLAGS, 0},
        };
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            DWORD size = 0, k;
            d.cbSize = sizeof d;
            SetupDiEnumDeviceInfo(set, sizes[i].device, &d);
            SetupDiGetDeviceRegistryPropertyA(set, &d, sizes[i].prop, &type, 0, 0, &size);
            k = size + sizes[i].delta;
            memset(buf, 0xAA, sizeof buf);
            required = 0xDEAD;
            type = 0xDEAD;
            SetLastError(0x1234);
            ok = SetupDiGetDeviceRegistryPropertyA(set, &d, sizes[i].prop, &type, buf, k,
                                                   &required);
            put("device %lu, property %lu, buffer of %lu (query %lu): %d, error %lx, type %lx, "
                "required %lx, \"",
                sizes[i].device, sizes[i].prop, k, size, ok, GetLastError(), type, required);
            for (k = 0; k < sizeof buf && buf[k] != 0xAA; k++)
                put(buf[k] >= ' ' ? "%c" : buf[k] ? "<%02x>" : "|", buf[k]);
            put("\"\r\n");
        }
        d.cbSize = sizeof d;
        SetupDiEnumDeviceInfo(set, 0, &d);
        required = 0xDEAD;
        SetLastError(0x1234);
        ok = SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID, &type, 0, 100,
                                               &required);
        put("NULL buffer, size 100: %d, error %lx, required %lx\r\n", ok, GetLastError(),
            required);
    }
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID, 0, buf, sizeof buf, 0);
    put("no type, no required: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, &d, 0x1000, &type, buf, sizeof buf, &required);
    put("property 1000h: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_UI_NUMBER, &type, buf, sizeof buf,
                                           &required);
    put("UI_NUMBER: %d, error %lx\r\n", ok, GetLastError());
    d.cbSize = 0;
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID, &type, buf, sizeof buf,
                                           &required);
    put("cbSize 0: %d, error %lx\r\n", ok, GetLastError());

    put("[SetDeviceRegistryProperty]\r\n");
    if (target[0]) {
        DWORD flags;
        memset(&d, 0, sizeof d);
        for (i = 0;; i++) {
            d.cbSize = sizeof d;
            if (!SetupDiEnumDeviceInfo(set, i, &d))
                break;
            SetupDiGetDeviceInstanceIdA(set, &d, id, sizeof id, 0);
            if (!lstrcmpA(id, target))
                break;
        }
        put("device %s, CONFIGFLAGS %lx\r\n", target, old_flags);
        flags = old_flags | 0x20;
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, (BYTE *)&flags, 4);
        put("set CONFIGFLAGS | 20h: %d, error %lx\r\n", ok, GetLastError());
        show_property(set, &d, SPDRP_CONFIGFLAGS, "CONFIGFLAGS");
        enum_value(target, "ConfigFlags");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, (BYTE *)&flags, 2);
        put("set CONFIGFLAGS, 2 bytes: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "ConfigFlags");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, 0, 0);
        put("set CONFIGFLAGS, NULL: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "ConfigFlags");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID, (BYTE *)&flags, 4);
        put("set HARDWAREID, 4 bytes: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "HardwareID");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_HARDWAREID,
                                               (BYTE *)"*PNPA\0*PNPB\0", 13);
        put("set HARDWAREID, two IDs: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "HardwareID");
        show_property(set, &d, SPDRP_HARDWAREID, "HARDWAREID");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_DEVICEDESC,
                                               (BYTE *)"Probe device", 13);
        put("set DEVICEDESC: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "DeviceDesc");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_FRIENDLYNAME, (BYTE *)"Probe", 6);
        put("set FRIENDLYNAME: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "FriendlyName");
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_MFG, (BYTE *)"Probe", 6);
        put("set MFG: %d, error %lx\r\n", ok, GetLastError());
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, 0x1000, (BYTE *)&flags, 4);
        put("set property 1000h: %d, error %lx\r\n", ok, GetLastError());
        d.cbSize = 0;
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, (BYTE *)&flags, 4);
        put("set, cbSize 0: %d, error %lx\r\n", ok, GetLastError());
        d.cbSize = sizeof d;
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CLASS, (BYTE *)"X\0", 2);
        put("set CLASS: %d, error %lx\r\n", ok, GetLastError());
        SetLastError(0x1234);
        ok = SetupDiSetDeviceRegistryPropertyA(set, &d, SPDRP_CONFIGFLAGS, (BYTE *)&old_flags, 4);
        put("set CONFIGFLAGS back: %d, error %lx\r\n", ok, GetLastError());
        enum_value(target, "ConfigFlags");
    } else {
        put("no device with CONFIGFLAGS\r\n");
    }

    put("[GetDeviceInstanceId]\r\n");
    {
        char tiny[8];
        d.cbSize = sizeof d;
        SetupDiEnumDeviceInfo(set, 0, &d);
        required = 0xDEAD;
        SetLastError(0x1234);
        ok = SetupDiGetDeviceInstanceIdA(set, &d, 0, 0, &required);
        put("NULL buffer: %d, error %lx, required %lx\r\n", ok, GetLastError(), required);
        required = 0xDEAD;
        lstrcpyA(id, "(unchanged)");
        SetLastError(0x1234);
        ok = SetupDiGetDeviceInstanceIdA(set, &d, id, sizeof id, &required);
        put("buffer of 512: %d, error %lx, required %lx, \"%s\"\r\n", ok, GetLastError(),
            required, id);
        required = 0xDEAD;
        lstrcpyA(tiny, "(unch)");
        SetLastError(0x1234);
        ok = SetupDiGetDeviceInstanceIdA(set, &d, tiny, sizeof tiny, &required);
        put("buffer of 8: %d, error %lx, required %lx, \"%s\"\r\n", ok, GetLastError(),
            required, tiny);
        d.cbSize = 0;
        SetLastError(0x1234);
        ok = SetupDiGetDeviceInstanceIdA(set, &d, id, sizeof id, 0);
        put("cbSize 0: %d, error %lx\r\n", ok, GetLastError());
        d.cbSize = sizeof d;
    }

    put("[DestroyDeviceInfoList]\r\n");
    SetLastError(0x1234);
    ok = SetupDiDestroyDeviceInfoList(set);
    put("the set: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiDestroyDeviceInfoList(present);
    put("present: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiDestroyDeviceInfoList(set);
    put("the set again: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiDestroyDeviceInfoList(INVALID_HANDLE_VALUE);
    put("INVALID_HANDLE_VALUE: %d, error %lx\r\n", ok, GetLastError());
}

void start(void)
{
    HMODULE setupapi;
    CreateDirectoryA("C:\\SADEV", 0);
    log = CreateFileA("C:\\SADEV\\SADEV.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("SADEV: SETUPAPI's SetupCopyOEMInfA and SetupDi functions\r\n");
    setupapi = LoadLibraryA("SETUPAPI.DLL");
    copy_oem = (COPYOEM)GetProcAddress(setupapi, "SetupCopyOEMInfA");

    CreateDirectoryA("C:\\SADEV\\A", 0);
    CreateDirectoryA("C:\\SADEV\\B", 0);
    write_file("C:\\SADEV\\A\\PROBE.INF", INF_A);
    write_file("C:\\SADEV\\B\\PROBE.INF", INF_B);
    write_file("C:\\SADEV\\A\\NOPROV.INF", INF_C);
    write_file("C:\\SADEV\\A\\DXTEST.INF", INF_A);

    put("[CopyOEMInf]\r\n");
    list("C:\\WINDOWS\\INF\\OTHER\\*.*");
    list("C:\\WINDOWS\\INF\\OEM*.INF");
    copy("dxupdate's call", "C:\\SADEV\\A\\DXTEST.INF", SPOST_PATH, 0, MAX_PATH, 0, 0, INF_A);
    copy("first", "C:\\SADEV\\A\\PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_A);
    copy("again", "C:\\SADEV\\A\\PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_A);
    copy("NOOVERWRITE", "C:\\SADEV\\A\\PROBE.INF", SPOST_PATH, SP_COPY_NOOVERWRITE, MAX_PATH, 1,
         1, INF_A);
    copy("other file, same name", "C:\\SADEV\\B\\PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1,
         INF_B);
    copy("no provider", "C:\\SADEV\\A\\NOPROV.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_C);
    copy("SPOST_NONE", "C:\\SADEV\\A\\PROBE.INF", SPOST_NONE, 0, MAX_PATH, 1, 1, INF_A);
    copy("SPOST_URL", "C:\\SADEV\\A\\PROBE.INF", SPOST_URL, 0, MAX_PATH, 1, 1, INF_A);
    copy("media type 7", "C:\\SADEV\\A\\PROBE.INF", 7, 0, MAX_PATH, 1, 1, INF_A);
    copy("NULL buffer", "C:\\SADEV\\A\\PROBE.INF", SPOST_PATH, 0, 0, 1, 1, INF_A);
    copy("buffer of 5", "C:\\SADEV\\A\\PROBE.INF", SPOST_PATH, 0, 5, 1, 1, INF_A);
    copy("missing file", "C:\\SADEV\\A\\MISSING.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    copy("missing folder", "C:\\SADEV\\NONE\\PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    copy("relative name", "PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_A);
    copy("in INF already", "C:\\WINDOWS\\INF\\MOTOWN.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    write_file("C:\\WINDOWS\\INF\\SADEVIN.INF", INF_C);
    copy("the probe's own in INF", "C:\\WINDOWS\\INF\\SADEVIN.INF", SPOST_PATH, 0, MAX_PATH, 1,
         1, INF_C);
    copy("the same, NOOVERWRITE", "C:\\WINDOWS\\INF\\SADEVIN.INF", SPOST_PATH,
         SP_COPY_NOOVERWRITE, MAX_PATH, 1, 1, INF_C);
    list("C:\\WINDOWS\\INF\\OTHER\\*.*");
    list("C:\\WINDOWS\\INF\\OEM*.INF");

    devices();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
