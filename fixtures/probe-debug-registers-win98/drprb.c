/* DRPRB.EXE: what the debug registers read at level 0 on Windows 98 SE.
   It points an interrupt gate at a handler of its own (with the code
   selector of the divide-error gate, DPL 3), raises the interrupt, and
   the handler reads DR0-DR7 with MOV r32, DRn, DR4 and DR5 included.
   Then it puts the gate back. It reads them twice, with a Sleep between,
   and logs GetThreadContext's debug registers for the thread too.
   Writes C:\DRPRB\DRPRB.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

#define VECTOR 3

static HANDLE log;
static DWORD got[8];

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

/* The handler, at level 0. MOV r32, DR4 and DR5 are written as bytes:
   the assembler doesn't name them. */
static __declspec(naked) void handler(void)
{
    __asm {
        push eax
        mov eax, dr0
        mov got[0], eax
        mov eax, dr1
        mov got[4], eax
        mov eax, dr2
        mov got[8], eax
        mov eax, dr3
        mov got[12], eax
        _emit 0x0F
        _emit 0x21
        _emit 0xE0
        mov got[16], eax
        _emit 0x0F
        _emit 0x21
        _emit 0xE8
        mov got[20], eax
        mov eax, dr6
        mov got[24], eax
        mov eax, dr7
        mov got[28], eax
        pop eax
        iretd
    }
}

static void read_at_level0(const char *when)
{
    BYTE idtr[6];
    BYTE *idt, *gate;
    BYTE saved[8];
    DWORD at = (DWORD)handler;
    WORD sel;
    int i;
    __asm sidt idtr
    idt = (BYTE *)*(DWORD *)(idtr + 2);
    gate = idt + 8 * VECTOR;
    sel = *(WORD *)(idt + 2);
    for (i = 0; i < 8; i++)
        saved[i] = gate[i];
    *(WORD *)(gate + 0) = (WORD)at;
    *(WORD *)(gate + 2) = sel;
    gate[4] = 0;
    gate[5] = 0xEE; /* present, DPL 3, 32-bit interrupt gate */
    *(WORD *)(gate + 6) = (WORD)(at >> 16);
    __asm int VECTOR
    for (i = 0; i < 8; i++)
        gate[i] = saved[i];
    put("%s: DR0 %08lX DR1 %08lX DR2 %08lX DR3 %08lX\r\n", when, got[0], got[1],
        got[2], got[3]);
    put("%s: DR4 %08lX DR5 %08lX DR6 %08lX DR7 %08lX\r\n", when, got[4], got[5],
        got[6], got[7]);
}

void start(void)
{
    CONTEXT ctx;
    BOOL ok;
    CreateDirectoryA("C:\\DRPRB", 0);
    log = CreateFileA("C:\\DRPRB\\DRPRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    read_at_level0("first");
    Sleep(500);
    read_at_level0("after Sleep");
    ctx.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    ok = GetThreadContext(GetCurrentThread(), &ctx);
    put("GetThreadContext %d: Dr0 %08lX Dr1 %08lX Dr2 %08lX Dr3 %08lX Dr6 %08lX "
        "Dr7 %08lX\r\n",
        ok, ctx.Dr0, ctx.Dr1, ctx.Dr2, ctx.Dr3, ctx.Dr6, ctx.Dr7);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
