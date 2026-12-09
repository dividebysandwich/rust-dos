/* Native Windows 98 comparison for WinQuake's PMPRO32 selector path.
 * Uses the original game's two unchanged DLLs beside the probe.
 * Reads only and records behavior, not BIOS or video-memory contents. */
#include <windows.h>
#include <setjmp.h>
#include <stdio.h>

typedef unsigned short ( __cdecl *CreateSelector)(DWORD, DWORD);
typedef unsigned short ( __cdecl *BiosSelector)(void);
typedef unsigned char ( __cdecl *GetByte)(unsigned short, DWORD);
typedef void ( __cdecl *FreeSelector)(unsigned short);
typedef BOOL (WINAPI *SelectorEntry)(HANDLE, DWORD, void *);

static FILE *out;
static jmp_buf recover;
static volatile int armed;
static volatile BYTE sample;
static volatile DWORD fault, fault_at;

static unsigned short read_ds(void);
#pragma aux read_ds = "mov ax, ds" value [ax] modify exact [ax]

static unsigned short read_cs(void);
#pragma aux read_cs = "mov ax, cs" value [ax] modify exact [ax]

static LONG WINAPI failed(EXCEPTION_POINTERS *e)
{
    if (!armed)
        return EXCEPTION_CONTINUE_SEARCH;
    armed = 0;
    fault = e->ExceptionRecord->ExceptionCode;
    if (e->ExceptionRecord->NumberParameters >= 2)
        fault_at = e->ExceptionRecord->ExceptionInformation[1];
    longjmp(recover, 1);
    return EXCEPTION_CONTINUE_SEARCH;
}

static void trial(const char *label, unsigned short sel, DWORD offset,
                  GetByte read_seg, SelectorEntry descriptor)
{
    BYTE e[8];
    DWORD base, limit;

    fprintf(out, "%s selector=%04X offset=%08lX\n", label, sel, offset);
    if (descriptor && descriptor(GetCurrentThread(), sel, e)) {
        base = (DWORD)e[2] | ((DWORD)e[3] << 8) | ((DWORD)e[4] << 16)
            | ((DWORD)e[7] << 24);
        limit = (DWORD)e[0] | ((DWORD)e[1] << 8)
            | (((DWORD)e[6] & 15) << 16);
        if (e[6] & 0x80)
            limit = (limit << 12) | 0xFFF;
        fprintf(out, "  base=%08lX limit=%08lX access=%02X\n", base, limit, e[5]);
    } else {
        fprintf(out, "  descriptor unavailable\n");
    }
    fflush(out);
    fault = 0;
    fault_at = 0;
    if (setjmp(recover) == 0) {
        armed = 1;
        if (read_seg)
            sample = read_seg(sel, offset);
        else
            sample = *(volatile BYTE *)offset;
        armed = 0;
        fprintf(out, "  read works\n");
    } else {
        fprintf(out, "  read faults: %08lX at %08lX\n", fault, fault_at);
    }
    fflush(out);
}

int main(void)
{
    HMODULE pm, kernel;
    CreateSelector create;
    BiosSelector bios;
    FreeSelector release;
    GetByte read_seg;
    SelectorEntry descriptor;
    unsigned short sel;
    static const DWORD bases[] = {0, 0x400, 0xB8000};
    static const DWORD offsets[] = {0x410, 0x10, 0};
    int i;

    out = fopen("C:\\BDAPROB2.TXT", "w");
    if (!out)
        return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    SetCurrentDirectoryA("D:\\");
    pm = LoadLibraryA("PMPRO32.DLL");
    if (!pm) {
        fprintf(out, "LoadLibrary PMPRO32 fails: %lu\n", GetLastError());
        fclose(out);
        return 3;
    }
    create = (CreateSelector)GetProcAddress(pm, "_PM_createSelector");
    bios = (BiosSelector)GetProcAddress(pm, "_PM_getBIOSSelector");
    release = (FreeSelector)GetProcAddress(pm, "_PM_freeSelector");
    read_seg = (GetByte)GetProcAddress(pm, "_PM_getByte");
    kernel = GetModuleHandleA("KERNEL32.DLL");
    descriptor = (SelectorEntry)GetProcAddress(kernel, "GetThreadSelectorEntry");
    if (!create || !bios || !release || !read_seg) {
        fprintf(out, "PMPRO32 entry point missing\n");
        fclose(out);
        return 4;
    }
    SetUnhandledExceptionFilter(failed);
    fprintf(out, "native CS=%04X DS=%04X\n", read_cs(), read_ds());
    trial("flat before create", read_ds(), 0x410, NULL, descriptor);
    for (i = 0; i != 3; ++i) {
        fprintf(out, "create selector for %08lX\n", bases[i]);
        fflush(out);
        sel = create(bases[i], 0xffff);
        if (i < 2)
            trial("flat while selector live", read_ds(), 0x410, NULL, descriptor);
        trial("segmented read", sel, offsets[i], read_seg, descriptor);
        if (i < 2)
            trial("flat after segmented read", read_ds(), 0x410, NULL, descriptor);
        if (sel)
            release(sel);
        if (i < 2)
            trial("flat after selector free", read_ds(), 0x410, NULL, descriptor);
    }
    sel = bios();
    trial("PMPRO32 BIOS selector", sel, 0x10, read_seg, descriptor);
    SetUnhandledExceptionFilter(NULL);
    FreeLibrary(pm);
    fclose(out);
    return 0;
}
