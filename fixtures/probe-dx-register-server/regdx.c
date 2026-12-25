/* What DirectX's DINPUT.DLL, DPLAYX.DLL, DINPUT8.DLL and DPNET.DLL
   export for self-registration, and what their DllRegisterServer and
   DllUnregisterServer return and change in the registry (#4838).

   For each DLL: LoadLibraryA, its export table, GetProcAddress of the
   two functions, then DllUnregisterServer twice and DllRegisterServer
   twice, each with its HRESULT, the bytes of arguments it left on the
   stack, and the lines of the registry it added and removed. The
   registry is all of HKEY_LOCAL_MACHINE (HKEY_CLASSES_ROOT is its
   Software\Classes key) and HKEY_USERS, a line for each key and for
   each value with its data in full.

   Then, for DINPUT.DLL and DINPUT8.DLL, the two functions again with
   their classes changed first (dinput_cases), and for DPLAYX.DLL its
   DllRegisterServer with the classes it serves and DirectPlay's key
   deleted first (dplayx_cases). Each change made before a call is
   logged with its result and as the lines it changed.

   Writes C:\REGDX\REGDX.TXT and ends it with "done". Built without the
   C runtime (build.cmd), with imports from KERNEL32, ADVAPI32 and
   USER32 only. */
#include <windows.h>

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    volatile char *b = (volatile char *)p;
    while (n--)
        *b++ = (char)c;
    return p;
}

static HANDLE log;

/* A small vsprintf: %s %c %d %u %X %%, with l, a 0 flag and a width. */
static int fmt(char *out, int max, const char *f, va_list ap)
{
    int n = 0;
    while (*f && n < max - 1) {
        char pad = ' ', num[16], *s;
        int width = 0, len, neg = 0, i;
        unsigned long v;
        if (*f != '%') {
            out[n++] = *f++;
            continue;
        }
        f++;
        if (*f == '0') {
            pad = '0';
            f++;
        }
        while (*f >= '0' && *f <= '9')
            width = width * 10 + (*f++ - '0');
        if (*f == 'l')
            f++;
        s = num;
        len = 0;
        switch (*f) {
        case 's':
            s = va_arg(ap, char *);
            if (!s)
                s = "(null)";
            len = lstrlenA(s);
            break;
        case 'c':
            num[0] = (char)va_arg(ap, int);
            len = 1;
            break;
        case 'd':
        case 'u':
        case 'X':
            v = va_arg(ap, unsigned long);
            if (*f == 'd' && (long)v < 0) {
                neg = 1;
                v = (unsigned long)-(long)v;
            }
            i = 16;
            do {
                unsigned long d = *f == 'X' ? v % 16 : v % 10;
                num[--i] = (char)(d < 10 ? '0' + d : 'A' + d - 10);
                v = *f == 'X' ? v / 16 : v / 10;
            } while (v);
            if (neg)
                num[--i] = '-';
            s = num + i;
            len = 16 - i;
            break;
        default:
            num[0] = *f;
            len = 1;
        }
        if (*f)
            f++;
        for (; width > len && n < max - 1; width--)
            out[n++] = pad;
        for (i = 0; i < len && n < max - 1; i++)
            out[n++] = s[i];
    }
    out[n] = 0;
    return n;
}

static int sfmt(char *out, int max, const char *f, ...)
{
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(out, max, f, ap);
    va_end(ap);
    return n;
}

/* Each line goes to the file as it is made, so a crash keeps those
   before it. */
static void put(const char *f, ...)
{
    char line[2048];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(line, sizeof line, f, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* ---- The registry ---- */

/* A snapshot: its lines, one after another in `buf`, and a hash table
   of them for the comparison. */
#define SNAP_BYTES (24 * 1024 * 1024)
#define SNAP_LINES (256 * 1024)
#define HASH_SLOTS (512 * 1024)
typedef struct {
    char *buf;
    char **line;
    DWORD *slot; /* a line's index + 1, or 0 */
    int used, count, full;
} Snap;

static Snap snaps[2];

static DWORD hash(const char *s)
{
    DWORD h = 2166136261u;
    while (*s)
        h = (h ^ (BYTE)*s++) * 16777619u;
    return h;
}

static int find(const Snap *s, const char *text)
{
    DWORD i = hash(text) & (HASH_SLOTS - 1);
    while (s->slot[i]) {
        if (!lstrcmpA(s->line[s->slot[i] - 1], text))
            return 1;
        i = (i + 1) & (HASH_SLOTS - 1);
    }
    return 0;
}

static void snap_add(Snap *s, const char *text)
{
    int n = lstrlenA(text) + 1;
    DWORD i;
    if (s->count >= SNAP_LINES || s->used + n > SNAP_BYTES) {
        s->full = 1;
        return;
    }
    lstrcpyA(s->buf + s->used, text);
    s->line[s->count] = s->buf + s->used;
    s->used += n;
    i = hash(text) & (HASH_SLOTS - 1);
    while (s->slot[i])
        i = (i + 1) & (HASH_SLOTS - 1);
    s->slot[i] = ++s->count;
}

static BYTE regdata[16384];
static char regline[16384 * 3 + 1024];

/* Adds a key, every value of it and its subkeys, named by `name`. An
   enumeration that ends with another error than ERROR_NO_MORE_ITEMS
   adds a line with the error. */
static void snap_tree(Snap *s, HKEY root, const char *path, const char *name)
{
    HKEY k;
    DWORD i, j, type, nlen, dlen;
    LONG r;
    char vname[512], sub[512], subpath[1024], subname[1024];
    FILETIME ft;

    if (RegOpenKeyExA(root, path, 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    sfmt(regline, sizeof regline, "%s (key)", name);
    snap_add(s, regline);
    for (i = 0;; i++) {
        nlen = sizeof vname;
        dlen = sizeof regdata - 1;
        r = RegEnumValueA(k, i, vname, &nlen, 0, &type, regdata, &dlen);
        if (r == ERROR_NO_MORE_ITEMS)
            break;
        if (r != ERROR_SUCCESS) {
            sfmt(regline, sizeof regline, "%s: RegEnumValueA %lu failed with %ld", name, i,
                 r);
            snap_add(s, regline);
            break;
        }
        regdata[dlen] = 0;
        if (type == REG_SZ || type == REG_EXPAND_SZ) {
            sfmt(regline, sizeof regline, "%s [%s] = \"%s\" (type %lu, %lu bytes)", name,
                 vname, (char *)regdata, type, dlen);
        } else if (type == REG_DWORD && dlen == 4) {
            sfmt(regline, sizeof regline, "%s [%s] = dword %08lX", name, vname,
                 *(DWORD *)regdata);
        } else {
            int n = sfmt(regline, sizeof regline, "%s [%s] = type %lu, %lu bytes:", name,
                         vname, type, dlen);
            for (j = 0; j < dlen; j++)
                n += sfmt(regline + n, sizeof regline - n, " %02X", regdata[j]);
        }
        snap_add(s, regline);
    }
    for (i = 0;; i++) {
        nlen = sizeof sub;
        r = RegEnumKeyExA(k, i, sub, &nlen, 0, 0, 0, &ft);
        if (r == ERROR_NO_MORE_ITEMS)
            break;
        if (r != ERROR_SUCCESS) {
            sfmt(regline, sizeof regline, "%s: RegEnumKeyExA %lu failed with %ld", name, i, r);
            snap_add(s, regline);
            break;
        }
        if (path[0])
            sfmt(subpath, sizeof subpath, "%s\\%s", path, sub);
        else
            lstrcpyA(subpath, sub);
        sfmt(subname, sizeof subname, "%s\\%s", name, sub);
        snap_tree(s, root, subpath, subname);
    }
    RegCloseKey(k);
}

static void snapshot(Snap *s)
{
    s->used = s->count = s->full = 0;
    memset(s->slot, 0, HASH_SLOTS * sizeof(DWORD));
    snap_tree(s, HKEY_LOCAL_MACHINE, "", "HKLM");
    snap_tree(s, HKEY_USERS, "", "HKU");
}

/* The latest snapshot is snaps[cur]. */
static int cur;

/* Takes a new snapshot and logs how it differs from the latest one,
   then keeps it as the latest. */
static void changes(void)
{
    Snap *old = &snaps[cur], *now = &snaps[cur ^ 1];
    int i, n = 0;
    snapshot(now);
    if (now->full)
        put("    (the snapshot is full: lines past %d are missing)\r\n", now->count);
    for (i = 0; i < old->count; i++)
        if (!find(now, old->line[i])) {
            put("    removed: %s\r\n", old->line[i]);
            n++;
        }
    for (i = 0; i < now->count; i++)
        if (!find(old, now->line[i])) {
            put("    added: %s\r\n", now->line[i]);
            n++;
        }
    if (!n)
        put("    no change (%d lines)\r\n", now->count);
    cur ^= 1;
}

/* ---- Calls ---- */

/* Calls `fn` with no arguments and returns EAX. *left is how many bytes
   the function left on the stack. */
static DWORD call0(void *fn, int *left)
{
    DWORD before, after, r;
    __asm {
        mov before, esp
        call fn
        mov r, eax
        mov after, esp
        mov esp, before
    }
    *left = (int)(before - after);
    return r;
}

static void exports(HMODULE h)
{
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)h;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)((BYTE *)h + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY *dir = &nt->OptionalHeader.DataDirectory[0];
    IMAGE_EXPORT_DIRECTORY *ex;
    DWORD i, j, *funcs, *nameptrs;
    WORD *ords;

    if (!dir->VirtualAddress) {
        put("  no export table\r\n");
        return;
    }
    ex = (IMAGE_EXPORT_DIRECTORY *)((BYTE *)h + dir->VirtualAddress);
    funcs = (DWORD *)((BYTE *)h + ex->AddressOfFunctions);
    nameptrs = (DWORD *)((BYTE *)h + ex->AddressOfNames);
    ords = (WORD *)((BYTE *)h + ex->AddressOfNameOrdinals);
    put("  export table: name \"%s\", ordinal base %lu, %lu functions, %lu names\r\n",
        (char *)h + ex->Name, ex->Base, ex->NumberOfFunctions, ex->NumberOfNames);
    for (i = 0; i < ex->NumberOfFunctions; i++) {
        const char *nm = "(no name)";
        if (!funcs[i])
            continue;
        for (j = 0; j < ex->NumberOfNames; j++)
            if (ords[j] == i)
                nm = (char *)h + nameptrs[j];
        put("    ordinal %lu: %s\r\n", ex->Base + i, nm);
    }
}

static void reg_call(void *fn, const char *name)
{
    int left;
    DWORD hr;
    if (!fn) {
        put("  %s: not exported\r\n", name);
        return;
    }
    SetLastError(0x1234);
    hr = call0(fn, &left);
    put("  %s: %08lX, stack left %d, last error %lu\r\n", name, hr, left, GetLastError());
    changes();
}

/* ---- Setting up the registry for a call ---- */

static void set_sz(const char *path, const char *value, const char *data)
{
    HKEY k;
    LONG r = RegCreateKeyExA(HKEY_CLASSES_ROOT, path, 0, 0, 0, KEY_ALL_ACCESS, 0, &k, 0);
    if (r == ERROR_SUCCESS) {
        r = RegSetValueExA(k, value, 0, REG_SZ, (const BYTE *)data, lstrlenA(data) + 1);
        RegCloseKey(k);
    }
    put("  set HKCR\\%s [%s] = \"%s\": %ld\r\n", path, value ? value : "", data, r);
}

static void delete_key(HKEY root, const char *rootname, const char *path)
{
    LONG r = RegDeleteKeyA(root, path);
    put("  delete %s\\%s: %ld\r\n", rootname, path, r);
}

/* Deletes each HKCR\CLSID key whose InProcServer32 names `dll`. */
static void delete_classes_of(const char *dll)
{
    HKEY k;
    DWORD i, len;
    char sub[256], path[512], data[512];
    static char found[64][256];
    int n = 0, f;
    if (RegOpenKeyExA(HKEY_CLASSES_ROOT, "CLSID", 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    for (i = 0; n < 64; i++) {
        len = sizeof sub;
        if (RegEnumKeyExA(k, i, sub, &len, 0, 0, 0, 0) != ERROR_SUCCESS)
            break;
        sfmt(path, sizeof path, "CLSID\\%s\\InProcServer32", sub);
        len = sizeof data;
        if (RegQueryValueA(HKEY_CLASSES_ROOT, path, data, (LONG *)&len) != ERROR_SUCCESS)
            continue;
        CharLowerA(data);
        for (f = 0; data[f]; f++)
            if (!lstrcmpA(data + f, dll) && (f == 0 || data[f - 1] == '\\')) {
                lstrcpyA(found[n++], sub);
                break;
            }
    }
    RegCloseKey(k);
    for (f = 0; f < n; f++) {
        sfmt(path, sizeof path, "CLSID\\%s", found[f]);
        delete_key(HKEY_CLASSES_ROOT, "HKCR", path);
    }
    put("  %d classes name %s\r\n", n, dll);
}

/* DINPUT's and DINPUT8's two classes. */
static const char *const di_classes[2][2] = {
    {"CLSID\\{25E609E0-B259-11CF-BFC7-444553540000}",
     "CLSID\\{25E609E1-B259-11CF-BFC7-444553540000}"},
    {"CLSID\\{25E609E4-B259-11CF-BFC7-444553540000}",
     "CLSID\\{25E609E5-B259-11CF-BFC7-444553540000}"},
};

/* DINPUT's or DINPUT8's functions with the classes changed first:
   other data in the first class's values and an extra value, then the
   second class missing, then the first class without InProcServer32,
   then the first class missing, then both classes with a value and a
   subkey of their own and InProcServer32 with a value more; then the
   second class alone with a value more, a subkey more, a value more on
   InProcServer32, no InProcServer32, or two values and two subkeys,
   one of each or three values and five subkeys more, and the first
   class holding another server's name, path and threading model. */
static void dinput_cases(void *reg, void *unreg, int eight)
{
    const char *c0 = di_classes[eight][0], *c1 = di_classes[eight][1];
    char ips[256], sub[256];
    int i, j;
    sfmt(ips, sizeof ips, "%s\\InProcServer32", c0);
    put(" the first class's values changed and one added:\r\n");
    set_sz(c0, 0, "Probe name");
    set_sz(c0, "ProbeValue", "probe");
    set_sz(ips, 0, "C:\\PROBE.DLL");
    set_sz(ips, "ThreadingModel", "Apartment");
    changes();
    reg_call(reg, "DllRegisterServer");
    put(" the second class missing:\r\n");
    delete_key(HKEY_CLASSES_ROOT, "HKCR", c1);
    changes();
    reg_call(unreg, "DllUnregisterServer");
    reg_call(reg, "DllRegisterServer");
    put(" the second class missing, for DllRegisterServer:\r\n");
    delete_key(HKEY_CLASSES_ROOT, "HKCR", c1);
    changes();
    reg_call(reg, "DllRegisterServer");
    put(" the first class without InProcServer32:\r\n");
    delete_key(HKEY_CLASSES_ROOT, "HKCR", ips);
    changes();
    reg_call(unreg, "DllUnregisterServer");
    reg_call(reg, "DllRegisterServer");
    put(" the first class missing:\r\n");
    delete_key(HKEY_CLASSES_ROOT, "HKCR", c0);
    changes();
    reg_call(unreg, "DllUnregisterServer");
    reg_call(reg, "DllRegisterServer");
    put(" both classes with a value and a key more, InProcServer32 with a "
        "value more:\r\n");
    for (i = 0; i < 2; i++) {
        const char *c = di_classes[eight][i];
        sfmt(ips, sizeof ips, "%s\\InProcServer32", c);
        set_sz(c, "ProbeValue", "probe");
        sfmt(sub, sizeof sub, "%s\\ProbeKey", c);
        set_sz(sub, 0, "probe");
        set_sz(ips, "ProbeValue", "probe");
    }
    changes();
    reg_call(unreg, "DllUnregisterServer");
    put(" both classes deleted:\r\n");
    delete_key(HKEY_CLASSES_ROOT, "HKCR", c0);
    delete_key(HKEY_CLASSES_ROOT, "HKCR", c1);
    changes();
    reg_call(reg, "DllRegisterServer");
    /* The second class alone with one thing more or less, each case
       from freshly registered classes. */
    for (i = 0; i < 8; i++) {
        static const char *const what[8] = {
            "a value more on its key", "a subkey more", "a value more on its "
            "InProcServer32", "no InProcServer32", "another server's data",
            "two values and two subkeys more", "a value and a subkey more",
            "three values and five subkeys more"};
        /* The values and subkeys more of cases 5 to 7. */
        static const int values[8] = {0, 0, 0, 0, 0, 2, 1, 3};
        static const int subkeys[8] = {0, 0, 0, 0, 0, 2, 1, 5};
        const char *c = i == 4 ? c0 : c1;
        put(" the %s class with %s:\r\n", i == 4 ? "first" : "second", what[i]);
        sfmt(ips, sizeof ips, "%s\\InProcServer32", c);
        sfmt(sub, sizeof sub, "%s\\ProbeKey", c);
        if (i == 0)
            set_sz(c, "ProbeValue", "probe");
        if (i == 1)
            set_sz(sub, 0, "probe");
        if (i == 2)
            set_sz(ips, "ProbeValue", "probe");
        if (i == 3)
            delete_key(HKEY_CLASSES_ROOT, "HKCR", ips);
        for (j = 0; j < values[i]; j++) {
            char name[32];
            sfmt(name, sizeof name, "ProbeValue%d", j + 1);
            set_sz(c, name, "probe");
        }
        for (j = 0; j < subkeys[i]; j++) {
            char key[300];
            sfmt(key, sizeof key, "%s\\ProbeKey%d", c, j + 1);
            set_sz(key, 0, "probe");
        }
        if (i == 4) {
            set_sz(c, 0, "Probe name");
            set_sz(ips, 0, "C:\\PROBE.DLL");
            set_sz(ips, "ThreadingModel", "Apartment");
        }
        changes();
        reg_call(unreg, "DllUnregisterServer");
        put(" both classes deleted:\r\n");
        delete_key(HKEY_CLASSES_ROOT, "HKCR", c0);
        delete_key(HKEY_CLASSES_ROOT, "HKCR", c1);
        changes();
        reg_call(reg, "DllRegisterServer");
    }
}

/* DPLAYX's DllRegisterServer with its classes and DirectPlay's key
   gone, so that what it writes shows. */
static void dplayx_cases(void *reg)
{
    put(" the classes of dplayx.dll and HKLM\\Software\\Microsoft\\DirectPlay "
        "deleted:\r\n");
    delete_classes_of("dplayx.dll");
    delete_key(HKEY_LOCAL_MACHINE, "HKLM", "Software\\Microsoft\\DirectPlay");
    changes();
    reg_call(reg, "DllRegisterServer");
}

static const char *const dlls[] = {"dinput.dll", "dplayx.dll", "dinput8.dll", "dpnet.dll"};

static void probe(const char *name)
{
    HMODULE h;
    void *reg, *unreg;
    SetLastError(0x1234);
    h = LoadLibraryA(name);
    put("%s: LoadLibraryA %s, err %lu\r\n", name, h ? "loaded" : "NULL",
        h ? 0 : GetLastError());
    if (!h)
        return;
    exports(h);
    reg = (void *)GetProcAddress(h, "DllRegisterServer");
    unreg = (void *)GetProcAddress(h, "DllUnregisterServer");
    put("  GetProcAddress DllRegisterServer: %s, DllUnregisterServer: %s\r\n",
        reg ? "found" : "NULL", unreg ? "found" : "NULL");
    reg_call(unreg, "DllUnregisterServer");
    reg_call(unreg, "DllUnregisterServer again");
    reg_call(reg, "DllRegisterServer");
    reg_call(reg, "DllRegisterServer again");
    if (reg && unreg && !lstrcmpA(name, "dinput.dll"))
        dinput_cases(reg, unreg, 0);
    if (reg && unreg && !lstrcmpA(name, "dinput8.dll"))
        dinput_cases(reg, unreg, 1);
    if (reg && !lstrcmpA(name, "dplayx.dll"))
        dplayx_cases(reg);
    FreeLibrary(h);
}

void start(void)
{
    DWORD type, len, i;
    HKEY k;
    char dx[64];
    OSVERSIONINFOA os;

    CreateDirectoryA("C:\\REGDX", 0);
    log = CreateFileA("C:\\REGDX\\REGDX.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    put("GetVersionExA %lu.%lu.%lu \"%s\"\r\n", os.dwMajorVersion, os.dwMinorVersion,
        os.dwBuildNumber & 0xFFFF, os.szCSDVersion);
    dx[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &k) ==
        ERROR_SUCCESS) {
        len = sizeof dx - 1;
        if (RegQueryValueExA(k, "Version", 0, &type, (BYTE *)dx, &len) == ERROR_SUCCESS)
            dx[len] = 0;
        RegCloseKey(k);
    }
    put("DirectX Version \"%s\"\r\n", dx);
    for (i = 0; i < 2; i++) {
        snaps[i].buf = VirtualAlloc(0, SNAP_BYTES, MEM_COMMIT, PAGE_READWRITE);
        snaps[i].line = VirtualAlloc(0, SNAP_LINES * sizeof(char *), MEM_COMMIT,
                                     PAGE_READWRITE);
        snaps[i].slot = VirtualAlloc(0, HASH_SLOTS * sizeof(DWORD), MEM_COMMIT,
                                     PAGE_READWRITE);
        if (!snaps[i].buf || !snaps[i].line || !snaps[i].slot) {
            put("VirtualAlloc failed\r\ndone\r\n");
            ExitProcess(1);
        }
    }
    snapshot(&snaps[0]);
    put("first snapshot: %d lines%s\r\n", snaps[0].count,
        snaps[0].full ? " (full)" : "");
    for (i = 0; i < sizeof dlls / sizeof dlls[0]; i++)
        probe(dlls[i]);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
