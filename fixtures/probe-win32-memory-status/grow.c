/* How Windows' memory figures move as a program commits memory, touches
 * it and fills the disk.
 * With a number KEEP in C:\PRB\ARG.TXT it first fills C: with a file,
 * leaving KEEP MB free.
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MB 0x100000

typedef BOOL (WINAPI *FREEEX)(LPCSTR, PULARGE_INTEGER, PULARGE_INTEGER, PULARGE_INTEGER);

/* VWIN32's DIOC_REGISTERS. */
struct regs { DWORD ebx, edx, ecx, eax, edi, esi, flags; };

static FILE *out;
static HANDLE vwin32;
static FREEEX free_ex;

static DWORD disk_free(void)
{
    ULARGE_INTEGER mine, total, all;
    if (!free_ex || !free_ex("C:\\", &mine, &total, &all))
        return 0;
    return (DWORD)(all.QuadPart / 1024);
}

/* The swap file's size as the directory has it, in KB. */
static DWORD swap_file(void)
{
    WIN32_FIND_DATAA f;
    HANDLE h = FindFirstFileA("C:\\WINDOWS\\WIN386.SWP", &f);
    if (h == INVALID_HANDLE_VALUE)
        return 0;
    FindClose(h);
    return f.nFileSizeLow / 1024;
}

/* Find Swap File (INT 21h AX=440Dh, CX=086Eh): CX:BX, in pages. */
static DWORD find_swap_file(void)
{
    static char path[260];
    struct regs r;
    DWORD got;
    memset(&r, 0, sizeof r);
    r.eax = 0x440D;
    r.ebx = 3;
    r.ecx = 0x086E;
    r.edx = (DWORD)path;
    r.flags = 1;
    if (!DeviceIoControl(vwin32, 1, &r, sizeof r, &r, sizeof r, &got, NULL) || r.flags & 1)
        return 0xFFFFFFFF;
    return (r.ecx & 0xFFFF) << 16 | (r.ebx & 0xFFFF);
}

static void report(const char *when)
{
    MEMORYSTATUS m;
    memset(&m, 0, sizeof m);
    m.dwLength = sizeof m;
    GlobalMemoryStatus(&m);
    fprintf(out, "%s: load %lu, phys %lu of %lu KB, page file %lu of %lu KB\n", when,
            m.dwMemoryLoad, m.dwAvailPhys / 1024, m.dwTotalPhys / 1024,
            m.dwAvailPageFile / 1024, m.dwTotalPageFile / 1024);
    fprintf(out, "  C: %lu KB free, WIN386.SWP %lu KB, Find Swap File %lu pages\n",
            disk_free(), swap_file(), find_swap_file());
    fprintf(out, "  GlobalCompact(0) %lX, GlobalCompact(-1) %lX, LocalCompact(0) %lX\n",
            (DWORD)GlobalCompact(0), (DWORD)GlobalCompact(0xFFFFFFFF), (DWORD)LocalCompact(0));
    fflush(out);
}

static void setting(const char *key)
{
    char text[80];
    GetPrivateProfileStringA("386Enh", key, "(not set)", text, sizeof text, "SYSTEM.INI");
    fprintf(out, "[386Enh] %s=%s\n", key, text);
}

/* Fills C: with a file that leaves `keep` MB, and gives its size in MB. */
static DWORD fill(DWORD keep)
{
    DWORD have = disk_free() / 1024, size;
    HANDLE h;
    if (have <= keep)
        return 0;
    size = have - keep;
    h = CreateFileA("C:\\PRB\\FILL.DAT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    SetFilePointer(h, size * MB, NULL, FILE_BEGIN);
    if (!SetEndOfFile(h))
        fprintf(out, "SetEndOfFile failed, error %lu\n", GetLastError());
    CloseHandle(h);
    return size;
}

int main(void)
{
    int keep = -1;
    FILE *arg = fopen("C:\\PRB\\ARG.TXT", "r");
    static char *at[2048];
    char when[60], *p;
    DWORD n, i, k, error;

    if (arg) {
        fscanf(arg, "%d", &keep);
        fclose(arg);
    }
    out = fopen("C:\\PRB\\PRB.TXT", "w");
    if (!out)
        return 1;
    free_ex = (FREEEX)GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "GetDiskFreeSpaceExA");
    vwin32 = CreateFileA("\\\\.\\VWIN32", 0, 0, NULL, 0, FILE_FLAG_DELETE_ON_CLOSE, NULL);
    fprintf(out, "version %08lX\n", GetVersion());
    setting("PagingFile");
    setting("MinPagingFileSize");
    setting("MaxPagingFileSize");
    setting("Paging");
    report("start");
    if (keep >= 0) {
        n = fill(keep);
        sprintf(when, "a file of %lu MB made", n);
        report(when);
    }

    /* Commit in small steps, then touch the same memory. */
    p = VirtualAlloc(NULL, 64 * MB, MEM_RESERVE, PAGE_READWRITE);
    for (i = 0; i < 64; i++) {
        VirtualAlloc(p + i * MB, MB, MEM_COMMIT, PAGE_READWRITE);
        if (i == 0 || i == 3 || i == 7 || i == 15 || i == 31 || i == 63) {
            sprintf(when, "%lu MB committed", i + 1);
            report(when);
        }
    }
    for (i = 0; i < 64; i++) {
        for (k = 0; k < MB; k += 4096)
            p[i * MB + k] = (char)(k >> 12) | 1;
        if (i == 0 || i == 3 || i == 7 || i == 15 || i == 31 || i == 63) {
            sprintf(when, "%lu MB of them touched", i + 1);
            report(when);
        }
    }
    VirtualFree(p, 0, MEM_RELEASE);
    report("released");

    /* Commit all there is, in blocks of 1 MB. */
    for (n = 0; n < 2048; n++) {
        SetLastError(0);
        at[n] = VirtualAlloc(NULL, MB, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if (!at[n])
            break;
        if (n + 1 == 256 || n + 1 == 512 || n + 1 == 1024) {
            sprintf(when, "%lu MB committed", n + 1);
            report(when);
        }
    }
    error = GetLastError();
    fprintf(out, "committed %lu MB, then error %lu\n", n, n < 2048 ? error : 0);
    report("all committed");
    for (i = 0; i < n; i++)
        VirtualFree(at[i], 0, MEM_RELEASE);
    report("all released");
    if (keep >= 0)
        DeleteFileA("C:\\PRB\\FILL.DAT");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
