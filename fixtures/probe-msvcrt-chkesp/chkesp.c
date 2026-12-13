/* CHKESP.EXE: what MSVCRT.DLL's _chkesp does on Windows 98 SE. Code
   built with Visual C++'s /GZ calls it with the flags of a comparison
   of ESP with the value it should have. The probe logs MSVCRT.DLL's
   file version and calls _chkesp three times, with known values in
   every register and CF set as a marker: with ZF set, and logs whether
   the registers, ESP and the arithmetic flags came back as they were;
   with ZF clear under an exception handler of its own that lets the
   program go on, at four stack positions 4 bytes apart, and logs what
   the handler gets (the exception, where EIP is, ESP, EBP and the
   arithmetic flags in the context) and how the call returns; and
   with ZF clear and no handler, and logs what the unhandled exception
   filter gets. Writes C:\CHK\CHK.TXT. Built without the C runtime
   (build.cmd). */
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
static DWORD regs[7];
static const DWORD want[7] = {0xA0A0A0A0, 0xB0B0B0B0, 0xC0C0C0C0, 0xD0D0D0D0,
                              0x51515151, 0xD1D1D1D1, 0xE0E0E0E0};
static const char *names[7] = {"EAX", "EBX", "ECX", "EDX", "ESI", "EDI", "EBP"};

static void compare(const char *what)
{
    int i, kept = 1;
    for (i = 0; i < 7; i++) {
        if (regs[i] != want[i]) {
            put("%s: %s changed to %08lX\r\n", what, names[i], regs[i]);
            kept = 0;
        }
    }
    put("%s: returned, registers %s, ESP %s, flags %03lX before, %03lX after\r\n",
        what, kept ? "kept" : "changed", after == before ? "kept" : "changed",
        fbefore & ARITH, flags & ARITH);
}

/* The handler of the second call: it logs where the exception is and
   lets the program go on, the first time with the context as it is. If
   it is called again (EIP still on the breakpoint), it steps over it. */
static EXCEPTION_DISPOSITION __cdecl handler(EXCEPTION_RECORD *r, void *frame,
                                             CONTEXT *c, void *d)
{
    long esp = (long)c->Esp - (long)before;
    long ebp = (long)c->Ebp - (long)before;
    (void)frame;
    (void)d;
    calls++;
    put("handler %lu: ESP %02lX at the call, exception %08lX at _chkesp+%s, "
        "EIP %s the address, context ESP %ld from the caller's, EBP %s (%ld), "
        "context flags %03lX\r\n",
        calls, before & 0xFF, r->ExceptionCode,
        (DWORD)r->ExceptionAddress - chk < 64 ? "small" : "far",
        c->Eip == (DWORD)r->ExceptionAddress
            ? "at"
            : (c->Eip == (DWORD)r->ExceptionAddress + 1 ? "one after" : "elsewhere from"),
        esp, c->Ebp == 0xE0E0E0E0 ? "the caller's" : "another", ebp,
        c->EFlags & ARITH);
    if (calls == 2)
        c->Eip++;
    if (calls > 2) {
        put("done\r\n");
        ExitProcess(2);
    }
    return ExceptionContinueExecution;
}

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    DWORD at = (DWORD)e->ExceptionRecord->ExceptionAddress - chk;
    put("ZF clear, no handler: exception %08lX, %s _chkesp\r\n",
        e->ExceptionRecord->ExceptionCode, at < 64 ? "in" : "outside");
    put("done\r\n");
    ExitProcess(0);
    return EXCEPTION_EXECUTE_HANDLER;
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

/* Load the registers, call _chkesp with the flags `OP A, B` leaves, CF set
   too, and keep what comes back. */
#define CALL_CHKESP(OP, A, B)                                                 \
    __asm pushad                                                              \
    __asm push ebp                                                            \
    __asm sub esp, extra                                                      \
    __asm mov before, esp                                                     \
    __asm mov eax, 0A0A0A0A0h                                                 \
    __asm mov ebx, 0B0B0B0B0h                                                 \
    __asm mov ecx, 0C0C0C0C0h                                                 \
    __asm mov edx, 0D0D0D0D0h                                                 \
    __asm mov esi, 051515151h                                                 \
    __asm mov edi, 0D1D1D1D1h                                                 \
    __asm mov ebp, 0E0E0E0E0h                                                 \
    __asm OP A, B                                                             \
    __asm stc                                                                 \
    __asm pushfd                                                              \
    __asm pop fbefore                                                         \
    __asm call dword ptr [chk]                                                \
    __asm pushfd                                                              \
    __asm pop flags                                                           \
    __asm mov after, esp                                                      \
    __asm mov regs[0], eax                                                    \
    __asm mov regs[4], ebx                                                    \
    __asm mov regs[8], ecx                                                    \
    __asm mov regs[12], edx                                                   \
    __asm mov regs[16], esi                                                   \
    __asm mov regs[20], edi                                                   \
    __asm mov regs[24], ebp                                                   \
    __asm add esp, extra                                                      \
    __asm pop ebp                                                             \
    __asm popad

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

    CALL_CHKESP(cmp, esi, esi)
    compare("ZF set");

    /* An exception handler of our own around the second call. */
    handler_at = (DWORD)handler;
    __asm {
        push handler_at
        push dword ptr fs:[0]
        mov dword ptr fs:[0], esp
    }
    for (extra = 0; extra < 16; extra += 4) {
        calls = 0;
        CALL_CHKESP(test, esp, esp)
        compare("ZF clear, handler goes on");
    }
    __asm {
        pop dword ptr fs:[0]
        add esp, 4
    }

    SetUnhandledExceptionFilter(filter);
    __asm {
        test esp, esp
        call dword ptr [chk]
    }
    put("ZF clear, no handler: returned\r\n");
    put("done\r\n");
    ExitProcess(0);
}
