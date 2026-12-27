/* Local extension of the Windows 98 SE _chkesp compatibility probe. */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* CF, PF, AF, ZF, SF and OF. */
#define ARITH 0x8D5

static DWORD chk, handler_at;
static DWORD before, after, fbefore, flags, calls, extra;
static DWORD regs[7], ebp_in, incoming, cmp_mode, mutate, return_at;
static DWORD filter_calls;
#define CHANGED_EAX 0x11223344
#define CHANGED_EBX 0x55667788
#define CHANGED_ECX 0x89ABCDEF
#define CHANGED_EDX 0x1234D00D
#define CHANGED_ESI 0x2345D00D
#define CHANGED_EDI 0x3456D00D
#define PAD 0xA55A9701
static const DWORD want[7] = {0xA0A0A0A0, 0xB0B0B0B0, 0xC0C0C0C0, 0xD0D0D0D0,
                              0x51515151, 0xD1D1D1D1, 0xE0E0E0E0};
static const char *names[7] = {"EAX", "EBX", "ECX", "EDX", "ESI", "EDI", "EBP"};

static void compare(const char *what)
{
    int i, kept = 1;
    for (i = 0; i < 7; i++) {
        if (regs[i] != (i == 6 ? ebp_in : want[i])) {
            put("%s: %s changed to %08lX\r\n", what, names[i], regs[i]);
            kept = 0;
        }
    }
    put("%s: returned, registers %s, ESP %s, flags %03lX before, %03lX after\r\n",
        what, kept ? "kept" : "changed", after == before ? "kept" : "changed",
        fbefore & ARITH, flags & ARITH);
}

static void context(const char *which, DWORD seen, EXCEPTION_RECORD *r,
                    CONTEXT *c)
{
    volatile DWORD *caller = (volatile DWORD *)before;
    long esp = (long)c->Esp - (long)before;
    long ebp = (long)c->Ebp - (long)before;
    const DWORD values[6] = {c->Eax, c->Ebx, c->Ecx, c->Edx, c->Esi, c->Edi};
    const DWORD stack_values[9] = {want[0], want[1], want[2], want[3],
                                   want[4], want[5], ebp_in, return_at, PAD};
    const char stack_names[10] = "ABCDSIPR.";
    char slots[8];
    DWORD context_mask = 0;
    int i;
    for (i = 0; i < 6; i++)
        if (values[i] == want[i]) context_mask |= 1U << i;
    for (i = 0; i < 7; i++) {
        DWORD word = caller[i - 7];
        int j;
        slots[i] = '?';
        for (j = 0; j < 9; j++)
            if (word == stack_values[j]) slots[i] = stack_names[j];
    }
    slots[7] = 0;
    put("%s %lu: caller SP=%02lX BP=%02lX in=%03lX "
        "code=%08lX in_chk=%u ip_delta=%ld SP=%ld BP=%ld flags=%03lX\r\n",
        which, seen, before & 255, ebp_in & 255, fbefore & ARITH,
        r->ExceptionCode, (DWORD)r->ExceptionAddress - chk < 64,
        (long)(c->Eip - (DWORD)r->ExceptionAddress),
        esp, ebp, c->EFlags & ARITH);
    put("  reg_mask=%02lX ax_marker=%u bx_marker=%u cx_marker=%u slots=%s\r\n",
        context_mask, c->Eax == CHANGED_EAX, c->Ebx == CHANGED_EBX,
        c->Ecx == CHANGED_ECX, slots);
}

static void alter_context(CONTEXT *c)
{
    c->Eax = CHANGED_EAX;
    c->Ebx = CHANGED_EBX;
    c->Ecx = CHANGED_ECX;
    c->Edx = CHANGED_EDX;
    c->Esi = CHANGED_ESI;
    c->Edi = CHANGED_EDI;
    c->EFlags = (c->EFlags & ~ARITH) | 0x891;
}

static EXCEPTION_DISPOSITION __cdecl handler(EXCEPTION_RECORD *r, void *frame,
                                             CONTEXT *c, void *d)
{
    (void)frame;
    (void)d;
    context("handler", ++calls, r, c);
    if (mutate)
        alter_context(c);
    if (calls == 2 && c->Eip == (DWORD)r->ExceptionAddress)
        c->Eip++;
    if (calls > 2) {
        put("failed: repeated handler\r\ndone\r\n");
        ExitProcess(2);
    }
    return ExceptionContinueExecution;
}

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    CONTEXT *c = e->ContextRecord;
    context("filter", ++filter_calls, e->ExceptionRecord, c);
    if (mutate)
        alter_context(c);
    if (filter_calls == 2 && c->Eip == (DWORD)e->ExceptionRecord->ExceptionAddress)
        c->Eip++;
    if (filter_calls > 2) {
        put("failed: repeated filter\r\ndone\r\n");
        ExitProcess(3);
    }
    return EXCEPTION_CONTINUE_EXECUTION;
}

static void version(void)
{
    char path[MAX_PATH];
    static BYTE data[4096];
    VS_FIXEDFILEINFO *v;
    UINT n;
    DWORD z;
    GetModuleFileNameA(GetModuleHandleA("MSVCRT.DLL"), path, sizeof(path));
    if (GetFileVersionInfoSizeA(path, &z) <= sizeof(data) &&
        GetFileVersionInfoA(path, 0, sizeof(data), data) &&
        VerQueryValueA(data, "\\", (void **)&v, &n)) {
        put("MSVCRT.DLL %u.%02u.%u.%u\r\n", HIWORD(v->dwFileVersionMS),
            LOWORD(v->dwFileVersionMS), HIWORD(v->dwFileVersionLS),
            LOWORD(v->dwFileVersionLS));
    } else {
        put("MSVCRT.DLL: no version\r\n");
    }
}

/* Reserve scratch stack words first. They identify positions _chkesp
   leaves untouched without logging system-written code or addresses. */
static void invoke(void)
{
    __asm {
        pushad
        push ebp
        sub esp, extra
        mov before, esp
        sub esp, 28
        mov eax, 0A55A9701h
        mov [esp], eax
        mov [esp+4], eax
        mov [esp+8], eax
        mov [esp+12], eax
        mov [esp+16], eax
        mov [esp+20], eax
        lea eax, returned
        mov return_at, eax
        add esp, 28
        mov ebx, 0B0B0B0B0h
        mov ecx, 0C0C0C0C0h
        mov edx, 0D0D0D0D0h
        mov esi, 051515151h
        mov edi, 0D1D1D1D1h
        mov ebp, ebp_in
        cmp cmp_mode, 1
        je equal_cmp
        cmp cmp_mode, 2
        je unequal_cmp
        pushfd
        pop eax
        and eax, 0FFFFF72Ah
        or eax, incoming
        push eax
        popfd
        jmp have_flags
    equal_cmp:
        cmp esi, esi
        jmp have_flags
    unequal_cmp:
        lea eax, [esp+1]
        cmp esp, eax
    have_flags:
        mov eax, 0A0A0A0A0h
        pushfd
        pop fbefore
        call dword ptr [chk]
    returned:
        pushfd
        pop flags
        mov after, esp
        mov regs[0], eax
        mov regs[4], ebx
        mov regs[8], ecx
        mov regs[12], edx
        mov regs[16], esi
        mov regs[20], edi
        mov regs[24], ebp
        add esp, extra
        pop ebp
        popad
    }
}

void start(void)
{
    HMODULE m;
    log = CreateFileA("C:\\CHK\\CHK.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    m = LoadLibraryA("MSVCRT.DLL");
    chk = (DWORD)GetProcAddress(m, "_chkesp");
    put("_chkesp %s, ordinal 176 %s\r\n", chk ? "found" : "missing",
        (DWORD)GetProcAddress(m, (LPCSTR)176) == chk ? "is it" : "isn't it");
    if (!chk) {
        put("done\r\n");
        ExitProcess(1);
    }
    version();

    ebp_in = 0xE0E0E001;
    cmp_mode = 1;
    invoke();
    compare("equal CMP");
    cmp_mode = 0;
    incoming = 0x8D5;
    invoke();
    compare("ZF set, other arithmetic bits set");

    handler_at = (DWORD)handler;
    __asm {
        push handler_at
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
    }
    /* Full coverage of low-nibble and low-byte carry boundaries. */
    incoming = 0x891;
    for (extra = 0; extra < 264; extra += 8) {
        calls = 0;
        ebp_in = 0xE0E0E001 + extra;
        invoke();
        compare("ZF clear, sweep");
    }
    /* Keep both pointers fixed while varying input flags. */
    extra = 12;
    ebp_in = 0xE0E0E0FE;
    for (incoming = 0; incoming < 2; incoming++) {
        calls = 0;
        invoke();
        compare("ZF clear, fixed stack");
    }
    incoming = 0;
    for (ebp_in = 0xE0E0E0FC; ebp_in <= 0xE0E0E104; ebp_in += 4) {
        calls = 0;
        invoke();
        compare("ZF clear, varied caller EBP");
    }
    ebp_in = 0xE0E0E0FE;
    incoming = 0x894;
    calls = 0;
    invoke();
    compare("ZF clear, fixed stack");
    cmp_mode = 2;
    calls = 0;
    invoke();
    compare("unequal CMP");
    cmp_mode = 0;
    mutate = 1;
    calls = 0;
    incoming = 0x4;
    invoke();
    compare("handler changed context");
    __asm {
        pop dword ptr fs:[0]
        add esp, 4
    }

    SetUnhandledExceptionFilter(filter);
    mutate = 0;
    filter_calls = 0;
    invoke();
    compare("filter continued");
    mutate = 1;
    filter_calls = 0;
    invoke();
    compare("filter changed context");
    put("done\r\n");
    ExitProcess(0);
}
