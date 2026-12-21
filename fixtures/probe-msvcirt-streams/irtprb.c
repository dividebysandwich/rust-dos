/* Windows 98 SE's MSVCIRT.DLL: its standard streams cin, cout, cerr and
   clog as the DLL leaves them when it loads, and what `cerr << text`
   and `endl` do (#4839, PSISDECD.DLL of DirectX 9 imports those three).

   Logs MSVCIRT's version and export count, then for each stream the
   dwords of the object and of its buffer, each read as the export,
   the stream or the place in the object it points at, or as a number.
   Then `operator<<(const char *)` on cerr and on cout, `endl` and
   `flush` on each, with what they return and the ios state after.
   The probe is a console program, so the streams' descriptors are the
   console's. Writes C:\IRTPRB\IRTPRB.TXT and ends it with "done".
   Built without the C runtime (build.cmd), with imports from KERNEL32
   and VERSION only. */
#include <windows.h>

static HANDLE log;

static int fmt(char *out, int max, const char *f, va_list ap)
{
    int n = 0;
    while (*f && n < max - 1) {
        char pad = ' ', num[16], *s;
        int width = 0, len, i;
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
        s = num;
        len = 0;
        switch (*f) {
        case 's':
            s = va_arg(ap, char *);
            if (!s)
                s = "(null)";
            len = lstrlenA(s);
            break;
        case 'u':
        case 'X':
            v = va_arg(ap, unsigned long);
            i = 16;
            do {
                unsigned long d = *f == 'X' ? v % 16 : v % 10;
                num[--i] = (char)(d < 10 ? '0' + d : 'A' + d - 10);
                v = *f == 'X' ? v / 16 : v / 10;
            } while (v);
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

static HMODULE irt;
static IMAGE_EXPORT_DIRECTORY *ex;

/* The name of the export at `p`, or 0. */
static const char *export_at(DWORD p)
{
    DWORD *funcs = (DWORD *)((BYTE *)irt + ex->AddressOfFunctions);
    DWORD *names = (DWORD *)((BYTE *)irt + ex->AddressOfNames);
    WORD *ords = (WORD *)((BYTE *)irt + ex->AddressOfNameOrdinals);
    DWORD i;
    for (i = 0; i < ex->NumberOfNames; i++)
        if ((DWORD)irt + funcs[ords[i]] == p)
            return (char *)irt + names[i];
    return 0;
}

static const char *const stream_names[4] = {"cin", "cout", "cerr", "clog"};
static const char *const stream_exports[4] = {
    "?cin@@3Vistream_withassign@@A", "?cout@@3Vostream_withassign@@A",
    "?cerr@@3Vostream_withassign@@A", "?clog@@3Vostream_withassign@@A"};
static DWORD stream[4];

#define OBJ_BYTES 0x60

/* What the dword `v` at `base`+`at` is. */
static void describe(DWORD base, DWORD at, DWORD v)
{
    const char *name;
    int i;
    if (v == 0) {
        put("    +%02X: 0\r\n", at);
        return;
    }
    for (i = 0; i < 4; i++)
        if (v >= stream[i] && v < stream[i] + OBJ_BYTES) {
            put("    +%02X: &%s+%X\r\n", at, stream_names[i], v - stream[i]);
            return;
        }
    if (v >= base && v < base + 0x100) {
        put("    +%02X: this object+%X\r\n", at, v - base);
        return;
    }
    name = export_at(v);
    if (name) {
        put("    +%02X: export %s\r\n", at, name);
        return;
    }
    if (v >= (DWORD)irt && v < (DWORD)irt + 0x20000) {
        put("    +%02X: MSVCIRT image+%X, first dwords %08X %08X\r\n", at, v - (DWORD)irt,
            ((DWORD *)v)[0], ((DWORD *)v)[1]);
        return;
    }
    if (v < 0x10000 || v >= 0xFFFF0000) {
        put("    +%02X: %08X\r\n", at, v);
        return;
    }
    put("    +%02X: an address outside MSVCIRT (%s)\r\n", at,
        IsBadReadPtr((void *)v, 4) ? "unreadable" : "readable");
}

static void dump(DWORD p, DWORD bytes)
{
    DWORD i;
    for (i = 0; i < bytes; i += 4)
        describe(p, i, *(DWORD *)(p + i));
}

/* The stream's ios: its vbptr's second dword is the ios's offset from
   the vbptr, which is at the object's start. */
static DWORD ios_of(DWORD s)
{
    DWORD vbptr = *(DWORD *)s;
    return s + ((DWORD *)vbptr)[1];
}

static DWORD thiscall1(void *fn, DWORD self, DWORD a)
{
    DWORD r;
    __asm {
        push a
        mov ecx, self
        call fn
        mov r, eax
    }
    return r;
}

static DWORD cdecl1(void *fn, DWORD a)
{
    DWORD r;
    __asm {
        push a
        call fn
        add esp, 4
        mov r, eax
    }
    return r;
}

static void state(int i)
{
    DWORD ios = ios_of(stream[i]);
    put("  %s: ios state %X, flags %X, x_tie %s, bp put area %X bytes\r\n", stream_names[i],
        *(DWORD *)(ios + 8), *(DWORD *)(ios + 0x24),
        *(DWORD *)(ios + 0x20) ? "set" : "0",
        *(DWORD *)(ios + 4)
            ? *(DWORD *)(*(DWORD *)(ios + 4) + 0x1C) - *(DWORD *)(*(DWORD *)(ios + 4) + 0x18)
            : 0);
}

void start(void)
{
    IMAGE_DOS_HEADER *dos;
    IMAGE_NT_HEADERS *nt;
    char path[MAX_PATH];
    static BYTE ver[8192];
    VS_FIXEDFILEINFO *fi;
    UINT len;
    DWORD h, i;
    void *text, *endl, *flush;

    CreateDirectoryA("C:\\IRTPRB", 0);
    log = CreateFileA("C:\\IRTPRB\\IRTPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X\r\n", GetVersion());
    SetLastError(0x1234);
    irt = LoadLibraryA("msvcirt.dll");
    put("LoadLibraryA msvcirt.dll: %s, err %u\r\n", irt ? "loaded" : "NULL",
        irt ? 0 : GetLastError());
    if (!irt) {
        put("done\r\n");
        ExitProcess(1);
    }
    GetModuleFileNameA(irt, path, sizeof path);
    put("file %s\r\n", path);
    if (GetFileVersionInfoA(path, 0, sizeof ver, ver) &&
        VerQueryValueA(ver, "\\", (void **)&fi, &len))
        put("file version %u.%u.%u.%u\r\n", fi->dwFileVersionMS >> 16,
            fi->dwFileVersionMS & 0xFFFF, fi->dwFileVersionLS >> 16,
            fi->dwFileVersionLS & 0xFFFF);
    dos = (IMAGE_DOS_HEADER *)irt;
    nt = (IMAGE_NT_HEADERS *)((BYTE *)irt + dos->e_lfanew);
    ex = (IMAGE_EXPORT_DIRECTORY *)((BYTE *)irt +
                                    nt->OptionalHeader.DataDirectory[0].VirtualAddress);
    put("exports: %u functions, %u names\r\n", ex->NumberOfFunctions, ex->NumberOfNames);
    for (i = 0; i < 4; i++) {
        stream[i] = (DWORD)GetProcAddress(irt, stream_exports[i]);
        put("%s: %s\r\n", stream_exports[i], stream[i] ? "found" : "NULL");
    }
    for (i = 0; i < 4; i++) {
        DWORD ios, bp, vbptr;
        if (!stream[i])
            continue;
        vbptr = *(DWORD *)stream[i];
        put("%s, %X bytes from its start:\r\n", stream_names[i], OBJ_BYTES);
        dump(stream[i], OBJ_BYTES);
        put("  vbptr's table: %08X %08X\r\n", ((DWORD *)vbptr)[0], ((DWORD *)vbptr)[1]);
        ios = ios_of(stream[i]);
        bp = *(DWORD *)(ios + 4);
        put("  ios at +%X; its buffer:\r\n", ios - stream[i]);
        if (bp)
            dump(bp, 0x58);
    }
    text = GetProcAddress(irt, "??6ostream@@QAEAAV0@PBD@Z");
    endl = GetProcAddress(irt, "?endl@@YAAAVostream@@AAV1@@Z");
    flush = GetProcAddress(irt, "?flush@@YAAAVostream@@AAV1@@Z");
    put("operator<<(const char *): %s, endl: %s, flush: %s\r\n", text ? "found" : "NULL",
        endl ? "found" : "NULL", flush ? "found" : "NULL");
    for (i = 1; i < 4; i++) {
        if (!stream[i] || !text || !endl || !flush)
            continue;
        h = thiscall1(text, stream[i], (DWORD) "probe text");
        put("%s << \"probe text\" returns %s\r\n", stream_names[i],
            h == stream[i] ? "the stream" : "something else");
        state(i);
        h = cdecl1(endl, stream[i]);
        put("endl(%s) returns %s\r\n", stream_names[i],
            h == stream[i] ? "the stream" : "something else");
        state(i);
        h = cdecl1(flush, stream[i]);
        put("flush(%s) returns %s\r\n", stream_names[i],
            h == stream[i] ? "the stream" : "something else");
        state(i);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
