/* PRIVINS.EXE: what a Win32 program's privileged instructions do on
   Windows 98: which run, with what in the register, and which raise which
   exception. Tomb Raider: The Lost Artifact reads CR4 as it starts. Logs
   to C:\PRIVINS\OUT.TXT, each line flushed before the instruction it
   names runs, ending with "done". Built without the C library (build.sh). */
#include <windows.h>

struct regs { DWORD eax, ecx, edx, ebx, esi, edi, flags; };

static HANDLE out;
static char line[600];
static struct regs in, got;
static BYTE *code;
static DWORD fault, fault_at;
static DWORD back_esp __attribute__((used)), steps __attribute__((used));

struct frame { struct frame *next; void *handler; };

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    FlushFileBuffers(out);
}

/* A fault: note it, and go on after the instruction's code. */
static int __cdecl faulted(EXCEPTION_RECORD *e, void *f, CONTEXT *c, void *d)
{
    (void)f; (void)d;
    fault = e->ExceptionCode;
    fault_at = (DWORD)e->ExceptionAddress - (DWORD)code;
    c->Eip = (DWORD)code + 32;
    c->EFlags &= ~0x100;
    return 0;
}

/* Run the instruction at `code` with the registers `in`. */
static void __attribute__((noinline)) run(void)
{
    struct frame f;
    f.handler = (void *)faulted;
    __asm__ volatile(
        "movl %%fs:0, %%eax\n\t"
        "movl %%eax, (%0)\n\t"
        "movl %0, %%fs:0\n\t"
        "pushal\n\t"
        "movl %%esp, _back_esp\n\t"
        "movl _in, %%eax\n\t"
        "movl _in+4, %%ecx\n\t"
        "movl _in+8, %%edx\n\t"
        "movl _in+12, %%ebx\n\t"
        "movl _in+16, %%esi\n\t"
        "movl _in+20, %%edi\n\t"
        "xorl %%ebp, %%ebp\n\t"
        "call *_code\n\t"
        "movl %%ebp, _steps\n\t"
        "movl %%eax, _got\n\t"
        "movl %%ecx, _got+4\n\t"
        "movl %%edx, _got+8\n\t"
        "movl %%ebx, _got+12\n\t"
        "movl %%esi, _got+16\n\t"
        "movl %%edi, _got+20\n\t"
        "pushfl\n\t"
        "popl _got+24\n\t"
        "movl _back_esp, %%esp\n\t"
        "sti\n\t"
        "popal\n\t"
        : : "r"(&f) : "eax", "memory", "cc");
    __asm__ volatile("movl %0, %%fs:0" : : "r"(f.next) : "memory");
}

/* `bytes` in hexadecimal, with `name` for the log. Behind them are INC EBP
   to the end at +32, of which `run` counts those that ran: where the
   program went on. */
static void try(const char *name, const char *bytes)
{
    static const char *const names[] = { "eax", "ecx", "edx", "ebx", "esi", "edi" };
    char *o = line;
    int i, n = 0;
    for (i = 0; i < 64; i++)
        code[i] = 0x45;
    for (; bytes[0]; bytes += bytes[2] ? 3 : 2, n++) {
        int hi = bytes[0] <= '9' ? bytes[0] - '0' : bytes[0] - 'A' + 10;
        int lo = bytes[1] <= '9' ? bytes[1] - '0' : bytes[1] - 'A' + 10;
        code[n] = (BYTE)(hi << 4 | lo);
    }
    code[32] = 0xC3;
    steps = 0;
    fault = 0;
    wsprintfA(line, "%s: ", name);
    put(line);
    run();
    if (fault)
        o += wsprintfA(o, "exception %08X at +%u", fault, fault_at);
    else
        o += wsprintfA(o, "runs, goes on at +%u", 32 - steps);
    for (i = 0; i < 6; i++) {
        DWORD was = ((DWORD *)&in)[i], is = ((DWORD *)&got)[i];
        if (was != is)
            o += wsprintfA(o, ", %s %08X", names[i], is);
    }
    lstrcpyA(o, "\r\n");
    put(line);
}

/* MOV EAX, DR0 in a thread of its own. */
static DWORD WINAPI other(void *p)
{
    (void)p;
    try("MOV EAX, DR0 in another thread", "0F 21 C0");
    return 0;
}

static void fill(void)
{
    in.eax = 0x11111111;
    in.ecx = 0x22222222;
    in.edx = 0x33333333;
    in.ebx = 0x44444444;
    in.esi = 0x55555555;
    in.edi = 0x66666666;
}

void start(void)
{
    static BYTE scratch[64];
    static char name[64], bytes[16];
    static const char hex[] = "0123456789ABCDEF";
    int i;

    CreateDirectoryA("C:\\PRIVINS", NULL);
    out = CreateFileA("C:\\PRIVINS\\OUT.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    code = VirtualAlloc(NULL, 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE);

    put("-- the processor\r\n");
    fill();
    in.eax = 0;
    try("CPUID 0", "0F A2");
    in.eax = 1;
    try("CPUID 1", "0F A2");

    put("-- reads\r\n");
    fill();
    for (i = 0; i < 8; i++) {
        wsprintfA(name, "MOV EAX, CR%d", i);
        wsprintfA(bytes, "0F 20 %c%c", hex[0xC + (i >> 1)], (i & 1) ? '8' : '0');
        try(name, bytes);
    }
    try("MOV ECX, CR4", "0F 20 E1");
    try("MOV EDI, CR0", "0F 20 C7");
    try("MOV EAX, CR4 with a REP before it", "F3 0F 20 E0");
    try("MOV EAX, CR4 with an operand size before it", "66 0F 20 E0");
    try("MOV EAX, CR4 with a segment before it", "2E 0F 20 E0");
    try("MOV EAX, CR4 with mod 0", "0F 20 20");
    for (i = 0; i < 8; i++) {
        wsprintfA(name, "MOV EAX, DR%d", i);
        wsprintfA(bytes, "0F 21 %c%c", hex[0xC + (i >> 1)], (i & 1) ? '8' : '0');
        try(name, bytes);
    }
    try("MOV ESI, DR7", "0F 21 FE");
    try("MOV EAX, TR6", "0F 24 F0");
    try("MOV TR6, EAX", "0F 26 F0");
    try("SMSW EAX", "0F 01 E0");
    in.eax = (DWORD)scratch;
    try("SGDT [EAX]", "0F 01 00");
    try("SIDT [EAX]", "0F 01 08");
    fill();
    try("SLDT EAX", "0F 00 C0");
    try("STR EAX", "0F 00 C8");
    try("RDTSC", "0F 31");
    in.ecx = 0x10;
    try("RDMSR of 10h", "0F 32");
    in.ecx = 0;
    try("RDPMC of 0", "0F 33");

    put("-- the rest\r\n");
    fill();
    try("CLI", "FA");
    try("STI", "FB");
    try("CLTS", "0F 06");
    try("WBINVD", "0F 09");
    try("INVD", "0F 08");
    try("CLTS with a segment before it", "2E 0F 06");
    try("HLT with a REP before it", "F3 F4");
    try("CLI with an operand size before it", "66 FA");
    try("MOV CR0, EAX with a segment before it", "2E 0F 22 C0");
    in.eax = (DWORD)scratch;
    try("INVLPG [EAX]", "0F 01 38");
    fill();
    in.edx = 0x3DA;
    try("IN AL, DX of 3DAh", "EC");
    fill();
    try("HLT", "F4");
    in.eax = 0x10 | (DWORD)scratch;
    try("LMSW of what SMSW gives", "0F 01 E3 0F 01 F3");
    fill();
    in.eax = 0x12345678;
    try("MOV DR0, EAX of 12345678h", "0F 23 C0");
    in.eax = 0x11111111;
    try("MOV EAX, DR0 after it", "0F 21 C0");
    in.eax = 0;
    try("MOV DR0, EAX of 0", "0F 23 C0");
    in.eax = 0xFFFF0FF0;
    try("MOV DR6, EAX of FFFF0FF0h", "0F 23 F0");
    in.eax = 0x400;
    try("MOV DR7, EAX of 400h", "0F 23 F8");
    in.eax = 0;
    try("MOV CR2, EAX of 0", "0F 22 D0");
    in.ecx = 0x10;
    in.edx = 0;
    try("WRMSR of 0 to 10h", "0F 30");
    in.eax = (DWORD)scratch;
    try("LGDT [EAX] of zeros", "0F 01 10");
    try("LIDT [EAX] of zeros", "0F 01 18");
    in.eax = 0;
    try("LLDT AX of 0", "0F 00 D0");
    try("LTR AX of 0", "0F 00 D8");

    /* What a write leaves. SMSW gives CR0's low half. */
    put("-- after a write\r\n");
    fill();
    try("SMSW EAX", "0F 01 E0");
    try("CLTS, SMSW EAX", "0F 06 0F 01 E0");
    in.ebx = 0x8001003F;
    try("MOV CR0, EBX of 8001003Fh, SMSW EAX", "0F 22 C3 0F 01 E0");
    in.ebx = 0x80010011;
    try("MOV CR0, EBX of 80010011h, SMSW EAX", "0F 22 C3 0F 01 E0");
    in.ebx = 0x00000011;
    try("MOV CR0, EBX of 11h (no paging), SMSW EAX", "0F 22 C3 0F 01 E0");
    in.ebx = 0;
    try("MOV CR0, EBX of 0, SMSW EAX", "0F 22 C3 0F 01 E0");
    /* CR4's TSD makes RDTSC fault at level 3, its DE makes DR4 one that
       isn't there. */
    in.ebx = 0x2DC;
    try("MOV CR4, EBX of 2DCh, RDTSC", "0F 22 E3 0F 31");
    try("MOV EAX, DR4 after it", "0F 21 E0");
    in.ebx = 0;
    try("MOV CR4, EBX of 0", "0F 22 E3");
    try("MOV CR3, EBX of 0", "0F 22 DB");
    put("goes on\r\n");
    Sleep(200);
    put("and after another program had the processor\r\n");
    in.eax = 0x12345678;
    try("MOV DR0, EAX of 12345678h", "0F 23 C0");
    {
        static CONTEXT c;
        c.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        i = GetThreadContext(GetCurrentThread(), &c);
        wsprintfA(line, "GetThreadContext: %d, Dr0 %08X, Dr6 %08X, Dr7 %08X\r\n", i, c.Dr0, c.Dr6,
                  c.Dr7);
        put(line);
    }
    {
        DWORD id;
        HANDLE t;
        fill();
        t = CreateThread(NULL, 0, other, NULL, 0, &id);
        WaitForSingleObject(t, INFINITE);
        CloseHandle(t);
    }
    in.eax = 0;
    try("MOV DR0, EAX of 0", "0F 23 C0");

    /* The others of them. */
    fill();
    for (i = 1; i < 8; i++) {
        in.eax = 0x12345670 + i;
        if (i > 3)
            in.eax = i == 7 ? 0x400 : 0xFFFF0FF0;
        wsprintfA(name, "MOV DR%d, EAX of %Xh", i, in.eax);
        wsprintfA(bytes, "0F 23 %c%c", hex[0xC + (i >> 1)], (i & 1) ? '8' : '0');
        try(name, bytes);
    }
    in.eax = 0x11111111;
    for (i = 0; i < 8; i++) {
        wsprintfA(name, "MOV EAX, DR%d after it", i);
        wsprintfA(bytes, "0F 21 %c%c", hex[0xC + (i >> 1)], (i & 1) ? '8' : '0');
        try(name, bytes);
    }

    /* Breakpoints: one that the MOVs would set, and one that the thread's
       context sets, on the INC EBP at +16. */
    put("-- breakpoints\r\n");
    fill();
    in.ebx = (DWORD)code + 16;
    in.ecx = 0x401;
    try("MOV DR0, EBX of +16, MOV DR7, ECX of 401h", "0F 23 C3 0F 23 F9");
    try("the same code again", "0F 23 C3 0F 23 F9");
    in.ecx = 0x400;
    try("MOV DR7, ECX of 400h", "0F 23 F9");
    in.ebx = 0;
    try("MOV DR0, EBX of 0", "0F 23 C3");
    for (i = 0; i < 2; i++) {
        static CONTEXT c;
        BOOL ok;
        c.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        GetThreadContext(GetCurrentThread(), &c);
        c.Dr0 = i ? 0 : (DWORD)code + 16;
        c.Dr6 = 0;
        c.Dr7 = i ? 0 : 0x401;
        c.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        ok = SetThreadContext(GetCurrentThread(), &c);
        wsprintfA(line, "SetThreadContext, a breakpoint at +16 %s: %d\r\n", i ? "gone" : "set", ok);
        put(line);
        fill();
        in.eax = 0;
        try("NOP", "90");
        try("MOV EAX, DR0", "0F 21 C0");
        try("MOV EAX, DR7", "0F 21 F8");
        try("MOV DR0, EAX of 0", "0F 23 C0");
        try("NOP", "90");
        c.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        GetThreadContext(GetCurrentThread(), &c);
        wsprintfA(line, "GetThreadContext: Dr0 %s, Dr7 %08X\r\n",
                  c.Dr0 == (DWORD)code + 16 ? "+16" : c.Dr0 ? "another" : "0", c.Dr7);
        put(line);
    }

    /* How long HLT takes, against an instruction that only faults. */
    for (i = 0; i < 6; i++) {
        LARGE_INTEGER a, b, f;
        fill();
        code[0] = i & 1 ? 0xFA : 0xF4;
        code[1] = 0xC3;
        QueryPerformanceFrequency(&f);
        QueryPerformanceCounter(&a);
        run();
        QueryPerformanceCounter(&b);
        wsprintfA(line, "%s took %u us\r\n", i & 1 ? "CLI" : "HLT",
                  MulDiv((int)(b.QuadPart - a.QuadPart), 1000000, (int)f.QuadPart));
        put(line);
        code[0] = 0xFB;
        run();
    }
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
