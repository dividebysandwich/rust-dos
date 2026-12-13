/* CHKESP.EXE: what MSVCRT.DLL's _chkesp does on Windows 98 SE. Code
   built with Visual C++'s /GZ calls it after a call through a pointer,
   with the flags of `cmp esi, esp`. The probe calls it twice with
   known values in every register: once with ZF set, and logs whether
   the registers, ESP and ZF came back as they were; then with ZF clear,
   and logs what the unhandled exception filter gets, or that the call
   returned. Writes C:\CHK\CHK.TXT. Built without the C runtime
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

static DWORD chk;
static DWORD before, after, flags;
static DWORD regs[7];
static const DWORD want[7] = {0xA0A0A0A0, 0xB0B0B0B0, 0xC0C0C0C0, 0xD0D0D0D0,
                              0x51515151, 0xD1D1D1D1, 0xE0E0E0E0};
static const char *names[7] = {"EAX", "EBX", "ECX", "EDX", "ESI", "EDI", "EBP"};

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    DWORD at = (DWORD)e->ExceptionRecord->ExceptionAddress - chk;
    put("ZF clear: exception %08lX, %s _chkesp\r\n",
        e->ExceptionRecord->ExceptionCode, at < 64 ? "in" : "outside");
    put("done\r\n");
    ExitProcess(0);
    return EXCEPTION_EXECUTE_HANDLER;
}

void start(void)
{
    HMODULE m;
    int i, kept = 1;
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
    __asm {
        pushad
        push ebp
        mov before, esp
        mov eax, 0A0A0A0A0h
        mov ebx, 0B0B0B0B0h
        mov ecx, 0C0C0C0C0h
        mov edx, 0D0D0D0D0h
        mov esi, 051515151h
        mov edi, 0D1D1D1D1h
        mov ebp, 0E0E0E0E0h
        cmp esi, esi
        call dword ptr [chk]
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
        pop ebp
        popad
    }
    for (i = 0; i < 7; i++) {
        if (regs[i] != want[i]) {
            put("ZF set: %s changed to %08lX\r\n", names[i], regs[i]);
            kept = 0;
        }
    }
    put("ZF set: returned, registers %s, ESP %s, ZF %s\r\n",
        kept ? "kept" : "changed", after == before ? "kept" : "changed",
        flags & 0x40 ? "set" : "clear");
    SetUnhandledExceptionFilter(filter);
    __asm {
        test esp, esp
        call dword ptr [chk]
    }
    put("ZF clear: returned\r\n");
    put("done\r\n");
    ExitProcess(0);
}
