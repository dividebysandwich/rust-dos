/* What Windows 98 does with an INT 3 at level 0 when no debugger is
   loaded. Windows 98 leaves the IDT writable from level 3, so the probe
   points an unused vector's gate at its own code, with level 3 allowed
   to call it, and calls it with INT. That code, at level 0, sets a flag
   and keeps its CS, runs INT 3, then sets a second flag and returns
   with IRETD. The probe logs both flags and the CS, to the file given
   as its argument (C:\INT3.TXT by default). The gate is put back
   afterwards. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define VECTOR 0x59

static volatile DWORD before_int3;
static volatile DWORD after_int3;
static volatile DWORD level0_cs;

static void __declspec(naked) level0(void)
{
    _asm {
        push eax
        mov eax, 1
        mov before_int3, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        int 3
        mov eax, 1
        mov after_int3, eax
        pop eax
        iretd
    }
}

#pragma pack(push, 1)
struct idtr {
    WORD limit;
    DWORD base;
};
#pragma pack(pop)

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *name = (cmd && *cmd) ? cmd : "C:\\INT3.TXT";
    FILE *log = fopen(name, "w");
    struct idtr idt;
    unsigned char saved[8], gate[8];
    unsigned char *entry;
    DWORD target = (DWORD)level0;
    OSVERSIONINFO version;

    if (!log)
        return 1;
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionEx(&version);
    fprintf(log, "Windows %lu.%02lu build %lu platform %lu\n",
            version.dwMajorVersion, version.dwMinorVersion,
            version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    _asm sidt idt
    fprintf(log, "IDT base %08lX limit %04X\n", idt.base, idt.limit);
    entry = (unsigned char *)idt.base + VECTOR * 8;
    memcpy(saved, entry, 8);
    /* A 32-bit interrupt gate of DPL 3 to selector 28h, VMM's flat code. */
    gate[0] = (unsigned char)target;
    gate[1] = (unsigned char)(target >> 8);
    gate[2] = 0x28;
    gate[3] = 0x00;
    gate[4] = 0x00;
    gate[5] = 0xEE;
    gate[6] = (unsigned char)(target >> 16);
    gate[7] = (unsigned char)(target >> 24);
    fprintf(log, "calling level 0 code through INT %02Xh\n", VECTOR);
    fflush(log);
    memcpy(entry, gate, 8);
    _asm int VECTOR
    memcpy(entry, saved, 8);
    fprintf(log, "level 0 code ran: %lu, its CS %04lX\n", before_int3, level0_cs);
    fprintf(log, "went on after INT 3: %lu\n", after_int3);
    fprintf(log, "done\n");
    fclose(log);
    return 0;
}
