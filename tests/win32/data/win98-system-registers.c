/* What a Win32 program at level 3 gets on Windows 98 SE when it reads or
 * writes a debug register, or reads a control register: the exception
 * code its handler sees, or EAX after the instruction when there is
 * none. Each instruction runs with EAX 11223344h. Writes DREG.TXT beside
 * the program. Built with i686-w64-mingw32-gcc -O1 -o DREG.EXE
 * win98-system-registers.c -static-libgcc.
 *
 * Run on Windows 98 SE booted in rust-dos (pentium_iii), no debugger:
 *
 *   mov eax,dr0: no exception, eax 00000000
 *   mov eax,dr1: no exception, eax 00000000
 *   mov eax,dr2: no exception, eax 00000000
 *   mov eax,dr3: no exception, eax 00000000
 *   mov eax,dr6: no exception, eax 11223344
 *   mov eax,dr7: no exception, eax 11223344
 *   mov dr7,eax: no exception, eax 11223344
 *   mov dr0,eax: no exception, eax 11223344
 *   mov eax,cr0: no exception, eax 11223344
 *   mov eax,cr3: no exception, eax 11223344
 *   mov eax,cr4: no exception, eax 11223344
 *
 * Windows 98's VMM takes the #GP of each and goes on after it. The
 * built-in Windows gave the program C0000005 for the debug registers and
 * C0000096 for the control registers.
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static DWORD code, flags;
static int faulted;

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    faulted = 1;
    code = e->ExceptionRecord->ExceptionCode;
    flags = e->ExceptionRecord->ExceptionFlags;
    e->ContextRecord->Eax = 0x5A5A5A5A;
    e->ContextRecord->Eip += 3;
    return EXCEPTION_CONTINUE_EXECUTION;
}

/* 3-byte instructions, each followed by RET, run from a buffer. */
static const struct {
    const char *name;
    unsigned char op[3];
} tests[] = {
    {"mov eax,dr0", {0x0F, 0x21, 0xC0}}, {"mov eax,dr1", {0x0F, 0x21, 0xC8}},
    {"mov eax,dr2", {0x0F, 0x21, 0xD0}}, {"mov eax,dr3", {0x0F, 0x21, 0xD8}},
    {"mov eax,dr6", {0x0F, 0x21, 0xF0}}, {"mov eax,dr7", {0x0F, 0x21, 0xF8}},
    {"mov dr7,eax", {0x0F, 0x23, 0xF8}}, {"mov dr0,eax", {0x0F, 0x23, 0xC0}},
    {"mov eax,cr0", {0x0F, 0x20, 0xC0}}, {"mov eax,cr3", {0x0F, 0x20, 0xD8}},
    {"mov eax,cr4", {0x0F, 0x20, 0xE0}},
};

int main(void)
{
    char path[MAX_PATH], *slash;
    unsigned char *buf;
    FILE *o;
    unsigned i;
    GetModuleFileNameA(0, path, sizeof path);
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "DREG.TXT");
    o = fopen(path, "w");
    buf = VirtualAlloc(0, 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE);
    SetUnhandledExceptionFilter(filter);
    for (i = 0; i < sizeof tests / sizeof tests[0]; i++) {
        DWORD (*f)(DWORD) = (DWORD (*)(DWORD))buf;
        DWORD v;
        memcpy(buf, "\x8B\x44\x24\x04", 4); /* mov eax,[esp+4] */
        memcpy(buf + 4, tests[i].op, 3);
        buf[7] = 0xC3;
        faulted = 0;
        v = f(0x11223344);
        if (faulted)
            fprintf(o, "%s: exception %08lX flags %lu\n", tests[i].name, code, flags);
        else
            fprintf(o, "%s: no exception, eax %08lX\n", tests[i].name, v);
    }
    fclose(o);
    return 0;
}
