/* What STREAMCI.DLL's StreamingDeviceSetup does for the RunOnce lines
   that DirectX 9's setup leaves for the broadcast codecs (#4151).

   Logs Windows' version, DirectX's, whether STREAMCI.DLL and the codecs'
   infs are there, the lines of the registry that name each codec's
   device ID before any call (what the boot's RunOnce run left), and
   STREAMCI.DLL's export table, the DLLs it imports and its file
   version. Then calls StreamingDeviceSetup as RUNDLL32 does (a hidden
   window, the DLL's handle, the command's text and SW_SHOWDEFAULT) on
   this thread: for each of the six lines; with the keys that name the
   codecs' device IDs deleted first, the six again, and once more; lines
   that are wrong in one way each; and lines for new device IDs, of a
   made-up interface class and of the BDA receivers' class, with and
   without an inf and a section. Then StreamingDeviceSetupA and
   StreamingDeviceSetupW (with a wide command), the class installer with
   an empty device information set, and last, on a thread of its own
   that it waits 120 seconds for, an inf named without its folder.

   After each call: the return (EAX), the bytes of arguments it left on
   the stack, the last error (set to 1234h before), each window of this
   process that showed during the call (its class, title and the texts
   of its children; a second thread logs it and presses its OK, or
   closes it), each new visible window of another process, and the
   lines of the registry and of five folders' file lists it added and
   removed, taken 5 seconds after the call returns.

   Writes C:\STCI\STCI.TXT and ends it with "done". Built without the C
   runtime (build.cmd), with imports from KERNEL32, ADVAPI32, USER32,
   SETUPAPI and VERSION only. */
#include <windows.h>
#include <setupapi.h>

#pragma function(memset)
void *memset(void *p, int c, size_t n)
{
    volatile char *b = (volatile char *)p;
    while (n--)
        *b++ = (char)c;
    return p;
}

static HANDLE log;
static CRITICAL_SECTION lock;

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
    EnterCriticalSection(&lock);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
    LeaveCriticalSection(&lock);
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

static void snap_files(Snap *s);

static void snapshot(Snap *s)
{
    s->used = s->count = s->full = 0;
    memset(s->slot, 0, HASH_SLOTS * sizeof(DWORD));
    snap_tree(s, HKEY_LOCAL_MACHINE, "", "HKLM");
    snap_tree(s, HKEY_USERS, "", "HKU");
    snap_files(s);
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

/* Logs the export table of a loaded DLL. */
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

/* Logs the DLLs a loaded DLL's import table names, in its order. */
static void imports(HMODULE h)
{
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)h;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)((BYTE *)h + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY *dir = &nt->OptionalHeader.DataDirectory[1];
    IMAGE_IMPORT_DESCRIPTOR *d;
    if (!dir->VirtualAddress) {
        put("  no import table\r\n");
        return;
    }
    for (d = (IMAGE_IMPORT_DESCRIPTOR *)((BYTE *)h + dir->VirtualAddress); d->Name; d++)
        put("  imports %s\r\n", (char *)h + d->Name);
}

/* Logs the file version of the file at `path`. */
static void file_version(const char *path)
{
    static BYTE info[8192];
    DWORD handle, size = GetFileVersionInfoSizeA((char *)path, &handle);
    VS_FIXEDFILEINFO *fixed;
    UINT len;
    if (!size || size > sizeof info || !GetFileVersionInfoA((char *)path, 0, size, info) ||
        !VerQueryValueA(info, "\\", (void **)&fixed, &len)) {
        put("  no version resource\r\n");
        return;
    }
    put("  file version %u.%u.%u.%u\r\n", HIWORD(fixed->dwFileVersionMS),
        LOWORD(fixed->dwFileVersionMS), HIWORD(fixed->dwFileVersionLS),
        LOWORD(fixed->dwFileVersionLS));
}

/* ---- Files ---- */

static const char *const dirs[] = {
    "C:\\WINDOWS", "C:\\WINDOWS\\INF", "C:\\WINDOWS\\INF\\OTHER", "C:\\WINDOWS\\SYSTEM",
    "C:\\WINDOWS\\SYSTEM32\\DRIVERS",
};

static void snap_files(Snap *s)
{
    WIN32_FIND_DATAA fd;
    HANDLE f;
    int i;
    char pat[MAX_PATH];
    for (i = 0; i < sizeof dirs / sizeof dirs[0]; i++) {
        sfmt(pat, sizeof pat, "%s\\*", dirs[i]);
        f = FindFirstFileA(pat, &fd);
        if (f == INVALID_HANDLE_VALUE)
            continue;
        do {
            if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)
                continue;
            sfmt(regline, sizeof regline, "file %s\\%s, %lu bytes, written %08lX%08lX",
                 dirs[i], fd.cFileName, fd.nFileSizeLow, fd.ftLastWriteTime.dwHighDateTime,
                 fd.ftLastWriteTime.dwLowDateTime);
            snap_add(s, regline);
        } while (FindNextFileA(f, &fd));
        FindClose(f);
    }
}

/* ---- Windows that show ---- */

static DWORD me;
static HWND runwnd;
static volatile LONG watching, quit;
static char seen[64][300];
static int nseen;

static BOOL CALLBACK child_text(HWND w, LPARAM l)
{
    char cls[64], text[512];
    GetClassNameA(w, cls, sizeof cls);
    GetWindowTextA(w, text, sizeof text);
    put("      child %s id %d: \"%s\"\r\n", cls, GetDlgCtrlID(w), text);
    return TRUE;
}

static BOOL CALLBACK own_window(HWND w, LPARAM l)
{
    DWORD pid;
    char cls[64], title[256];
    GetWindowThreadProcessId(w, &pid);
    if (pid != me || w == runwnd || !IsWindowVisible(w))
        return TRUE;
    GetClassNameA(w, cls, sizeof cls);
    GetWindowTextA(w, title, sizeof title);
    put("    window %s \"%s\" showed\r\n", cls, title);
    EnumChildWindows(w, child_text, 0);
    if (GetDlgItem(w, IDOK))
        PostMessageA(w, WM_COMMAND, IDOK, 0);
    else
        PostMessageA(w, WM_CLOSE, 0, 0);
    Sleep(500);
    return TRUE;
}

static DWORD WINAPI watcher(void *arg)
{
    while (!quit) {
        if (watching)
            EnumWindows(own_window, 0);
        Sleep(300);
    }
    return 0;
}

/* Visible top-level windows of other processes. With `log`, logs those
   that weren't seen before. */
static BOOL CALLBACK other_window(HWND w, LPARAM log)
{
    DWORD pid;
    char cls[64], title[200], line[300];
    int i;
    GetWindowThreadProcessId(w, &pid);
    if (pid == me || !IsWindowVisible(w))
        return TRUE;
    GetClassNameA(w, cls, sizeof cls);
    GetWindowTextA(w, title, sizeof title);
    sfmt(line, sizeof line, "%s \"%s\"", cls, title);
    for (i = 0; i < nseen; i++)
        if (!lstrcmpA(seen[i], line))
            return TRUE;
    if (nseen < 64)
        lstrcpyA(seen[nseen++], line);
    if (log)
        put("    window of another process: %s\r\n", line);
    return TRUE;
}

/* ---- The calls ---- */

typedef void(CALLBACK *SetupFn)(HWND, HINSTANCE, LPSTR, int);
static SetupFn setup;
static HMODULE dll;

/* Calls `fn` (StreamingDeviceSetup if null) with `cmd`, as UTF-16 when
   `wide` is set. */
static void call_fn(const char *what, const char *cmd, SetupFn fn, int wide)
{
    static char buf[2048];
    DWORD before, after, r, err;
    int left;
    HWND hw = runwnd;
    HINSTANCE hi = dll;
    char *p = buf;

    put("%s\r\n  command \"%s\"%s\r\n", what, cmd, wide ? " (UTF-16)" : "");
    if (!fn) {
        put("  not exported\r\n");
        return;
    }
    if (wide)
        MultiByteToWideChar(CP_ACP, 0, cmd, -1, (WCHAR *)buf, sizeof buf / 2);
    else
        lstrcpyA(buf, cmd);
    watching = 1;
    SetLastError(0x1234);
    __asm {
        mov before, esp
        push 10
        push p
        push hi
        push hw
        call fn
        mov r, eax
        mov after, esp
        mov esp, before
    }
    err = GetLastError();
    left = (int)(before - after);
    put("  returned, EAX %08lX, stack left %d, last error %lu\r\n", r, left, err);
    Sleep(5000);
    watching = 0;
    EnumWindows(other_window, 1);
    changes();
}

static void call_setup(const char *what, const char *cmd)
{
    if (!setup) {
        put("%s\r\n  StreamingDeviceSetup isn't exported\r\n", what);
        return;
    }
    call_fn(what, cmd, setup, 0);
}

static const char *const ids[6] = {
    "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC}", "{D84D449B-62FB-4ebb-B969-5183ED3DFB51}",
    "{03884CB6-E89A-4deb-B69E-8DC621686E6A}", "{562370a8-f8dd-11d2-bc64-00a0c95ec22e}",
    "{07DAD662-22F1-11d1-A9F4-00C04FBBDE8F}", "{70BC06E0-5666-11d3-A184-00105AEF9F33}",
};

static const char *const lines[6] = {
    "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
    "C:\\WINDOWS\\INF\\mpe.inf,BDAcodec",
    "{D84D449B-62FB-4ebb-B969-5183ED3DFB51},GLOBAL,{71985F4A-1CA1-11d3-9CC8-00C04F7971E0},"
    "C:\\WINDOWS\\INF\\streamip.inf,BDAcodec",
    "{03884CB6-E89A-4deb-B69E-8DC621686E6A},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
    "C:\\WINDOWS\\INF\\slip.inf,VBIcodec",
    "{562370a8-f8dd-11d2-bc64-00a0c95ec22e},GLOBAL,{07DAD660-22F1-11d1-A9F4-00C04FBBDE8F},"
    "C:\\WINDOWS\\INF\\CCDECODE.inf,CCDECODE.Interface.Install",
    "{07DAD662-22F1-11d1-A9F4-00C04FBBDE8F},GLOBAL,{07DAD660-22F1-11d1-A9F4-00C04FBBDE8F},"
    "C:\\WINDOWS\\INF\\NABTSFEC.inf,NABTSFEC.Interface.Install",
    "{70BC06E0-5666-11d3-A184-00105AEF9F33},GLOBAL,{07DAD660-22F1-11d1-A9F4-00C04FBBDE8F},"
    "C:\\WINDOWS\\INF\\WSTCODEC.inf,WSTCODEC.Interface.Install",
};

/* Lines that are wrong in one way each, all for MPE. */
static const char *const wrong[][2] = {
    {"an empty command", ""},
    {"the device ID only", "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC}"},
    {"no section",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
     "C:\\WINDOWS\\INF\\mpe.inf"},
    {"an inf that isn't there",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
     "C:\\WINDOWS\\INF\\NOPE.INF,BDAcodec"},
    {"a section the inf doesn't have",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
     "C:\\WINDOWS\\INF\\mpe.inf,NoSuchSection"},
    {"a device ID that isn't a GUID",
     "{8E60217D},GLOBAL,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
     "C:\\WINDOWS\\INF\\mpe.inf,BDAcodec"},
    {"an interface class that isn't a GUID",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,{FD0A5AF4},"
     "C:\\WINDOWS\\INF\\mpe.inf,BDAcodec"},
    {"another reference string",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},OTHER,{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},"
     "C:\\WINDOWS\\INF\\mpe.inf,BDAcodec"},
    {"spaces after the commas",
     "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC}, GLOBAL, {FD0A5AF4-B41D-11d2-9C95-00C04F7971E0}, "
     "C:\\WINDOWS\\INF\\mpe.inf, BDAcodec"},
};

/* Whether `hay` holds `needle`, letters' case ignored. */
static int holds(const char *hay, const char *needle)
{
    int i, j;
    for (i = 0; hay[i]; i++) {
        for (j = 0; needle[j]; j++) {
            char a = hay[i + j], b = needle[j];
            if (a >= 'a' && a <= 'z')
                a -= 32;
            if (b >= 'a' && b <= 'z')
                b -= 32;
            if (a != b)
                break;
        }
        if (!needle[j])
            return 1;
    }
    return 0;
}

/* Deletes each key whose path names a codec's device ID, top-most
   first. RegDeleteKeyA on Windows 98 deletes a key's subkeys too. */
static void delete_codec_keys(void)
{
    Snap *s = &snaps[cur];
    static char path[1024];
    int i, k, n;
    LONG r;
    HKEY root, key;
    const char *sub;
    for (i = 0; i < s->count; i++) {
        const char *l = s->line[i];
        n = lstrlenA(l);
        if (n < 6 || lstrcmpA(l + n - 6, " (key)"))
            continue;
        for (k = 0; k < 6; k++)
            if (holds(l, ids[k]))
                break;
        if (k == 6)
            continue;
        lstrcpynA(path, l, n - 6 + 1);
        /* "HKLM\..." or "HKU\..." */
        root = path[2] == 'L' ? HKEY_LOCAL_MACHINE : HKEY_USERS;
        sub = path + (path[2] == 'L' ? 5 : 4);
        if (RegOpenKeyExA(root, sub, 0, KEY_READ, &key) != ERROR_SUCCESS)
            continue; /* went with a key above it */
        RegCloseKey(key);
        r = RegDeleteKeyA(root, sub);
        put("  delete %s: %ld\r\n", path, r);
    }
}

static void exists(const char *path)
{
    DWORD a = GetFileAttributesA(path);
    if (a == 0xFFFFFFFF)
        put("%s: not there\r\n", path);
    else
        put("%s: there\r\n", path);
}

/* Lines with device IDs that no codec has, so each call makes a new
   device: X is an interface class no one uses, R the BDA receivers'. */
#define X "{6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D}"
#define R "{FD0A5AF4-B41D-11d2-9C95-00C04F7971E0}"
#define MPE "C:\\WINDOWS\\INF\\mpe.inf"
static const char *const fresh[][2] = {
    {"new: the MPE line's inf and section, class X",
     "{0D51C1A0-0001-4C11-9A00-000000000001},GLOBAL," X "," MPE ",BDAcodec"},
    {"new: an inf that isn't there",
     "{0D51C1A0-0001-4C11-9A00-000000000002},GLOBAL," X ",C:\\WINDOWS\\INF\\NOPE.INF,BDAcodec"},
    {"new: a section the inf doesn't have",
     "{0D51C1A0-0001-4C11-9A00-000000000003},GLOBAL," X "," MPE ",NoSuchSection"},
    {"new: four fields, no section", "{0D51C1A0-0001-4C11-9A00-000000000004},GLOBAL," X "," MPE},
    {"new: three fields, no inf", "{0D51C1A0-0001-4C11-9A00-000000000005},GLOBAL," X},
    {"new: two fields", "{0D51C1A0-0001-4C11-9A00-000000000006},GLOBAL"},
    {"new: a sixth field",
     "{0D51C1A0-0001-4C11-9A00-000000000007},GLOBAL," X "," MPE ",BDAcodec,more"},
    {"new: the reference string in lower case",
     "{0D51C1A0-0001-4C11-9A00-000000000008},global," X "," MPE ",BDAcodec"},
    {"new: an empty reference string",
     "{0D51C1A0-0001-4C11-9A00-000000000009},," X "," MPE ",BDAcodec"},
    {"new: the BDA receivers' class",
     "{0D51C1A0-0001-4C11-9A00-00000000000D},GLOBAL," R "," MPE ",BDAcodec"},
    {"new: an empty section",
     "{0D51C1A0-0001-4C11-9A00-00000000000E},GLOBAL," X "," MPE ","},
    {"new: a trailing comma",
     "{0D51C1A0-0001-4C11-9A00-00000000000F},GLOBAL," X "," MPE ",BDAcodec,"},
};
/* An inf named without its folder: on Windows 98 SE the call didn't
   return, so it runs last, on a thread of its own. */
static const char *const line_bare =
    "{0D51C1A0-0001-4C11-9A00-00000000000A},GLOBAL," X ",mpe.inf,BDAcodec";
static char bare_buf[256];

static DWORD WINAPI bare_thread(void *arg)
{
    setup(runwnd, dll, bare_buf, 10);
    return 0;
}

static void call_bare(void)
{
    DWORD id, r;
    HANDLE t;
    put("new: the inf named without its folder\r\n  command \"%s\"\r\n", line_bare);
    if (!setup)
        return;
    lstrcpyA(bare_buf, line_bare);
    watching = 1;
    t = CreateThread(0, 0, bare_thread, 0, 0, &id);
    r = WaitForSingleObject(t, 120000);
    watching = 0;
    put("  %s\r\n", r == WAIT_OBJECT_0 ? "returned" : "didn't return within 120 seconds");
    EnumWindows(other_window, 1);
    changes();
}

static const char *const line_a =
    "{0D51C1A0-0001-4C11-9A00-00000000000B},GLOBAL," X "," MPE ",BDAcodec";
static const char *const line_w =
    "{0D51C1A0-0001-4C11-9A00-00000000000C},GLOBAL," X "," MPE ",BDAcodec";

typedef DWORD(WINAPI *ClassFn)(DI_FUNCTION, HDEVINFO, PSP_DEVINFO_DATA);

/* StreamingDeviceClassInstaller with an empty device information set
   and no device, for a few DIF codes. */
static void class_installer(void)
{
    static const DWORD difs[] = {DIF_SELECTDEVICE, DIF_INSTALLDEVICE, DIF_REMOVE,
                                 DIF_PROPERTYCHANGE, DIF_DESTROYPRIVATEDATA};
    ClassFn fn = (ClassFn)GetProcAddress(dll, "StreamingDeviceClassInstaller");
    HDEVINFO set = SetupDiCreateDeviceInfoList(0, 0);
    DWORD before, after, r, dif;
    int i, left;
    put("StreamingDeviceClassInstaller: %s, set %s\r\n", fn ? "found" : "not exported",
        set == INVALID_HANDLE_VALUE ? "not made" : "made");
    if (!fn || set == INVALID_HANDLE_VALUE)
        return;
    for (i = 0; i < sizeof difs / sizeof difs[0]; i++) {
        dif = difs[i];
        SetLastError(0x1234);
        __asm {
            mov before, esp
            push 0
            push set
            push dif
            call fn
            mov r, eax
            mov after, esp
            mov esp, before
        }
        left = (int)(before - after);
        put("  DIF %lu: %08lX, stack left %d, last error %lu\r\n", dif, r, left,
            GetLastError());
        changes();
    }
    SetupDiDestroyDeviceInfoList(set);
}

static const char *const files[] = {
    "C:\\WINDOWS\\SYSTEM\\STREAMCI.DLL",     "C:\\WINDOWS\\SYSTEM\\KSPROXY.AX",
    "C:\\WINDOWS\\INF\\MPE.INF",             "C:\\WINDOWS\\INF\\STREAMIP.INF",
    "C:\\WINDOWS\\INF\\SLIP.INF",            "C:\\WINDOWS\\INF\\CCDECODE.INF",
    "C:\\WINDOWS\\INF\\NABTSFEC.INF",        "C:\\WINDOWS\\INF\\WSTCODEC.INF",
    "C:\\WINDOWS\\INF\\BDA.INF",             "C:\\WINDOWS\\INF\\KS.INF",
    "C:\\WINDOWS\\SYSTEM32\\DRIVERS\\MPE.SYS", "C:\\WINDOWS\\SYSTEM32\\DRIVERS\\SWENUM.SYS",
    "C:\\WINDOWS\\SYSTEM32\\DRIVERS\\CCDECODE.SYS",
};

void start(void)
{
    DWORD type, len, i, k;
    HKEY key;
    char dx[64], path[MAX_PATH];
    OSVERSIONINFOA os;

    CreateDirectoryA("C:\\STCI", 0);
    InitializeCriticalSection(&lock);
    log = CreateFileA("C:\\STCI\\STCI.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    me = GetCurrentProcessId();
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    put("GetVersionExA %lu.%lu.%lu \"%s\"\r\n", os.dwMajorVersion, os.dwMinorVersion,
        os.dwBuildNumber & 0xFFFF, os.szCSDVersion);
    dx[0] = 0;
    if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &key) ==
        ERROR_SUCCESS) {
        len = sizeof dx - 1;
        if (RegQueryValueExA(key, "Version", 0, &type, (BYTE *)dx, &len) == ERROR_SUCCESS)
            dx[len] = 0;
        RegCloseKey(key);
    }
    put("DirectX Version \"%s\"\r\n", dx);
    for (i = 0; i < sizeof files / sizeof files[0]; i++)
        exists(files[i]);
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
    put("first snapshot: %d lines%s\r\n", snaps[0].count, snaps[0].full ? " (full)" : "");
    put("lines that name a codec's device ID or STREAMCI:\r\n");
    for (i = 0; i < (DWORD)snaps[0].count; i++) {
        for (k = 0; k < 6; k++)
            if (holds(snaps[0].line[i], ids[k]))
                break;
        if (k < 6 || holds(snaps[0].line[i], "streamci"))
            put("  %s\r\n", snaps[0].line[i]);
    }

    runwnd = CreateWindowExA(0, "STATIC", "rundll", 0, 0, 0, 0, 0, 0, 0, 0, 0);
    CreateThread(0, 0, watcher, 0, 0, &k);
    EnumWindows(other_window, 0);

    SetLastError(0x1234);
    dll = LoadLibraryA("streamci.dll");
    put("LoadLibraryA streamci.dll: %s, err %lu\r\n", dll ? "loaded" : "NULL",
        dll ? 0 : GetLastError());
    if (dll) {
        GetModuleFileNameA(dll, path, sizeof path);
        put("  file %s\r\n", path);
        exports(dll);
        imports(dll);
        file_version(path);
        setup = (SetupFn)GetProcAddress(dll, "StreamingDeviceSetup");
        changes();
    }
    for (i = 0; i < 6; i++)
        call_setup("as the boot left it", lines[i]);
    put("deleting the keys that name the codecs' device IDs\r\n");
    delete_codec_keys();
    changes();
    for (i = 0; i < 6; i++)
        call_setup("from no keys", lines[i]);
    for (i = 0; i < 6; i++)
        call_setup("once more", lines[i]);
    for (i = 0; i < sizeof wrong / sizeof wrong[0]; i++)
        call_setup(wrong[i][0], wrong[i][1]);
    for (i = 0; i < sizeof fresh / sizeof fresh[0]; i++)
        call_setup(fresh[i][0], fresh[i][1]);
    if (dll) {
        call_fn("new: StreamingDeviceSetupA", line_a,
                (SetupFn)GetProcAddress(dll, "StreamingDeviceSetupA"), 0);
        call_fn("new: StreamingDeviceSetupW", line_w,
                (SetupFn)GetProcAddress(dll, "StreamingDeviceSetupW"), 1);
        class_installer();
        call_bare();
    }
    quit = 1;
    Sleep(500);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
