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
   registry values the calls made or changed. A third round (more())
   tries the cases the first two left open. Writes C:\SADEV\SADEV.TXT.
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

/* The registry keys under `path` of HKEY `root`, `depth` levels down,
   with a count; and each key's HardWareKey value where `hw` is set. */
static DWORD walk(HKEY root, const char *path, int depth, int hw)
{
    HKEY k;
    char name[256], sub[512];
    DWORD i, n, count = 0;
    if (RegOpenKeyExA(root, path, 0, KEY_READ, &k))
        return 0;
    if (depth == 0) {
        BYTE data[256];
        DWORD type, size = sizeof data;
        if (hw) {
            if (!RegQueryValueExA(k, "HardWareKey", 0, &type, data, &size))
                put("  %s: %s\r\n", path, data);
        } else {
            put("  %s\r\n", path);
        }
        RegCloseKey(k);
        return 1;
    }
    for (i = 0;; i++) {
        n = sizeof name;
        if (RegEnumKeyExA(k, i, name, &n, 0, 0, 0, 0))
            break;
        wsprintfA(sub, "%s\\%s", path, name);
        count += walk(root, sub, depth - 1, hw);
    }
    RegCloseKey(k);
    return count;
}

static const char *INF_D = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=MEDIA\r\n"
                           "Provider=%Prov%\r\n"
                           "\r\n"
                           "[Strings]\r\n"
                           "Prov=\"Probe Makes\"\r\n";
static const char *INF_E = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=DISPLAY\r\n";
static const char *INF_F = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=SYSTEM\r\n";
static const char *INF_G = "[Version]\r\n"
                           "Signature=\"$CHICAGO$\"\r\n"
                           "Class=PORTS\r\n";

/* SetupGetInfInformationA with a search, and the path it gives. */
static void info(const char *what, const char *name, DWORD search)
{
    BYTE buf[2048];
    DWORD required = 0;
    BOOL ok;
    SetLastError(0x1234);
    ok = SetupGetInfInformationA(name, search, (PSP_INF_INFORMATION)buf, sizeof buf, &required);
    put("%s: %d, error %lx", what, ok, GetLastError());
    if (ok) {
        /* The path follows the entry's header of 24 bytes after the
           style and count. */
        put(", path %s", (char *)buf + 8 + 24);
    }
    put("\r\n");
}

static void get_prop(const char *what, HDEVINFO set, SP_DEVINFO_DATA *d, DWORD prop,
                     DWORD size)
{
    BYTE buf[2048];
    DWORD type = 0xDEAD, required = 0xDEAD, k;
    BOOL ok;
    memset(buf, 0xAA, sizeof buf);
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(set, d, prop, &type, size ? buf : 0, size,
                                           &required);
    put("%s: %d, error %lx, type %lx, required %lx, \"", what, ok, GetLastError(), type,
        required);
    for (k = 0; k < sizeof buf && k < 80 && buf[k] != 0xAA; k++)
        put(buf[k] >= ' ' && buf[k] < 0x7F ? "%c" : buf[k] ? "<%02x>" : "|", buf[k]);
    put("\"\r\n");
}

static void more(void)
{
    HDEVINFO all, present, set;
    SP_DEVINFO_DATA d, other;
    DWORD i, n, attrs;
    BOOL ok;
    char id[512], dest[MAX_PATH], big[1200];
    DWORD required, type;
    HKEY k;
    BYTE data[512];

    put("[Round 3: CopyOEMInf]\r\n");
    /* Same size as PROBE.INF (INF_A), other bytes. */
    write_file("C:\\SADEV\\A\\SAMESIZE.INF", INF_D);
    copy("same size, other bytes", "C:\\SADEV\\A\\SAMESIZE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1,
         INF_D);
    /* A gap: oem1.inf deleted. */
    put("delete oem1.inf: %d\r\n", DeleteFileA("C:\\WINDOWS\\INF\\oem1.inf"));
    write_file("C:\\SADEV\\A\\GAP.INF", INF_E);
    copy("after a gap", "C:\\SADEV\\A\\GAP.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_E);
    list("C:\\WINDOWS\\INF\\OEM*.INF");
    /* The bytes of a Windows INF in the folder, from elsewhere. */
    put("copy MOTOWN.INF: %d\r\n",
        CopyFileA("C:\\WINDOWS\\INF\\MOTOWN.INF", "C:\\SADEV\\A\\MOTOWN2.INF", FALSE));
    copy("bytes of MOTOWN.INF", "C:\\SADEV\\A\\MOTOWN2.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    /* Relative names, from C:\SADEV\A. */
    SetCurrentDirectoryA("C:\\SADEV\\A");
    copy("relative, in the current folder", "PROBE.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_A);
    copy("relative, a name in INF", "SADEVIN.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_C);
    copy("dot relative", ".\\NOPROV.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, INF_C);
    SetCurrentDirectoryA("C:\\");
    copy("INF folder, lower case", "c:\\windows\\inf\\sadevin.inf", SPOST_PATH, 0, MAX_PATH, 1,
         1, INF_C);
    copy("INF folder, short form", "C:\\WINDOWS\\.\\INF\\SADEVIN.INF", SPOST_PATH, 0, MAX_PATH, 1,
         1, INF_C);
    /* A new INF with a buffer too small, and with none. */
    write_file("C:\\SADEV\\A\\NEWSMALL.INF", INF_F);
    copy("new INF, buffer of 5", "C:\\SADEV\\A\\NEWSMALL.INF", SPOST_PATH, 0, 5, 1, 1, INF_F);
    list("C:\\WINDOWS\\INF\\OEM*.INF");
    write_file("C:\\SADEV\\A\\NEWNULL.INF", INF_G);
    copy("new INF, NULL buffer", "C:\\SADEV\\A\\NEWNULL.INF", SPOST_PATH, 0, 0, 1, 1, INF_G);
    list("C:\\WINDOWS\\INF\\OEM*.INF");
    /* NOOVERWRITE with no copy; DELETESOURCE; media 3; NULL source. */
    write_file("C:\\SADEV\\A\\NOOVER.INF", "[Version]\r\nSignature=\"$CHICAGO$\"\r\nClass=NET\r\n");
    copy("new INF, NOOVERWRITE", "C:\\SADEV\\A\\NOOVER.INF", SPOST_PATH, SP_COPY_NOOVERWRITE,
         MAX_PATH, 1, 1, 0);
    write_file("C:\\SADEV\\A\\DELSRC.INF", "[Version]\r\nSignature=\"$CHICAGO$\"\r\nClass=HDC\r\n");
    copy("DELETESOURCE", "C:\\SADEV\\A\\DELSRC.INF", SPOST_PATH, SP_COPY_DELETESOURCE, MAX_PATH,
         1, 1, 0);
    put("  source after: %lx\r\n", GetFileAttributesA("C:\\SADEV\\A\\DELSRC.INF"));
    copy("media type 3", "C:\\SADEV\\A\\PROBE.INF", 3, 0, MAX_PATH, 1, 1, INF_A);
    copy("NULL source", 0, SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    write_file("C:\\SADEV\\A\\NOTINF.INF", "this is no INF file\r\n");
    copy("not an INF", "C:\\SADEV\\A\\NOTINF.INF", SPOST_PATH, 0, MAX_PATH, 1, 1, 0);
    list("C:\\WINDOWS\\INF\\OEM*.*");
    list("C:\\WINDOWS\\INF\\*.PNF");

    put("[Round 3: folders and registry]\r\n");
    attrs = GetFileAttributesA("C:\\WINDOWS\\INF");
    put("C:\\WINDOWS\\INF attributes: %lx\r\n", attrs);
    put("C:\\WINDOWS\\FONTS attributes: %lx\r\n", GetFileAttributesA("C:\\WINDOWS\\FONTS"));
    n = sizeof data;
    type = 0;
    data[0] = 0;
    if (!RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\Windows\\CurrentVersion", 0,
                       KEY_READ, &k)) {
        LONG r = RegQueryValueExA(k, "DevicePath", 0, &type, data, &n);
        put("DevicePath: %ld, type %lu, \"%s\"\r\n", r, type, r ? "" : (char *)data);
        RegCloseKey(k);
    }
    /* One name in the INF folder and the system folder, different. */
    write_file("C:\\WINDOWS\\INF\\SABOTH.INF", INF_E);
    write_file("C:\\WINDOWS\\SYSTEM\\SABOTH.INF", INF_F);
    info("SABOTH.INF, search 3", "SABOTH.INF", INFINFO_DEFAULT_SEARCH);
    info("SABOTH.INF, search 4", "SABOTH.INF", INFINFO_REVERSE_DEFAULT_SEARCH);
    info("SABOTH.INF, search 5", "SABOTH.INF", INFINFO_INF_PATH_LIST_SEARCH);
    DeleteFileA("C:\\WINDOWS\\INF\\SABOTH.INF");
    DeleteFileA("C:\\WINDOWS\\SYSTEM\\SABOTH.INF");
    put("HKLM\\Enum, three levels:\r\n");
    n = walk(HKEY_LOCAL_MACHINE, "Enum", 3, 0);
    put("  %lu keys\r\n", n);
    put("HKEY_DYN_DATA\\Config Manager\\Enum:\r\n");
    n = walk(HKEY_DYN_DATA, "Config Manager\\Enum", 1, 1);
    put("  %lu keys\r\n", n);

    put("[Round 3: devices]\r\n");
    all = SetupDiGetClassDevsA(0, 0, 0, DIGCF_ALLCLASSES);
    present = SetupDiGetClassDevsA(0, 0, 0, DIGCF_ALLCLASSES | DIGCF_PRESENT);
    put("present devices with DevInst:\r\n");
    for (i = 0;; i++) {
        d.cbSize = sizeof d;
        if (!SetupDiEnumDeviceInfo(present, i, &d))
            break;
        SetupDiGetDeviceInstanceIdA(present, &d, id, sizeof id, 0);
        put("  %lu %08lx %s\r\n", i, d.DevInst, id);
    }
    put("first devices of every class with DevInst:\r\n");
    for (i = 0; i < 8; i++) {
        d.cbSize = sizeof d;
        if (!SetupDiEnumDeviceInfo(all, i, &d))
            break;
        SetupDiGetDeviceInstanceIdA(all, &d, id, sizeof id, 0);
        put("  %lu %08lx %s\r\n", i, d.DevInst, id);
    }
    {
        /* Flags and enumerators not tried before. */
        static const struct {
            const char *what, *enumerator;
            DWORD flags;
            int system_class;
        } cases[] = {
            {"PCI, present, no class", "PCI", DIGCF_PRESENT, 0},
            {"PCI, no flags, no class", "PCI", 0, 0},
            {"no class, present", 0, DIGCF_PRESENT, 0},
            {"System class, DEFAULT", 0, DIGCF_DEFAULT, 1},
            {"System class, DEFAULT|PRESENT", 0, DIGCF_DEFAULT | DIGCF_PRESENT, 1},
            {"empty enumerator, all classes", "", DIGCF_ALLCLASSES, 0},
            {"all classes, flag 20h", 0, DIGCF_ALLCLASSES | 0x20, 0},
            {"all classes, flag 80h", 0, DIGCF_ALLCLASSES | 0x80, 0},
            {"all classes, flag 100h", 0, DIGCF_ALLCLASSES | 0x100, 0},
            {"System class, DEVICEINTERFACE", 0, DIGCF_DEVICEINTERFACE, 1},
        };
        static const GUID system = {0x4d36e97d, 0xe325, 0x11ce,
                                    {0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18}};
        for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
            DWORD count = 0;
            SetLastError(0x1234);
            set = SetupDiGetClassDevsA(cases[i].system_class ? &system : 0, cases[i].enumerator,
                                       0, cases[i].flags);
            put("%s: ", cases[i].what);
            if (set == INVALID_HANDLE_VALUE) {
                put("INVALID, error %lx\r\n", GetLastError());
                continue;
            }
            put("a handle, error %lx", GetLastError());
            for (;; count++) {
                d.cbSize = sizeof d;
                if (!SetupDiEnumDeviceInfo(set, count, &d))
                    break;
            }
            put(", %lu devices\r\n", count);
            SetupDiDestroyDeviceInfoList(set);
        }
    }

    put("[Round 3: properties]\r\n");
    d.cbSize = sizeof d;
    SetupDiEnumDeviceInfo(all, 0, &d);
    SetupDiGetDeviceInstanceIdA(all, &d, id, sizeof id, 0);
    put("device 0: %s\r\n", id);
    for (i = 3; i < 0x20; i++) {
        char what[64];
        if (i == 7 || i == 8 || i == 9 || i == 0xA || i == 0xB || i == 0xC || i == 0x10)
            continue;
        wsprintfA(what, "property %lxh", i);
        get_prop(what, all, &d, i, 400);
    }
    /* A device with Capabilities: the first whose key has it. */
    for (i = 0;; i++) {
        other.cbSize = sizeof other;
        if (!SetupDiEnumDeviceInfo(all, i, &other))
            break;
        SetupDiGetDeviceInstanceIdA(all, &other, id, sizeof id, 0);
        wsprintfA(dest, "Enum\\%s", id);
        if (!RegOpenKeyExA(HKEY_LOCAL_MACHINE, dest, 0, KEY_READ, &k)) {
            n = sizeof data;
            if (!RegQueryValueExA(k, "Capabilities", 0, &type, data, &n)) {
                RegCloseKey(k);
                put("device %lu with Capabilities (type %lu, %lu bytes): %s\r\n", i, type, n,
                    id);
                get_prop("  CAPABILITIES", all, &other, 0x0F, 400);
                break;
            }
            RegCloseKey(k);
        }
    }
    {
        /* The NULL buffer's type; a HardwareID buffer of D - 1. */
        DWORD size = 0;
        type = 0xDEAD;
        required = 0xDEAD;
        SetLastError(0x1234);
        ok = SetupDiGetDeviceRegistryPropertyA(all, &d, SPDRP_HARDWAREID, &type, 0, 100,
                                               &required);
        put("NULL buffer, size 100: %d, error %lx, type %lx, required %lx\r\n", ok,
            GetLastError(), type, required);
        SetupDiGetDeviceRegistryPropertyA(all, &d, SPDRP_HARDWAREID, &type, 0, 0, &size);
        wsprintfA(dest, "HARDWAREID, buffer of %lu (query %lu)", size - 2, size);
        get_prop(dest, all, &d, SPDRP_HARDWAREID, size - 2);
        get_prop("HARDWAREID, buffer of 1", all, &d, SPDRP_HARDWAREID, 1);
        get_prop("HARDWAREID, buffer of 2", all, &d, SPDRP_HARDWAREID, 2);
    }
    /* Arguments not tried before. */
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA((HDEVINFO)0x1234, &d, SPDRP_HARDWAREID, &type, data,
                                           sizeof data, &required);
    put("Get, bad handle: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiGetDeviceRegistryPropertyA(all, 0, SPDRP_HARDWAREID, &type, data, sizeof data,
                                           &required);
    put("Get, NULL data: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiSetDeviceRegistryPropertyA((HDEVINFO)0x1234, &d, SPDRP_FRIENDLYNAME,
                                           (BYTE *)"X", 2);
    put("Set, bad handle: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiGetDeviceInstanceIdA((HDEVINFO)0x1234, &d, id, sizeof id, 0);
    put("InstanceId, bad handle: %d, error %lx\r\n", ok, GetLastError());
    SetLastError(0x1234);
    ok = SetupDiGetDeviceInstanceIdA(all, 0, id, sizeof id, 0);
    put("InstanceId, NULL data: %d, error %lx\r\n", ok, GetLastError());
    /* The present set's last device passed to the all-classes set. */
    for (i = 0;; i++) {
        other.cbSize = sizeof other;
        if (!SetupDiEnumDeviceInfo(present, i + 1, &other))
            break;
    }
    other.cbSize = sizeof other;
    SetupDiEnumDeviceInfo(present, i, &other);
    SetupDiGetDeviceInstanceIdA(present, &other, id, sizeof id, 0);
    put("present set's device %lu: %s\r\n", i, id);
    lstrcpyA(id, "(unchanged)");
    SetLastError(0x1234);
    ok = SetupDiGetDeviceInstanceIdA(all, &other, id, sizeof id, 0);
    put("  read through the all-classes set: %d, error %lx, %s\r\n", ok, GetLastError(), id);
    d.cbSize = 0;
    SetLastError(0x1234);
    ok = SetupDiEnumDeviceInfo(all, 100000, &d);
    put("Enum, cbSize 0, past the end: %d, error %lx\r\n", ok, GetLastError());

    put("[Round 3: Set]\r\n");
    d.cbSize = sizeof d;
    SetupDiEnumDeviceInfo(all, 0, &d);
    SetupDiGetDeviceInstanceIdA(all, &d, id, sizeof id, 0);
    put("device 0: %s\r\n", id);
    enum_value(id, "Mfg");
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, SPDRP_MFG, (BYTE *)"Probe Mfg", 10);
    put("set MFG: %d, error %lx\r\n", ok, GetLastError());
    enum_value(id, "Mfg");
    enum_value(id, "FriendlyName");
    lstrcpyA(big, "Ab");
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, SPDRP_FRIENDLYNAME, (BYTE *)big, 8);
    put("set FRIENDLYNAME \"Ab\" with size 8: %d, error %lx\r\n", ok, GetLastError());
    enum_value(id, "FriendlyName");
    memset(big, 'x', sizeof big);
    big[sizeof big - 1] = 0;
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, SPDRP_FRIENDLYNAME, (BYTE *)big, sizeof big);
    put("set FRIENDLYNAME of 1200 bytes: %d, error %lx\r\n", ok, GetLastError());
    {
        DWORD size = 0;
        SetupDiGetDeviceRegistryPropertyA(all, &d, SPDRP_FRIENDLYNAME, &type, 0, 0, &size);
        put("  its size query: %lu\r\n", size);
    }
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, SPDRP_COMPATIBLEIDS,
                                           (BYTE *)"*PNPC\0*PNPD\0", 13);
    put("set COMPATIBLEIDS, two IDs: %d, error %lx\r\n", ok, GetLastError());
    enum_value(id, "CompatibleIDs");
    {
        DWORD size = 0, k;
        SetupDiGetDeviceRegistryPropertyA(all, &d, SPDRP_COMPATIBLEIDS, &type, 0, 0, &size);
        for (k = size - 2; k <= size + 1; k++) {
            wsprintfA(dest, "COMPATIBLEIDS, buffer of %lu (query %lu)", k, size);
            get_prop(dest, all, &d, SPDRP_COMPATIBLEIDS, k);
        }
    }
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, 0x0D, (BYTE *)"Slot 1", 7);
    put("set LOCATION_INFORMATION: %d, error %lx\r\n", ok, GetLastError());
    enum_value(id, "LocationInformation");
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, 0x04, (BYTE *)"Probe", 6);
    put("set SERVICE: %d, error %lx\r\n", ok, GetLastError());
    ok = SetupDiSetDeviceRegistryPropertyA(all, &d, 0x10, (BYTE *)"\x07\0\0\0", 4);
    put("set UI_NUMBER: %d, error %lx\r\n", ok, GetLastError());
    get_prop("UI_NUMBER after", all, &d, 0x10, 400);
    SetupDiDestroyDeviceInfoList(present);
    SetupDiDestroyDeviceInfoList(all);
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
    more();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
