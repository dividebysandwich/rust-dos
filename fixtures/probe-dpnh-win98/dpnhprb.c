/* DPNHPRB.EXE: what Windows 98 SE has of DirectPlay 8's NAT helpers,
   DPNHPAST.DLL and DPNHUPNP.DLL, for pull request 4790 (issue 3895).
   For each helper it logs whether the system directory has it, its
   version resource, whether LoadLibraryA loads it, the base address its
   PE header asks for, its export table, GetProcAddress by name and by
   ordinal, what DllCanUnloadNow, DirectPlayNATHelpCreate (with
   GUID_NULL), DllGetClassObject, DllRegisterServer and
   DllUnregisterServer return, and the registry keys that the last two
   add or remove. D3DIM700.DLL's presence and version are logged as a
   check of the DirectX the registry reports. Writes C:\DPNH\DPNH.TXT
   and ends it with "done". Built without the C runtime (build.cmd),
   with imports from KERNEL32, ADVAPI32 and VERSION only. */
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
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(line, sizeof line, f, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static char sysdir[MAX_PATH];

static const char *const helpers[] = {"dpnhpast.dll", "dpnhupnp.dll"};

/* ---- The file and its version resource ---- */

static BYTE verbuf[16384];

static void version(const char *name)
{
    char path[MAX_PATH];
    DWORD attr, handle, size, *trans;
    UINT len;
    VS_FIXEDFILEINFO *fi;
    HANDLE f;
    char *str, key[64];

    sfmt(path, sizeof path, "%s\\%s", sysdir, name);
    SetLastError(0x1234);
    attr = GetFileAttributesA(path);
    put("%s: GetFileAttributesA %08lX err %lu\r\n", path, attr, GetLastError());
    f = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        put("  size %lu bytes\r\n", GetFileSize(f, 0));
        CloseHandle(f);
    }
    SetLastError(0x1234);
    size = GetFileVersionInfoSizeA(path, &handle);
    put("  GetFileVersionInfoSizeA %lu err %lu\r\n", size, size ? 0 : GetLastError());
    if (!size || size > sizeof verbuf)
        return;
    if (!GetFileVersionInfoA(path, 0, sizeof verbuf, verbuf)) {
        put("  GetFileVersionInfoA failed, err %lu\r\n", GetLastError());
        return;
    }
    if (VerQueryValueA(verbuf, "\\", (void **)&fi, &len) && len >= sizeof *fi) {
        put("  file version %lu.%lu.%lu.%lu (MS %08lX LS %08lX)\r\n",
            fi->dwFileVersionMS >> 16, fi->dwFileVersionMS & 0xFFFF,
            fi->dwFileVersionLS >> 16, fi->dwFileVersionLS & 0xFFFF,
            fi->dwFileVersionMS, fi->dwFileVersionLS);
        put("  product version %lu.%lu.%lu.%lu (MS %08lX LS %08lX)\r\n",
            fi->dwProductVersionMS >> 16, fi->dwProductVersionMS & 0xFFFF,
            fi->dwProductVersionLS >> 16, fi->dwProductVersionLS & 0xFFFF,
            fi->dwProductVersionMS, fi->dwProductVersionLS);
        put("  flags mask %08lX flags %08lX OS %08lX type %lu subtype %lu"
            " date %08lX %08lX\r\n",
            fi->dwFileFlagsMask, fi->dwFileFlags, fi->dwFileOS, fi->dwFileType,
            fi->dwFileSubtype, fi->dwFileDateMS, fi->dwFileDateLS);
    } else {
        put("  VerQueryValueA \\ failed\r\n");
    }
    if (VerQueryValueA(verbuf, "\\VarFileInfo\\Translation", (void **)&trans, &len) &&
        len >= 4) {
        static const char *const keys[] = {"FileVersion", "ProductVersion",
                                           "FileDescription", "OriginalFilename",
                                           "InternalName"};
        int i;
        put("  translation %04lX%04lX\r\n", trans[0] & 0xFFFF, trans[0] >> 16);
        for (i = 0; i < 5; i++) {
            sfmt(key, sizeof key, "\\StringFileInfo\\%04lX%04lX\\%s", trans[0] & 0xFFFF,
                 trans[0] >> 16, keys[i]);
            if (VerQueryValueA(verbuf, key, (void **)&str, &len) && len)
                put("  %s \"%s\"\r\n", keys[i], str);
        }
    }
}

/* ---- The registry ---- */

/* A snapshot is a list of lines, each a key and one of its values. */
#define SNAP_BYTES (256 * 1024)
#define SNAP_LINES 4096
typedef struct {
    char *buf;
    int used, count;
    char *line[SNAP_LINES];
} Snap;

static Snap snaps[2];

static void snap_add(Snap *s, const char *text)
{
    int n = lstrlenA(text) + 1;
    if (s->count >= SNAP_LINES || s->used + n > SNAP_BYTES)
        return;
    lstrcpyA(s->buf + s->used, text);
    s->line[s->count++] = s->buf + s->used;
    s->used += n;
}

static void lower(char *s)
{
    for (; *s; s++)
        if (*s >= 'A' && *s <= 'Z')
            *s += 'a' - 'A';
}

/* Adds every value of a key and its subkeys, named by `name`. */
static void snap_tree(Snap *s, HKEY root, const char *path, const char *name)
{
    HKEY k;
    DWORD i, type, nlen, dlen;
    char vname[256], data[512], line[1024], sub[256], subpath[512], subname[512];
    FILETIME ft;

    if (RegOpenKeyExA(root, path, 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    for (i = 0;; i++) {
        nlen = sizeof vname;
        dlen = sizeof data - 1;
        if (RegEnumValueA(k, i, vname, &nlen, 0, &type, (BYTE *)data, &dlen) !=
            ERROR_SUCCESS)
            break;
        data[dlen] = 0;
        if (type == REG_SZ || type == REG_EXPAND_SZ)
            sfmt(line, sizeof line, "%s [%s] = \"%s\"", name, vname, data);
        else if (type == REG_DWORD)
            sfmt(line, sizeof line, "%s [%s] = dword %08lX", name, vname, *(DWORD *)data);
        else
            sfmt(line, sizeof line, "%s [%s] = type %lu, %lu bytes", name, vname, type,
                 dlen);
        snap_add(s, line);
    }
    if (i == 0) {
        sfmt(line, sizeof line, "%s (no values)", name);
        snap_add(s, line);
    }
    for (i = 0;; i++) {
        nlen = sizeof sub;
        if (RegEnumKeyExA(k, i, sub, &nlen, 0, 0, 0, &ft) != ERROR_SUCCESS)
            break;
        sfmt(subpath, sizeof subpath, "%s\\%s", path, sub);
        sfmt(subname, sizeof subname, "%s\\%s", name, sub);
        snap_tree(s, root, subpath, subname);
    }
    RegCloseKey(k);
}

/* HKCR\CLSID's keys whose InprocServer32 names a NAT helper, and the
   DirectPlay 8 keys of HKLM\Software\Microsoft. */
static void snapshot(Snap *s)
{
    HKEY k, ik;
    DWORD i, nlen, dlen, type;
    char sub[256], path[512], data[512];
    FILETIME ft;
    static const char *const trees[] = {"Software\\Microsoft\\DirectPlay8",
                                        "Software\\Microsoft\\DirectPlayNATHelp"};

    s->used = s->count = 0;
    if (RegOpenKeyExA(HKEY_CLASSES_ROOT, "CLSID", 0, KEY_READ, &k) == ERROR_SUCCESS) {
        for (i = 0;; i++) {
            nlen = sizeof sub;
            if (RegEnumKeyExA(k, i, sub, &nlen, 0, 0, 0, &ft) != ERROR_SUCCESS)
                break;
            sfmt(path, sizeof path, "CLSID\\%s\\InprocServer32", sub);
            if (RegOpenKeyExA(HKEY_CLASSES_ROOT, path, 0, KEY_READ, &ik) != ERROR_SUCCESS)
                continue;
            dlen = sizeof data - 1;
            if (RegQueryValueExA(ik, "", 0, &type, (BYTE *)data, &dlen) == ERROR_SUCCESS) {
                data[dlen] = 0;
                lower(data);
                RegCloseKey(ik);
                if (lstrlenA(data) >= 4) {
                    char *p;
                    for (p = data; *p; p++)
                        if (p[0] == 'd' && p[1] == 'p' && p[2] == 'n' && p[3] == 'h')
                            break;
                    if (*p) {
                        char name[512];
                        sfmt(path, sizeof path, "CLSID\\%s", sub);
                        sfmt(name, sizeof name, "HKCR\\CLSID\\%s", sub);
                        snap_tree(s, HKEY_CLASSES_ROOT, path, name);
                    }
                }
            } else {
                RegCloseKey(ik);
            }
        }
        RegCloseKey(k);
    }
    for (i = 0; i < 2; i++) {
        char name[256];
        sfmt(name, sizeof name, "HKLM\\%s", trees[i]);
        snap_tree(s, HKEY_LOCAL_MACHINE, trees[i], name);
    }
}

static int has(const Snap *s, const char *line)
{
    int i;
    for (i = 0; i < s->count; i++)
        if (!lstrcmpA(s->line[i], line))
            return 1;
    return 0;
}

static void dump(const Snap *s)
{
    int i;
    put("  %d lines\r\n", s->count);
    for (i = 0; i < s->count; i++)
        put("    %s\r\n", s->line[i]);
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
    for (i = 0; i < old->count; i++)
        if (!has(now, old->line[i])) {
            put("    removed: %s\r\n", old->line[i]);
            n++;
        }
    for (i = 0; i < now->count; i++)
        if (!has(old, now->line[i])) {
            put("    added: %s\r\n", now->line[i]);
            n++;
        }
    if (!n)
        put("    no change (%d lines)\r\n", now->count);
    cur ^= 1;
}

/* ---- Loading, exports and the COM entry points ---- */

typedef HRESULT(WINAPI *Void)(void);
typedef HRESULT(WINAPI *GetClass)(REFCLSID, REFIID, void **);
typedef HRESULT(WINAPI *Create)(const GUID *, void **);

static const GUID iid_class_factory = {
    0x00000001, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID iid_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID zero_guid;

static const char *const names[] = {"DirectPlayNATHelpCreate", "DllCanUnloadNow",
                                    "DllGetClassObject", "DllRegisterServer",
                                    "DllUnregisterServer"};

static int hex(char c)
{
    if (c >= '0' && c <= '9')
        return c - '0';
    if (c >= 'a' && c <= 'f')
        return c - 'a' + 10;
    if (c >= 'A' && c <= 'F')
        return c - 'A' + 10;
    return -1;
}

/* Reads "{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}". */
static int parse_guid(const char *s, GUID *g)
{
    static const int pos[16] = {1, 3, 5, 7, 10, 12, 15, 17, 20, 22, 25, 27, 29, 31, 33, 35};
    BYTE b[16];
    int i;
    if (lstrlenA(s) != 38 || s[0] != '{')
        return 0;
    for (i = 0; i < 16; i++) {
        int hi = hex(s[pos[i]]), lo = hex(s[pos[i] + 1]);
        if (hi < 0 || lo < 0)
            return 0;
        b[i] = (BYTE)(hi * 16 + lo);
    }
    g->Data1 = (DWORD)b[0] << 24 | (DWORD)b[1] << 16 | (DWORD)b[2] << 8 | b[3];
    g->Data2 = (WORD)(b[4] << 8 | b[5]);
    g->Data3 = (WORD)(b[6] << 8 | b[7]);
    for (i = 0; i < 8; i++)
        g->Data4[i] = b[8 + i];
    return 1;
}

static void class_object(GetClass get, const GUID *clsid, const char *what)
{
    void *p = (void *)1;
    HRESULT hr = get(clsid, &iid_class_factory, &p);
    put("  DllGetClassObject(%s, IID_IClassFactory): %08lX, object %s\r\n", what, hr,
        p == (void *)1 ? "untouched" : p ? "not NULL" : "NULL");
    if (hr == S_OK && p && p != (void *)1)
        ((ULONG(WINAPI **)(void *))*(void **)p)[2](p);
}

static void exports(HMODULE h)
{
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)h;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)((BYTE *)h + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY *dir = &nt->OptionalHeader.DataDirectory[0];
    IMAGE_EXPORT_DIRECTORY *ex;
    DWORD i, j, *funcs, *nameptrs;
    WORD *ords;
    FARPROC byname[5];

    put("  ImageBase %08lX, loaded there: %s, SizeOfImage %08lX, link time %08lX\r\n",
        nt->OptionalHeader.ImageBase,
        (DWORD)h == nt->OptionalHeader.ImageBase ? "yes" : "no",
        nt->OptionalHeader.SizeOfImage, nt->FileHeader.TimeDateStamp);
    if (dir->VirtualAddress) {
        ex = (IMAGE_EXPORT_DIRECTORY *)((BYTE *)h + dir->VirtualAddress);
        funcs = (DWORD *)((BYTE *)h + ex->AddressOfFunctions);
        nameptrs = (DWORD *)((BYTE *)h + ex->AddressOfNames);
        ords = (WORD *)((BYTE *)h + ex->AddressOfNameOrdinals);
        put("  export table: name \"%s\", ordinal base %lu, %lu functions, %lu names\r\n",
            (char *)h + ex->Name, ex->Base, ex->NumberOfFunctions, ex->NumberOfNames);
        for (i = 0; i < ex->NumberOfFunctions; i++) {
            const char *nm = "(no name)";
            for (j = 0; j < ex->NumberOfNames; j++)
                if (ords[j] == i)
                    nm = (char *)h + nameptrs[j];
            put("    ordinal %lu: %s, RVA %08lX\r\n", ex->Base + i, nm, funcs[i]);
        }
    } else {
        put("  no export table\r\n");
    }
    for (i = 0; i < 5; i++) {
        SetLastError(0x1234);
        byname[i] = GetProcAddress(h, names[i]);
        put("  GetProcAddress(\"%s\"): %s, err %lu\r\n", names[i],
            byname[i] ? "found" : "NULL", byname[i] ? 0 : GetLastError());
    }
    for (i = 1; i <= 6; i++) {
        FARPROC p;
        const char *nm = "no name above";
        SetLastError(0x1234);
        p = GetProcAddress(h, (LPCSTR)(ULONG_PTR)i);
        for (j = 0; j < 5; j++)
            if (p && p == byname[j])
                nm = names[j];
        if (p)
            put("  GetProcAddress(ordinal %lu): found, %s\r\n", i, nm);
        else
            put("  GetProcAddress(ordinal %lu): NULL, err %lu\r\n", i, GetLastError());
    }
}

static void com(HMODULE h, const char *name)
{
    Void can_unload = (Void)GetProcAddress(h, "DllCanUnloadNow");
    Void reg = (Void)GetProcAddress(h, "DllRegisterServer");
    Void unreg = (Void)GetProcAddress(h, "DllUnregisterServer");
    GetClass get = (GetClass)GetProcAddress(h, "DllGetClassObject");
    Create create = (Create)GetProcAddress(h, "DirectPlayNATHelpCreate");
    int i;

    if (can_unload)
        put("  DllCanUnloadNow: %08lX\r\n", can_unload());
    if (create) {
        void *p = (void *)1;
        HRESULT hr = create(&zero_guid, &p);
        put("  DirectPlayNATHelpCreate(GUID_NULL): %08lX, object %s\r\n", hr,
            p == (void *)1 ? "untouched" : p ? "not NULL" : "NULL");
    }
    if (get) {
        class_object(get, &zero_guid, "GUID_NULL");
        /* The CLSIDs whose InprocServer32 the registry gives as this
           helper, from lines "HKCR\CLSID\{...}\InprocServer32 [] =
           "PATH"". */
        for (i = 0; i < snaps[cur].count; i++) {
            static const char tag[] = "\\InprocServer32 [] = \"";
            const char *l = snaps[cur].line[i];
            char clsid[40], path[512];
            int n = lstrlenA(l), m = lstrlenA(name);
            GUID g;
            if (n < 49 + 22 + m + 1)
                continue;
            /* Windows 98 SE spells the key InProcServer32. */
            lstrcpynA(path, l + 49, 23);
            if (lstrcmpiA(path, tag))
                continue;
            lstrcpynA(path, l + 71, sizeof path);
            n = lstrlenA(path);
            if (n < m + 1 || path[n - 1] != '"')
                continue;
            path[n - 1] = 0;
            if (lstrcmpiA(path + n - 1 - m, name))
                continue;
            lstrcpynA(clsid, l + 11, 39);
            if (parse_guid(clsid, &g))
                class_object(get, &g, clsid);
        }
        {
            void *p = (void *)1;
            HRESULT hr = get(&zero_guid, &iid_unknown, &p);
            put("  DllGetClassObject(GUID_NULL, IID_IUnknown): %08lX, object %s\r\n", hr,
                p == (void *)1 ? "untouched" : p ? "not NULL" : "NULL");
        }
    }
    if (reg) {
        put("  DllRegisterServer: %08lX\r\n", reg());
        changes();
    }
    if (unreg) {
        put("  DllUnregisterServer: %08lX\r\n", unreg());
        changes();
    }
    if (reg) {
        put("  DllRegisterServer again: %08lX\r\n", reg());
        changes();
    }
    if (can_unload)
        put("  DllCanUnloadNow: %08lX\r\n", can_unload());
}

static void helper(const char *name)
{
    HMODULE h;
    BOOL freed;

    put("[%s]\r\n", name);
    SetLastError(0x1234);
    h = LoadLibraryA(name);
    put("  LoadLibraryA(\"%s\"): %s, err %lu\r\n", name, h ? "not NULL" : "NULL",
        h ? 0 : GetLastError());
    if (!h)
        return;
    exports(h);
    com(h, name);
    SetLastError(0x1234);
    freed = FreeLibrary(h);
    put("  FreeLibrary: %d, err %lu\r\n", freed, freed ? 0 : GetLastError());
    SetLastError(0x1234);
    h = GetModuleHandleA(name);
    put("  GetModuleHandleA after: %s\r\n", h ? "not NULL" : "NULL");
}

void start(void)
{
    DWORD v, type, len, i;
    HKEY k;
    char dx[64];
    OSVERSIONINFOA os;

    CreateDirectoryA("C:\\DPNH", 0);
    log = CreateFileA("C:\\DPNH\\DPNH.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    v = GetVersion();
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    put("Windows %lu.%lu build %lu \"%s\", GetVersion %08lX\r\n", os.dwMajorVersion,
        os.dwMinorVersion, os.dwBuildNumber & 0xFFFF, os.szCSDVersion, v);
    dx[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &k) ==
        ERROR_SUCCESS) {
        len = sizeof dx - 1;
        if (RegQueryValueExA(k, "Version", 0, &type, (BYTE *)dx, &len) == ERROR_SUCCESS)
            dx[len] = 0;
        RegCloseKey(k);
    }
    put("DirectX %s\r\n", dx[0] ? dx : "(no Version value)");
    GetSystemDirectoryA(sysdir, sizeof sysdir);
    put("system directory %s\r\n", sysdir);
    put("[files]\r\n");
    for (i = 0; i < 2; i++)
        version(helpers[i]);
    version("d3dim700.dll");
    snaps[0].buf = VirtualAlloc(0, SNAP_BYTES, MEM_COMMIT, PAGE_READWRITE);
    snaps[1].buf = VirtualAlloc(0, SNAP_BYTES, MEM_COMMIT, PAGE_READWRITE);
    snapshot(&snaps[0]);
    put("[registry before]\r\n");
    dump(&snaps[0]);
    for (i = 0; i < 2; i++)
        helper(helpers[i]);
    put("[registry after]\r\n");
    dump(&snaps[cur]);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
