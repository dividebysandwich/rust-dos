/* Probes VMM Out_Debug_String (0001_00C2h) at ring 0 on Windows 98 SE
   without a kernel debugger, using the same DPL-3 IDT gate pattern as
   fixtures/probe-ring0-int3/. Logs GPRs and EFLAGS before and after
   VMMCall (0001_00C2h) and VxDJmp (0001_80C2h), the 6 bytes at the
   patched INT 20h site, the first 16 bytes of the target stub, and
   whether unmapped ESI (0xDEAD_BEEF) returns safely. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define VECTOR 0x59

static const char dbg_msg[] = "rust-dos Out_Debug_String probe\r\n";

static volatile DWORD ran;
static volatile DWORD level0_cs;
static volatile DWORD before_eax, before_ebx, before_ecx, before_edx;
static volatile DWORD before_esi, before_edi, before_ebp, before_eflags;
static volatile DWORD after_eax, after_ebx, after_ecx, after_edx;
static volatile DWORD after_esi, after_edi, after_ebp, after_eflags;
static volatile DWORD esi_arg;
static unsigned char site_before[8];
static unsigned char site_after[8];
static unsigned char target_bytes[16];
static volatile DWORD target_addr;
static volatile DWORD got_target;

static void __declspec(naked) site_call_mapped(void)
{
    _asm {
        _emit 0CDh
        _emit 020h
        _emit 0C2h
        _emit 000h
        _emit 001h
        _emit 000h
        ret
    }
}

static void __declspec(naked) site_jmp_mapped(void)
{
    _asm {
        _emit 0CDh
        _emit 020h
        _emit 0C2h
        _emit 080h
        _emit 001h
        _emit 000h
    }
}

static void __declspec(naked) site_call_unmapped(void)
{
    _asm {
        _emit 0CDh
        _emit 020h
        _emit 0C2h
        _emit 000h
        _emit 001h
        _emit 000h
        ret
    }
}

static void __declspec(naked) ring0_call_mapped(void)
{
    _asm {
        pushad
        mov eax, 1
        mov ran, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        mov eax, 11111111h
        mov ebx, 22222222h
        mov ecx, 33333333h
        mov edx, 44444444h
        mov esi, esi_arg
        mov edi, 55555555h
        mov ebp, 66666666h
        mov before_eax, eax
        mov before_ebx, ebx
        mov before_ecx, ecx
        mov before_edx, edx
        mov before_esi, esi
        mov before_edi, edi
        mov before_ebp, ebp
        pushfd
        pop eax
        and eax, 0FFFFF32Ah
        or  eax, 000008C5h
        push eax
        popfd
        pushfd
        pop before_eflags
        mov eax, 11111111h
        call site_call_mapped
        pushfd
        pop after_eflags
        mov after_eax, eax
        mov after_ebx, ebx
        mov after_ecx, ecx
        mov after_edx, edx
        mov after_esi, esi
        mov after_edi, edi
        mov after_ebp, ebp
        popad
        iretd
    }
}

static void __declspec(naked) ring0_jmp_mapped(void)
{
    _asm {
        pushad
        mov eax, 1
        mov ran, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        mov eax, 11111111h
        mov ebx, 22222222h
        mov ecx, 33333333h
        mov edx, 44444444h
        mov esi, esi_arg
        mov edi, 55555555h
        mov ebp, 66666666h
        mov before_eax, eax
        mov before_ebx, ebx
        mov before_ecx, ecx
        mov before_edx, edx
        mov before_esi, esi
        mov before_edi, edi
        mov before_ebp, ebp
        pushfd
        pop eax
        and eax, 0FFFFF32Ah
        or  eax, 000008C5h
        push eax
        popfd
        pushfd
        pop before_eflags
        mov eax, 11111111h
        call site_jmp_mapped
        pushfd
        pop after_eflags
        mov after_eax, eax
        mov after_ebx, ebx
        mov after_ecx, ecx
        mov after_edx, edx
        mov after_esi, esi
        mov after_edi, edi
        mov after_ebp, ebp
        popad
        iretd
    }
}

static void __declspec(naked) ring0_call_unmapped(void)
{
    _asm {
        pushad
        mov eax, 1
        mov ran, eax
        mov ax, cs
        movzx eax, ax
        mov level0_cs, eax
        mov eax, 11111111h
        mov ebx, 22222222h
        mov ecx, 33333333h
        mov edx, 44444444h
        mov esi, esi_arg
        mov edi, 55555555h
        mov ebp, 66666666h
        mov before_eax, eax
        mov before_ebx, ebx
        mov before_ecx, ecx
        mov before_edx, edx
        mov before_esi, esi
        mov before_edi, edi
        mov before_ebp, ebp
        pushfd
        pop eax
        and eax, 0FFFFF32Ah
        or  eax, 000008C5h
        push eax
        popfd
        pushfd
        pop before_eflags
        mov eax, 11111111h
        call site_call_unmapped
        pushfd
        pop after_eflags
        mov after_eax, eax
        mov after_ebx, ebx
        mov after_ecx, ecx
        mov after_edx, edx
        mov after_esi, esi
        mov after_edi, edi
        mov after_ebp, ebp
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

static void dump_hex(FILE *log, const char *label, const unsigned char *p, int n)
{
    int i;
    fprintf(log, "%s:", label);
    for (i = 0; i < n; i++)
        fprintf(log, " %02X", p[i]);
    fprintf(log, "\n");
}

static void run_case(FILE *log, unsigned char *entry, void (*code)(void),
                     void (*site)(void), DWORD esi_val, const char *name)
{
    unsigned char saved[8], gate[8];
    DWORD target = (DWORD)code;
    unsigned char *sp = (unsigned char *)site;

    ran = level0_cs = got_target = target_addr = 0;
    before_eax = before_ebx = before_ecx = before_edx = 0;
    before_esi = before_edi = before_ebp = before_eflags = 0;
    after_eax = after_ebx = after_ecx = after_edx = 0;
    after_esi = after_edi = after_ebp = after_eflags = 0;
    esi_arg = esi_val;
    memcpy(site_before, sp, 8);
    memset(site_after, 0, 8);
    memset(target_bytes, 0, 16);

    memcpy(saved, entry, 8);
    gate[0] = (unsigned char)target;
    gate[1] = (unsigned char)(target >> 8);
    gate[2] = 0x28;
    gate[3] = 0x00;
    gate[4] = 0x00;
    gate[5] = 0xEE;
    gate[6] = (unsigned char)(target >> 16);
    gate[7] = (unsigned char)(target >> 24);

    fprintf(log, "[%s] calling ring 0 via INT %02Xh (ESI=%08lX)\n", name, VECTOR, esi_val);
    fflush(log);
    memcpy(entry, gate, 8);
    _asm int VECTOR
    memcpy(entry, saved, 8);
    memcpy(site_after, sp, 8);

    fprintf(log, "[%s] ran=%lu cs=%04lX\n", name, ran, level0_cs);
    fprintf(log, "[%s] before: EAX=%08lX EBX=%08lX ECX=%08lX EDX=%08lX ESI=%08lX EDI=%08lX EBP=%08lX EFLAGS=%08lX\n",
            name, before_eax, before_ebx, before_ecx, before_edx,
            before_esi, before_edi, before_ebp, before_eflags);
    fprintf(log, "[%s] after : EAX=%08lX EBX=%08lX ECX=%08lX EDX=%08lX ESI=%08lX EDI=%08lX EBP=%08lX EFLAGS=%08lX\n",
            name, after_eax, after_ebx, after_ecx, after_edx,
            after_esi, after_edi, after_ebp, after_eflags);
    dump_hex(log, "  site before", site_before, 6);
    dump_hex(log, "  site after ", site_after, 6);
    if (site_after[0] == 0x2E && (site_after[1] == 0xFF) &&
        (site_after[2] == 0x15 || site_after[2] == 0x25)) {
        DWORD slot;
        memcpy(&slot, site_after + 3, 4);
        fprintf(log, "  indirect slot %08lX\n", slot);
    } else if (site_after[0] == 0xE8 || site_after[0] == 0xE9) {
        long rel;
        DWORD dest;
        memcpy(&rel, site_after + 1, 4);
        dest = (DWORD)sp + 5 + (DWORD)rel;
        fprintf(log, "  rel target %08lX\n", dest);
    } else if (site_after[0] == 0x9A || site_after[0] == 0xEA) {
        DWORD off;
        WORD seg;
        memcpy(&off, site_after + 1, 4);
        memcpy(&seg, site_after + 5, 2);
        fprintf(log, "  far target %04X:%08lX\n", seg, off);
    }
    fflush(log);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *name = (cmd && *cmd) ? cmd : "C:\\OUTDBG.TXT";
    FILE *log = fopen(name, "w");
    struct idtr idt;
    unsigned char *entry;
    OSVERSIONINFO version;
    (void)inst; (void)prev; (void)show;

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

    run_case(log, entry, ring0_call_mapped, site_call_mapped, (DWORD)dbg_msg, "vmmcall_mapped");
    run_case(log, entry, ring0_call_mapped, site_call_mapped, (DWORD)dbg_msg, "vmmcall_mapped_patched");
    run_case(log, entry, ring0_jmp_mapped, site_jmp_mapped, (DWORD)dbg_msg, "vxdjmp_mapped");
    run_case(log, entry, ring0_call_unmapped, site_call_unmapped, 0xDEADBEEFul, "vmmcall_unmapped");

    fprintf(log, "done\n");
    fclose(log);
    return 0;
}
