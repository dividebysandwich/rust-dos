/* DPNHPRB.EXE: what Windows 98 SE has of DirectPlay 8's NAT helpers,
   DPNHPAST.DLL and DPNHUPNP.DLL, for pull request 4790 (issue 3895).
   For each helper it logs whether the system directory has it, its
   version resource, whether LoadLibraryA loads it, the base address its
   PE header asks for, its export table and GetProcAddress by name and
   by ordinal. Then, with the helper registered as the setup left it,
   unregistered (DllUnregisterServer twice) and registered again:
   DllCanUnloadNow, DirectPlayNATHelpCreate with six IIDs, and
   DllGetClassObject with four CLSIDs and the six IIDs, with the class
   factory's CreateInstance and LockServer where it gives one. Each call
   logs how many bytes of its arguments it left on the stack. Calls with
   NULL pointers, and the object DirectPlayNATHelpCreate gives, run in
   child processes, so a fault ends only the child. The registry keys
   DllRegisterServer and DllUnregisterServer add, change or remove are
   logged with their values' data in full. D3DIM700.DLL's presence and
   version are logged as a check of the DirectX the registry reports.
   Writes C:\DPNH\DPNH.TXT and ends it with "done". Built without the C
   runtime (build.cmd), with imports from KERNEL32, ADVAPI32 and VERSION
   only. */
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

/* A snapshot is a list of lines: one for each key, and one for each of
   its values, with the value's data in full. */
#define SNAP_BYTES (512 * 1024)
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

static int has(const Snap *s, const char *line)
{
    int i;
    for (i = 0; i < s->count; i++)
        if (!lstrcmpA(s->line[i], line))
            return 1;
    return 0;
}

static void lower(char *s)
{
    for (; *s; s++)
        if (*s >= 'A' && *s <= 'Z')
            *s += 'a' - 'A';
}

static BYTE regdata[8192];
static char regline[8192 * 2 + 1024];

/* Adds a key, every value of it and its subkeys, named by `name`. A key
   that isn't there adds nothing. An enumeration that ends with another
   error than ERROR_NO_MORE_ITEMS adds a line with the error. */
static void snap_tree(Snap *s, HKEY root, const char *path, const char *name)
{
    HKEY k;
    DWORD i, j, type, nlen, dlen;
    LONG r;
    char vname[256], sub[256], subpath[512], subname[512];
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
        sfmt(subpath, sizeof subpath, "%s\\%s", path, sub);
        sfmt(subname, sizeof subname, "%s\\%s", name, sub);
        snap_tree(s, root, subpath, subname);
    }
    RegCloseKey(k);
}

/* The helpers' CLSIDs and ProgIDs, as Windows 98 SE with DirectX 9.0c
   has them registered. */
static const char *const helper_clsid[] = {"{963AB779-16A1-477C-A36D-CB5E711938F7}",
                                           "{B9C2E9C4-68C1-4D42-A7A1-E76A26982AD6}"};
static const char *const classes_keys[] = {
    "CLSID\\{963AB779-16A1-477C-A36D-CB5E711938F7}",
    "CLSID\\{B9C2E9C4-68C1-4D42-A7A1-E76A26982AD6}",
    "DirectPlayNATHelperPAST",
    "DirectPlayNATHelperPAST.1",
    "DirectPlayNATHelperUPnP",
    "DirectPlayNATHelperUPnP.1"};
static const char *const machine_keys[] = {"Software\\Microsoft\\DirectPlayNATHelp",
                                           "Software\\Microsoft\\DirectPlay8"};

/* The keys above, whether the registry has them or not, and any other
   HKCR\CLSID key whose InProcServer32 names a NAT helper. */
static void snapshot(Snap *s)
{
    HKEY k, ik;
    DWORD i, j, nlen, dlen, type;
    char sub[256], path[512], name[512], data[1024];
    FILETIME ft;

    s->used = s->count = 0;
    for (i = 0; i < 6; i++) {
        sfmt(name, sizeof name, "HKCR\\%s", classes_keys[i]);
        snap_tree(s, HKEY_CLASSES_ROOT, classes_keys[i], name);
    }
    for (i = 0; i < 2; i++) {
        sfmt(name, sizeof name, "HKLM\\%s", machine_keys[i]);
        snap_tree(s, HKEY_LOCAL_MACHINE, machine_keys[i], name);
    }
    if (RegOpenKeyExA(HKEY_CLASSES_ROOT, "CLSID", 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    for (i = 0;; i++) {
        int known = 0;
        nlen = sizeof sub;
        if (RegEnumKeyExA(k, i, sub, &nlen, 0, 0, 0, &ft) != ERROR_SUCCESS)
            break;
        for (j = 0; j < 2; j++)
            if (!lstrcmpiA(sub, helper_clsid[j]))
                known = 1;
        if (known)
            continue;
        sfmt(path, sizeof path, "CLSID\\%s\\InprocServer32", sub);
        if (RegOpenKeyExA(HKEY_CLASSES_ROOT, path, 0, KEY_READ, &ik) != ERROR_SUCCESS)
            continue;
        dlen = sizeof data - 1;
        if (RegQueryValueExA(ik, "", 0, &type, (BYTE *)data, &dlen) == ERROR_SUCCESS) {
            char *p;
            data[dlen] = 0;
            lower(data);
            for (p = data; *p; p++)
                if (p[0] == 'd' && p[1] == 'p' && p[2] == 'n' && p[3] == 'h')
                    break;
            if (*p) {
                sfmt(path, sizeof path, "CLSID\\%s", sub);
                sfmt(name, sizeof name, "HKCR\\CLSID\\%s", sub);
                snap_tree(s, HKEY_CLASSES_ROOT, path, name);
            }
        }
        RegCloseKey(ik);
    }
    RegCloseKey(k);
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

/* ---- Calls ---- */

/* Calls `fn` with `n` arguments, pushed right to left, and returns EAX.
   *left is how many bytes of the arguments the function left on the
   stack: 0 for one that pops them, as stdcall does. */
static DWORD call(void *fn, int n, const DWORD *args, int *left)
{
    DWORD before, after, r;
    __asm {
        mov before, esp
        mov ecx, n
        mov edx, args
    again:
        test ecx, ecx
        jz go
        dec ecx
        push dword ptr [edx + ecx * 4]
        jmp again
    go:
        call fn
        mov r, eax
        mov after, esp
        mov esp, before
    }
    *left = (int)(before - after);
    return r;
}

static DWORD call0(void *fn, int *left)
{
    DWORD a[1];
    return call(fn, 0, a, left);
}

static DWORD call1(void *fn, DWORD a0, int *left)
{
    DWORD a[1];
    a[0] = a0;
    return call(fn, 1, a, left);
}

static DWORD call2(void *fn, DWORD a0, DWORD a1, int *left)
{
    DWORD a[2];
    a[0] = a0;
    a[1] = a1;
    return call(fn, 2, a, left);
}

static DWORD call3(void *fn, DWORD a0, DWORD a1, DWORD a2, int *left)
{
    DWORD a[3];
    a[0] = a0;
    a[1] = a1;
    a[2] = a2;
    return call(fn, 3, a, left);
}

static DWORD call4(void *fn, DWORD a0, DWORD a1, DWORD a2, DWORD a3, int *left)
{
    DWORD a[4];
    a[0] = a0;
    a[1] = a1;
    a[2] = a2;
    a[3] = a3;
    return call(fn, 4, a, left);
}

/* A COM object's method `slot`. */
static void *method(void *obj, int slot)
{
    return (*(void ***)obj)[slot];
}

static const char *object(void *p)
{
    return p == (void *)1 ? "untouched" : p ? "not NULL" : "NULL";
}

/* Releases an object the probe got, if it got one, and logs what
   Release returned. */
static void release(void *p)
{
    int left;
    DWORD r;
    if (!p || p == (void *)1)
        return;
    r = call1(method(p, 2), (DWORD)p, &left);
    put("      Release: %lu, stack left %d\r\n", r, left);
}

/* ---- The GUIDs ---- */

static const GUID iid_class_factory = {
    0x00000001, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID iid_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID zero_guid;
/* The two GUIDs stored before the CLSID in DPNHPAST.DLL's data: the
   DirectX SDK's IID_IDirectPlayNATHelp is the first. */
static const GUID iid_nat_b6 = {
    0x154940B6, 0x2278, 0x4A2F, {0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03}};
static const GUID iid_nat_b7 = {
    0x154940B7, 0x2278, 0x4A2F, {0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03}};
/* A GUID that names nothing. */
static const GUID made_up = {
    0x12345678, 0x9ABC, 0xDEF0, {0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0}};
static GUID clsid[2];

static const struct {
    const GUID *guid;
    const char *name;
} iids[] = {{&zero_guid, "GUID_NULL"},
            {&iid_nat_b6, "{154940B6-2278-4A2F-9101-9BA9F431F603}"},
            {&iid_nat_b7, "{154940B7-2278-4A2F-9101-9BA9F431F603}"},
            {&iid_unknown, "IID_IUnknown"},
            {&iid_class_factory, "IID_IClassFactory"},
            {&made_up, "made-up {12345678-9ABC-DEF0-1234-56789ABCDEF0}"}};
#define IIDS 6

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

/* ---- Loading, exports and the COM entry points ---- */

static const char *const names[] = {"DirectPlayNATHelpCreate", "DllCanUnloadNow",
                                    "DllGetClassObject", "DllRegisterServer",
                                    "DllUnregisterServer"};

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

typedef struct {
    void *create, *can_unload, *get, *reg, *unreg;
} Entry;

static void entries(HMODULE h, Entry *e)
{
    e->create = (void *)GetProcAddress(h, "DirectPlayNATHelpCreate");
    e->can_unload = (void *)GetProcAddress(h, "DllCanUnloadNow");
    e->get = (void *)GetProcAddress(h, "DllGetClassObject");
    e->reg = (void *)GetProcAddress(h, "DllRegisterServer");
    e->unreg = (void *)GetProcAddress(h, "DllUnregisterServer");
}

static void can_unload(const Entry *e)
{
    int left;
    DWORD hr;
    if (!e->can_unload)
        return;
    hr = call0(e->can_unload, &left);
    put("  DllCanUnloadNow: %08lX, stack left %d\r\n", hr, left);
}

/* DirectPlayNATHelpCreate with each IID. */
static void creates(const Entry *e)
{
    int i, left;
    DWORD hr;
    if (!e->create)
        return;
    for (i = 0; i < IIDS; i++) {
        void *p = (void *)1;
        hr = call2(e->create, (DWORD)iids[i].guid, (DWORD)&p, &left);
        put("  DirectPlayNATHelpCreate(%s): %08lX, object %s, stack left %d\r\n",
            iids[i].name, hr, object(p), left);
        release(p);
    }
}

/* What the class factory of `cls` gives for each IID. */
static void factory(const Entry *e, const GUID *cls)
{
    int i, left;
    DWORD hr;
    void *f = (void *)1;
    hr = call3(e->get, (DWORD)cls, (DWORD)&iid_class_factory, (DWORD)&f, &left);
    if (hr != S_OK || !f || f == (void *)1)
        return;
    for (i = 0; i < IIDS; i++) {
        void *p = (void *)1;
        hr = call4(method(f, 3), (DWORD)f, 0, (DWORD)iids[i].guid, (DWORD)&p, &left);
        put("    IClassFactory::CreateInstance(NULL, %s): %08lX, object %s, stack left %d\r\n",
            iids[i].name, hr, object(p), left);
        release(p);
    }
    hr = call2(method(f, 4), (DWORD)f, TRUE, &left);
    put("    IClassFactory::LockServer(TRUE): %08lX, stack left %d\r\n", hr, left);
    can_unload(e);
    hr = call2(method(f, 4), (DWORD)f, FALSE, &left);
    put("    IClassFactory::LockServer(FALSE): %08lX, stack left %d\r\n", hr, left);
    release(f);
}

/* DllGetClassObject with each CLSID and IID. `own` is the helper's
   own CLSID, `other` the other helper's. */
static void class_objects(const Entry *e, int own)
{
    static const char *const cls_name[] = {"GUID_NULL", "own CLSID", "other helper's CLSID",
                                           "made-up CLSID"};
    const GUID *cls[4];
    int c, i, left;
    DWORD hr;
    if (!e->get)
        return;
    cls[0] = &zero_guid;
    cls[1] = &clsid[own];
    cls[2] = &clsid[own ^ 1];
    cls[3] = &made_up;
    for (c = 0; c < 4; c++)
        for (i = 0; i < IIDS; i++) {
            void *p = (void *)1;
            hr = call3(e->get, (DWORD)cls[c], (DWORD)iids[i].guid, (DWORD)&p, &left);
            put("  DllGetClassObject(%s, %s): %08lX, object %s, stack left %d\r\n",
                cls_name[c], iids[i].name, hr, object(p), left);
            release(p);
        }
    put("  the own CLSID's class factory:\r\n");
    factory(e, &clsid[own]);
}

static void reg_call(void *fn, const char *what)
{
    int left;
    DWORD hr;
    if (!fn)
        return;
    hr = call0(fn, &left);
    put("  %s: %08lX, stack left %d\r\n", what, hr, left);
    changes();
}

/* ---- Child processes ---- */

static char self[MAX_PATH];

static LONG WINAPI fault(EXCEPTION_POINTERS *ep)
{
    ExitProcess(ep->ExceptionRecord->ExceptionCode);
    return 0;
}

/* Runs this program with `args`, which writes one line to
   C:\DPNH\CHILD.TXT, and logs that line and its exit code: the
   call's result, or the exception's code where it faulted. */
static void child(const char *what, const char *args)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char cmd[MAX_PATH + 64];
    static char text[8192];
    DWORD code = 0xFFFFFFFF, r = 0;
    HANDLE f;

    DeleteFileA("C:\\DPNH\\CHILD.TXT");
    sfmt(cmd, sizeof cmd, "\"%s\" %s", self, args);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        put("  %s: CreateProcessA failed, err %lu\r\n", what, GetLastError());
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 60000) != WAIT_OBJECT_0) {
        TerminateProcess(pi.hProcess, 0xDEAD);
        put("  %s: no end within 60 s\r\n", what);
    }
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    text[0] = 0;
    f = CreateFileA("C:\\DPNH\\CHILD.TXT", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        if (ReadFile(f, text, sizeof text - 1, &r, 0))
            text[r] = 0;
        CloseHandle(f);
    }
    put("  %s: exit code %08lX\r\n", what, code);
    /* The child's results, a line for each, after "; " in its file. */
    {
        char *p = text, *q;
        while (*p) {
            for (q = p; *q && !(q[0] == ';' && q[1] == ' '); q++)
                ;
            if (*q) {
                *q = 0;
                put("    %s\r\n", p);
                p = q + 2;
            } else {
                put("    %s\r\n", p);
                p = q;
            }
        }
    }
}

static HANDLE child_log;

static void child_put(const char *f, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, f);
    n = fmt(line, sizeof line, f, ap);
    va_end(ap);
    WriteFile(child_log, line, n, &w, 0);
    FlushFileBuffers(child_log);
}

/* Child: one call with a NULL pointer, `which` from the list in
   null_calls. Exits with the call's result. */
static void null_child(int helper_index, int which)
{
    Entry e;
    HMODULE h = LoadLibraryA(helpers[helper_index]);
    void *p = (void *)1;
    int left = 0;
    DWORD hr = 0xFFFFFFFF;
    if (!h)
        ExitProcess(0xBAD0);
    entries(h, &e);
    switch (which) {
    case 0:
        hr = call2(e.create, (DWORD)&iid_nat_b6, 0, &left);
        break;
    case 1:
        hr = call2(e.create, (DWORD)&zero_guid, 0, &left);
        break;
    case 2:
        hr = call2(e.create, 0, (DWORD)&p, &left);
        break;
    case 3:
        hr = call3(e.get, (DWORD)&clsid[helper_index], (DWORD)&iid_class_factory, 0, &left);
        break;
    case 4:
        hr = call3(e.get, (DWORD)&zero_guid, (DWORD)&iid_class_factory, 0, &left);
        break;
    case 5:
        hr = call3(e.get, 0, (DWORD)&iid_class_factory, (DWORD)&p, &left);
        break;
    case 6:
        hr = call3(e.get, (DWORD)&clsid[helper_index], 0, (DWORD)&p, &left);
        break;
    }
    child_put("object %s, stack left %d", object(p), left);
    ExitProcess(hr);
}

static const char *const null_names[] = {
    "DirectPlayNATHelpCreate(IID_IDirectPlayNATHelp, NULL)",
    "DirectPlayNATHelpCreate(GUID_NULL, NULL)",
    "DirectPlayNATHelpCreate(NULL, &p)",
    "DllGetClassObject(own CLSID, IID_IClassFactory, NULL)",
    "DllGetClassObject(GUID_NULL, IID_IClassFactory, NULL)",
    "DllGetClassObject(NULL, IID_IClassFactory, &p)",
    "DllGetClassObject(own CLSID, NULL, &p)"};

static void null_calls(int helper_index)
{
    int i;
    char args[32];
    put("  calls with NULL pointers, each in a child process:\r\n");
    for (i = 0; i < 7; i++) {
        sfmt(args, sizeof args, "null %d %d", helper_index, i);
        child(null_names[i], args);
    }
}

/* Child: the object DirectPlayNATHelpCreate gives, on this machine with
   no network card. The probe takes IDirectPlayNATHelp's methods in the
   order of the DirectX 8.1 SDK's dpnathlp.h: after IUnknown's three,
   Initialize (3), Close (4), GetCaps (5), RegisterPorts (6),
   GetRegisteredAddresses (7), DeregisterPorts (8), QueryAddress (9),
   SetAlertEvent (10), SetAlertIOCompletionPort (11) and
   ExtendRegisteredPortsLease (12). A wrong place or argument count
   would show as a fault or as a stack left over. Each result goes to
   CHILD.TXT before the next call. */
static void object_child(int helper_index)
{
    Entry e;
    HMODULE h = LoadLibraryA(helpers[helper_index]);
    void *p = 0, *q;
    DWORD caps[5], hr, flags, handle, size, types, lease;
    BYTE local[16], query[16], response[16], pub[16];
    int left, i;
    if (!h)
        ExitProcess(0xBAD0);
    entries(h, &e);
    hr = call2(e.create, (DWORD)&iid_nat_b6, (DWORD)&p, &left);
    child_put("create %08lX;", hr);
    if (hr != S_OK || !p)
        ExitProcess(hr);
    for (i = 0; i < IIDS; i++) {
        q = (void *)1;
        hr = call3(method(p, 0), (DWORD)p, (DWORD)iids[i].guid, (DWORD)&q, &left);
        child_put(" QI(%s) %08lX %s %s left %d;", iids[i].name, hr, object(q),
                  q == p ? "same" : "other", left);
        if (hr == S_OK && q && q != (void *)1)
            child_put(" Release %lu;", call1(method(q, 2), (DWORD)q, &left));
    }
    hr = call1(method(p, 1), (DWORD)p, &left);
    child_put(" AddRef %lu left %d;", hr, left);
    hr = call1(method(p, 2), (DWORD)p, &left);
    child_put(" Release %lu left %d;", hr, left);
    for (flags = 0; flags < 2; flags++) {
        for (i = 0; i < 5; i++)
            caps[i] = 0xCCCCCCCC;
        caps[0] = sizeof caps;
        hr = call3(method(p, 5), (DWORD)p, (DWORD)caps, flags, &left);
        child_put(" GetCaps(%lu) before Initialize %08lX left %d;", flags, hr, left);
    }
    for (i = 0; i < 2; i++) {
        hr = call2(method(p, 3), (DWORD)p, 0, &left);
        child_put(" Initialize(0) %08lX left %d;", hr, left);
    }
    for (flags = 0; flags < 2; flags++) {
        for (i = 0; i < 5; i++)
            caps[i] = 0xCCCCCCCC;
        caps[0] = sizeof caps;
        hr = call3(method(p, 5), (DWORD)p, (DWORD)caps, flags, &left);
        child_put(" GetCaps(%lu) %08lX left %d caps %08lX %08lX %08lX %08lX %08lX;", flags, hr,
                  left, caps[0], caps[1], caps[2], caps[3], caps[4]);
    }
    /* sockaddr_in: AF_INET, port 2302, 0.0.0.0. */
    memset(local, 0, sizeof local);
    local[0] = 2;
    local[2] = 0x08;
    local[3] = 0xFE;
    handle = 0xCCCCCCCC;
    {
        DWORD b[7];
        b[0] = (DWORD)p;
        b[1] = (DWORD)local;
        b[2] = sizeof local;
        b[3] = 1;
        b[4] = 60000;
        b[5] = (DWORD)&handle;
        b[6] = 0;
        hr = call(method(p, 6), 7, b, &left);
    }
    child_put(" RegisterPorts(0.0.0.0:2302, 60 s) %08lX handle %08lX left %d;", hr, handle,
              left);
    if (hr == S_OK) {
        DWORD b[7];
        memset(pub, 0xCC, sizeof pub);
        size = sizeof pub;
        types = lease = 0xCCCCCCCC;
        b[0] = (DWORD)p;
        b[1] = handle;
        b[2] = (DWORD)pub;
        b[3] = (DWORD)&size;
        b[4] = (DWORD)&types;
        b[5] = (DWORD)&lease;
        b[6] = 0;
        hr = call(method(p, 7), 7, b, &left);
        child_put(" GetRegisteredAddresses %08lX size %lu types %08lX lease %08lX left %d;",
                  hr, size, types, lease, left);
        hr = call4(method(p, 12), (DWORD)p, handle, 0, 0, &left);
        child_put(" ExtendRegisteredPortsLease %08lX left %d;", hr, left);
        hr = call3(method(p, 8), (DWORD)p, handle, 0, &left);
        child_put(" DeregisterPorts %08lX left %d;", hr, left);
    }
    {
        DWORD b[6];
        memset(query, 0, sizeof query);
        query[0] = 2;
        query[2] = 0x08;
        query[3] = 0xFE;
        query[4] = 10;
        query[7] = 1;
        memset(response, 0xCC, sizeof response);
        b[0] = (DWORD)p;
        b[1] = (DWORD)local;
        b[2] = (DWORD)query;
        b[3] = (DWORD)response;
        b[4] = sizeof response;
        b[5] = 0;
        hr = call(method(p, 9), 6, b, &left);
        child_put(" QueryAddress(10.0.0.1:2302) %08lX left %d;", hr, left);
    }
    hr = call3(method(p, 10), (DWORD)p, 0, 0, &left);
    child_put(" SetAlertEvent(NULL) %08lX left %d;", hr, left);
    for (i = 0; i < 2; i++) {
        hr = call2(method(p, 4), (DWORD)p, 0, &left);
        child_put(" Close(0) %08lX left %d;", hr, left);
    }
    hr = call1(method(p, 2), (DWORD)p, &left);
    child_put(" Release %lu left %d", hr, left);
    ExitProcess(0);
}

/* The number in place n + 1 of the child's arguments ("null 0 3": n 0
   gives 0, n 1 gives 3), or -1. */
static int arg(const char *cmd, int n)
{
    int v = -1;
    for (; n >= 0; n--) {
        while (*cmd && *cmd != ' ')
            cmd++;
        while (*cmd == ' ')
            cmd++;
    }
    if (*cmd >= '0' && *cmd <= '9')
        v = 0;
    while (*cmd >= '0' && *cmd <= '9')
        v = v * 10 + (*cmd++ - '0');
    return v;
}

/* ---- The helpers ---- */

static void helper(int index)
{
    const char *name = helpers[index];
    HMODULE h;
    BOOL freed;
    Entry e;
    char args[32];

    put("[%s]\r\n", name);
    SetLastError(0x1234);
    h = LoadLibraryA(name);
    put("  LoadLibraryA(\"%s\"): %s, err %lu\r\n", name, h ? "not NULL" : "NULL",
        h ? 0 : GetLastError());
    if (!h)
        return;
    exports(h);
    entries(h, &e);
    put(" registered, as the setup left it:\r\n");
    can_unload(&e);
    creates(&e);
    class_objects(&e, index);
    can_unload(&e);
    null_calls(index);
    sfmt(args, sizeof args, "obj %d", index);
    child("the object, in a child process", args);
    put(" registration:\r\n");
    reg_call(e.reg, "DllRegisterServer");
    reg_call(e.unreg, "DllUnregisterServer");
    reg_call(e.unreg, "DllUnregisterServer again");
    put(" unregistered:\r\n");
    can_unload(&e);
    creates(&e);
    class_objects(&e, index);
    can_unload(&e);
    put(" registered again:\r\n");
    reg_call(e.reg, "DllRegisterServer");
    reg_call(e.reg, "DllRegisterServer again");
    can_unload(&e);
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
    const char *cmd = GetCommandLineA();
    int mode;

    parse_guid(helper_clsid[0], &clsid[0]);
    parse_guid(helper_clsid[1], &clsid[1]);
    GetModuleFileNameA(0, self, sizeof self);
    /* A child: "null HELPER CALL" or "obj HELPER". */
    if (*cmd == '"') {
        cmd++;
        while (*cmd && *cmd != '"')
            cmd++;
        if (*cmd)
            cmd++;
    } else {
        while (*cmd && *cmd != ' ')
            cmd++;
    }
    while (*cmd == ' ')
        cmd++;
    mode = cmd[0] == 'n' ? 1 : cmd[0] == 'o' ? 2 : 0;
    if (mode) {
        SetUnhandledExceptionFilter(fault);
        child_log = CreateFileA("C:\\DPNH\\CHILD.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                                CREATE_ALWAYS, 0, 0);
        if (mode == 1)
            null_child(arg(cmd, 0), arg(cmd, 1));
        object_child(arg(cmd, 0));
    }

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
        helper(i);
    put("[registry after]\r\n");
    dump(&snaps[cur]);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
