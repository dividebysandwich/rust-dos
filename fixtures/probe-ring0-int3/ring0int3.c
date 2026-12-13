/* What Windows 98 does with an INT 3 at level 0 when no debugger is
   loaded. Windows 98 leaves the IDT writable from level 3, so the probe
   points an unused vector's gate at its own code, with level 3 allowed
   to call it, and calls it with INT. That code, at level 0, keeps its
   CS, puts known values in EBX, ECX, EDX, ESI, EDI and EBP, keeps
   EFLAGS, and runs INT 3, in one case as the one-byte CCh and in the
   other as CD 03. After it, the code keeps the six registers and
   EFLAGS, sets a flag and returns with IRETD. The probe logs, for each
   case, whether the code went on, the registers and the flags before
   and after, to the file given as its argument (C:\INT3.TXT by
   default). The gate is put back afterwards. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define VECTOR 0x59

static volatile DWORD ran;
static volatile DWORD went_on;
static volatile DWORD level0_cs;
static volatile DWORD flags_before;
static volatile DWORD flags_after;
static volatile DWORD after_ebx, after_ecx, after_edx;
static volatile DWORD after_esi, after_edi, after_ebp;

static void __declspec(naked) level0_cc(void)
{
    _asm {
        pushad
        mov eax, 1
        mov ran, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        mov ebx, 11111111h
        mov ecx, 22222222h
        mov edx, 33333333h
        mov esi, 44444444h
        mov edi, 55555555h
        mov ebp, 66666666h
        pushfd
        pop eax
        mov flags_before, eax
        int 3
        pushfd
        pop eax
        mov flags_after, eax
        mov after_ebx, ebx
        mov after_ecx, ecx
        mov after_edx, edx
        mov after_esi, esi
        mov after_edi, edi
        mov after_ebp, ebp
        mov eax, 1
        mov went_on, eax
        popad
        iretd
    }
}

static void __declspec(naked) level0_cd(void)
{
    _asm {
        pushad
        mov eax, 1
        mov ran, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        mov ebx, 11111111h
        mov ecx, 22222222h
        mov edx, 33333333h
        mov esi, 44444444h
        mov edi, 55555555h
        mov ebp, 66666666h
        pushfd
        pop eax
        mov flags_before, eax
        _emit 0CDh
        _emit 03h
        pushfd
        pop eax
        mov flags_after, eax
        mov after_ebx, ebx
        mov after_ecx, ecx
        mov after_edx, edx
        mov after_esi, esi
        mov after_edi, edi
        mov after_ebp, ebp
        mov eax, 1
        mov went_on, eax
        popad
        iretd
    }
}

#pragma pack(push, 1)
struct idtr {
    WORD limit;
    DWORD base;
};
#pragma pack(pop)

static void run_case(FILE *log, unsigned char *entry, void (*code)(void),
                     const char *form)
{
    unsigned char saved[8], gate[8];
    DWORD target = (DWORD)code;

    ran = went_on = level0_cs = flags_before = flags_after = 0;
    after_ebx = after_ecx = after_edx = 0;
    after_esi = after_edi = after_ebp = 0;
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
    fprintf(log, "%s: calling level 0 code through INT %02Xh\n", form, VECTOR);
    fflush(log);
    memcpy(entry, gate, 8);
    _asm int VECTOR
    memcpy(entry, saved, 8);
    fprintf(log, "%s: level 0 code ran: %lu, its CS %04lX\n", form, ran,
            level0_cs);
    fprintf(log, "%s: went on after INT 3: %lu\n", form, went_on);
    fprintf(log, "%s: EBX %08lX ECX %08lX EDX %08lX (11111111 22222222 33333333 before)\n",
            form, after_ebx, after_ecx, after_edx);
    fprintf(log, "%s: ESI %08lX EDI %08lX EBP %08lX (44444444 55555555 66666666 before)\n",
            form, after_esi, after_edi, after_ebp);
    fprintf(log, "%s: EFLAGS before %08lX after %08lX\n", form, flags_before,
            flags_after);
    fflush(log);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *name = (cmd && *cmd) ? cmd : "C:\\INT3.TXT";
    FILE *log = fopen(name, "w");
    struct idtr idt;
    unsigned char *entry;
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
    run_case(log, entry, level0_cc, "CC");
    run_case(log, entry, level0_cd, "CD 03");
    fprintf(log, "done\n");
    fclose(log);
    return 0;
}
