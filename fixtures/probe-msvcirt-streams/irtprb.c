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

/* memset, which the program has no C runtime for. */
static void fill(void *p, DWORD n, int b)
{
    volatile BYTE *q = p;
    while (n--)
        *q++ = (BYTE)b;
}

static DWORD thiscall0(void *fn, DWORD self)
{
    DWORD r;
    __asm {
        mov ecx, self
        call fn
        mov r, eax
    }
    return r;
}

static DWORD thiscall2(void *fn, DWORD self, DWORD a, DWORD b)
{
    DWORD r;
    __asm {
        push b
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

/* Bytes as text, with CR, LF and others below a space as \r, \n and
   \xHH. */
static void put_bytes(const char *what, const BYTE *b, DWORD n)
{
    char line[600];
    DWORD i, k = 0;
    for (i = 0; i < n && k < sizeof line - 6; i++) {
        if (b[i] == '\r') {
            line[k++] = '\\';
            line[k++] = 'r';
        } else if (b[i] == '\n') {
            line[k++] = '\\';
            line[k++] = 'n';
        } else if (b[i] < 0x20 || b[i] >= 0x7F) {
            static const char hex[] = "0123456789ABCDEF";
            line[k++] = '\\';
            line[k++] = 'x';
            line[k++] = hex[b[i] >> 4];
            line[k++] = hex[b[i] & 15];
        } else
            line[k++] = b[i];
    }
    line[k] = 0;
    put("%s (%u bytes): \"%s\"\r\n", what, n, line);
}

#ifdef GUI
/* The GUI program: standard output is a file, standard error none. */
static HANDLE out_file;

static void gui_cases(void)
{
    static BYTE b[512];
    DWORD n = 0;
    HANDLE f;
    put("standard error handle: %X\r\n", (DWORD)GetStdHandle(STD_ERROR_HANDLE));
    f = CreateFileA("C:\\IRTPRB\\OUT.TXT", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                    0, OPEN_EXISTING, 0, 0);
    ReadFile(f, b, sizeof b, &n, 0);
    CloseHandle(f);
    put_bytes("standard output's file", b, n);
}
#else
/* Keys typed into the console after `delay` ms, each string a line. */
struct typing {
    DWORD delay[3];
    const char *line[3];
};

static void type_line(const char *text)
{
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    INPUT_RECORD r[2];
    DWORD w;
    for (; *text; text++) {
        char c = *text;
        int i;
        fill(r, sizeof r, 0);
        for (i = 0; i < 2; i++) {
            r[i].EventType = KEY_EVENT;
            r[i].Event.KeyEvent.bKeyDown = i == 0;
            r[i].Event.KeyEvent.wRepeatCount = 1;
            r[i].Event.KeyEvent.uChar.AsciiChar = c;
            if (c == '\r')
                r[i].Event.KeyEvent.wVirtualKeyCode = VK_RETURN;
            else if (c == 0x1A) {
                r[i].Event.KeyEvent.wVirtualKeyCode = 'Z';
                r[i].Event.KeyEvent.dwControlKeyState = LEFT_CTRL_PRESSED;
            } else
                r[i].Event.KeyEvent.wVirtualKeyCode = (WORD)(c >= 'a' && c <= 'z' ? c - 32 : c);
        }
        WriteConsoleInputA(in, r, 2, &w);
    }
}

static DWORD WINAPI typist(void *arg)
{
    struct typing *t = arg;
    DWORD i, at = 0;
    for (i = 0; i < 3 && t->line[i]; i++) {
        Sleep(t->delay[i] - at);
        at = t->delay[i];
        type_line(t->line[i]);
    }
    return 0;
}

static DWORD WINAPI watchdog(void *arg)
{
    Sleep(20000);
    put("timed out\r\ndone\r\n");
    ExitProcess(2);
    return 0;
}

static void typed(struct typing *t)
{
    DWORD id;
    CloseHandle(CreateThread(0, 0, typist, t, 0, &id));
}

/* cin's state, its two dwords after the vbptr and how long the call
   took. */
static void cin_after(DWORD t0, const char *buf, DWORD n)
{
    DWORD ios = ios_of(stream[0]);
    DWORD ms = GetTickCount() - t0;
    put("  after %s: ios state %X, dwords +4 %X, +8 %X\r\n",
        ms >= 1000 ? "waiting at least 1 s" : "less than 1 s", *(DWORD *)(ios + 8),
        *(DWORD *)(stream[0] + 4), *(DWORD *)(stream[0] + 8));
    if (buf)
        put_bytes("  the buffer", (const BYTE *)buf, n);
}

static void cin_cases(void)
{
    static char buf[16];
    static struct typing one = {{1500}, {"abc\r"}};
    static struct typing two = {{1500, 3000}, {"de\r", "fgh\r"}};
    static struct typing end = {{1500, 3000}, {"xy\r", "\x1A\r"}};
    void *read = GetProcAddress(irt, "?read@istream@@QAEAAV1@PADH@Z");
    void *copy = GetProcAddress(irt, "??6ostream@@QAEAAV0@PAVstreambuf@@@Z");
    DWORD ios, id, t0, h;
    put("istream::read: %s, ostream << streambuf *: %s\r\n", read ? "found" : "NULL",
        copy ? "found" : "NULL");
    if (!read || !copy || !stream[0] || !stream[1])
        return;
    CloseHandle(CreateThread(0, 0, watchdog, 0, 0, &id));
    ios = ios_of(stream[0]);
    put("cin.read(buffer, 4), \"abc\" and Enter typed after 1.5 s:\r\n");
    typed(&one);
    t0 = GetTickCount();
    h = thiscall2(read, stream[0], (DWORD)buf, 4);
    put("  returns %s\r\n", h == stream[0] ? "cin" : "something else");
    cin_after(t0, buf, 4);
    *(DWORD *)(ios + 8) = 0;
    put("cin.read(buffer, 7), \"de\" and Enter after 1.5 s, \"fgh\" and Enter after 3 s:\r\n");
    fill(buf, sizeof buf, '.');
    typed(&two);
    t0 = GetTickCount();
    thiscall2(read, stream[0], (DWORD)buf, 7);
    cin_after(t0, buf, 7);
    *(DWORD *)(ios + 8) = 0;
    put("cout << cin.rdbuf(), \"xy\" and Enter after 1.5 s, Ctrl+Z and Enter after 3 s:\r\n");
    typed(&end);
    t0 = GetTickCount();
    thiscall1(copy, stream[1], *(DWORD *)(ios + 4));
    cin_after(t0, 0, 0);
    state(1);
}

/* An exception made by `dll`'s constructors: its dwords, what what()
   gives, and the copy's. */
static void exception_cases(HMODULE dll, const char *name)
{
    static const char *message = "probe message";
    DWORD e[4], c[4], i;
    void *make = GetProcAddress(dll, "??0exception@@QAE@ABQBD@Z");
    void *make0 = GetProcAddress(dll, "??0exception@@QAE@XZ");
    void *copy = GetProcAddress(dll, "??0exception@@QAE@ABV0@@Z");
    void *what = GetProcAddress(dll, "?what@exception@@UBEPBDXZ");
    void *gone = GetProcAddress(dll, "??1exception@@UAE@XZ");
    DWORD own = (DWORD)GetProcAddress(dll, "??_7exception@@6B@");
    DWORD other = (DWORD)GetProcAddress(dll == irt ? GetModuleHandleA("msvcrt.dll") : irt,
                                        "??_7exception@@6B@");
    put("%s's exception: constructors %s %s %s, what %s, destructor %s, vtable %s\r\n", name,
        make ? "found" : "NULL", make0 ? "found" : "NULL", copy ? "found" : "NULL",
        what ? "found" : "NULL", gone ? "found" : "NULL", own ? "found" : "NULL");
    if (!make || !make0 || !copy || !what || !gone)
        return;
    for (i = 0; i < 2; i++) {
        DWORD w, k;
        fill(e, sizeof e, 0xCC);
        if (i == 0)
            thiscall1(make, (DWORD)e, (DWORD)&message);
        else
            thiscall0(make0, (DWORD)e);
        put("  %s:\r\n", i == 0 ? "exception(\"probe message\")" : "exception()");
        for (k = 0; k < 4; k++)
            put("    +%X: %s\r\n", k * 4,
                e[k] == own ? "its DLL's vtable"
                : e[k] == other ? "the other DLL's vtable"
                : e[k] == (DWORD)message ? "the message's address"
                : e[k] == 0xCCCCCCCC ? "not written"
                : e[k] == 0 ? "0"
                : e[k] == 1 ? "1"
                : !IsBadReadPtr((void *)e[k], 1) ? "another address" : "another number");
        w = thiscall0(what, (DWORD)e);
        put("    what(): %s%s%s\r\n", w == (DWORD)message ? "the message's address" : "",
            w && w != (DWORD)message ? "\"" : "", w && w != (DWORD)message ? (char *)w : "");
        fill(c, sizeof c, 0xCC);
        thiscall1(copy, (DWORD)c, (DWORD)e);
        put("    its copy: +4 %s, +8 %X, what() %s\r\n",
            c[1] == e[1] ? "the same address" : c[1] ? "another address" : "0", c[2],
            thiscall0(what, (DWORD)c) == c[1] ? "its +4" : "other");
        thiscall0(gone, (DWORD)c);
        thiscall0(gone, (DWORD)e);
    }
}
#endif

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
#ifdef GUI
    log = CreateFileA("C:\\IRTPRB\\IRTGUI.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    out_file = CreateFileA("C:\\IRTPRB\\OUT.TXT", GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, 0, CREATE_ALWAYS, 0, 0);
    SetStdHandle(STD_OUTPUT_HANDLE, out_file);
#else
    log = CreateFileA("C:\\IRTPRB\\IRTPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
#endif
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
#ifdef GUI
    gui_cases();
#else
    cin_cases();
    LoadLibraryA("msvcrt.dll");
    exception_cases(irt, "MSVCIRT");
    exception_cases(GetModuleHandleA("msvcrt.dll"), "MSVCRT");
#endif
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
