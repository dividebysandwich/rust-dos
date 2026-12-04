/* LOWPROBE: what a Win32 process may do with the low linear addresses
 * on Windows 98: the first page, pages of the first megabyte (the BIOS
 * data area's page, the monochrome and colour text buffers), one page
 * between 1 and 4 MB and the first page of the program's own image at
 * 4 MB. For each address: VirtualQuery's state and protection, whether
 * a read faults and what it reads, whether a write faults, and whether
 * a changed byte reads back (the byte is put back at once). Then a
 * second copy of the program, started as a child, reads the byte the
 * first wrote at B0000 and writes its own there, to show whether two
 * processes share it. Last, a map of the first 4 MB, a character for
 * each page: '.' where a read faults, 'r' where it reads but writing
 * back the byte it read faults, 'w' where both work. The results go to
 * lowprobe.txt in the current folder.
 *
 * win98-first-megabyte.txt has what it wrote on Windows 98 SE in 86Box
 * (no monochrome adapter).
 *
 * Built with OpenWatcom: wcl386 -bt=nt -l=nt -fe=lowprobe.exe
 * lowprobe.c */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <setjmp.h>

static FILE *out;

/* The addresses tried: the null page, the BIOS data area's page, the
 * monochrome and colour text buffers, one between 1 and 4 MB, and the
 * program's image (its base is 4 MB). */
static const DWORD addresses[] = {0x0, 0x400, 0x1000, 0xB0000, 0xB8000, 0x200000, 0x400000};

/* A fault while `armed` jumps back to the setjmp of the access that made
 * it. (OpenWatcom's _try and _except don't give a reliable result
 * here: after a fault they reported writes as done.) */
static jmp_buf jump;
static volatile int armed;

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    (void)e;
    if (armed) {
        armed = 0;
        longjmp(jump, 1);
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

static int try_read(volatile BYTE *p, BYTE *value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    *value = *p;
    armed = 0;
    return 1;
}

static int try_write(volatile BYTE *p, BYTE value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    *p = value;
    armed = 0;
    return 1;
}

static void probe(DWORD at)
{
    volatile BYTE *p = (volatile BYTE *)at;
    MEMORY_BASIC_INFORMATION mbi;
    BYTE value = 0, back = 0, bytes[4];
    int i, read_ok, write_ok, stuck = 0;

    memset(&mbi, 0, sizeof mbi);
    VirtualQuery((void *)at, &mbi, sizeof mbi);
    fprintf(out, "%08lX: VirtualQuery state %08lX protect %08lX type %08lX base %08lX size %08lX\n",
            at, mbi.State, mbi.Protect, mbi.Type, (DWORD)mbi.BaseAddress, mbi.RegionSize);
    fprintf(out, "  IsBadReadPtr %d IsBadWritePtr %d\n", IsBadReadPtr((void *)at, 1),
            IsBadWritePtr((void *)at, 1));
    read_ok = try_read(p, &value);
    if (!read_ok) {
        fprintf(out, "  read faults\n");
        write_ok = try_write(p, 0x5A);
        fprintf(out, "  write %s\n", write_ok ? "doesn't fault" : "faults");
        return;
    }
    for (i = 0; i < 4; i++) {
        try_read(p + i, &bytes[i]);
    }
    fprintf(out, "  read: %02X %02X %02X %02X\n", bytes[0], bytes[1], bytes[2], bytes[3]);
    write_ok = try_write(p, (BYTE)~value);
    if (write_ok) {
        try_read(p, &back);
        stuck = back == (BYTE)~value;
        try_write(p, value);
    }
    fprintf(out, "  write %s%s\n", write_ok ? "doesn't fault" : "faults",
            write_ok ? (stuck ? ", reads back" : ", doesn't read back") : "");
}

/* The map of the first 4 MB, 64 pages to a line, each line headed by
 * its first address. Writing back the byte read changes nothing. */
static void map(void)
{
    DWORD page;
    BYTE value;
    for (page = 0; page < 0x400; page++) {
        volatile BYTE *p = (volatile BYTE *)(page << 12);
        char c = '.';
        if (page % 64 == 0) fprintf(out, "%08lX ", page << 12);
        if (try_read(p, &value)) c = try_write(p, value) ? 'w' : 'r';
        fputc(c, out);
        if (page % 64 == 63) fputc('\n', out);
    }
}

/* Two processes and B0000: the parent writes 0xA5 and starts the child,
 * which reports what it reads and writes 0x3C; the parent then reads. */
static void shared(const char *self)
{
    volatile BYTE *p = (volatile BYTE *)0xB0010;
    BYTE before = 0, after = 0;
    char cmd[MAX_PATH + 16];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;

    if (!try_read(p, &before) || !try_write(p, 0xA5)) {
        fprintf(out, "shared: B0010 isn't there for the program\n");
        return;
    }
    try_read(p, &after);
    fprintf(out, "shared: B0010 was %02X, parent wrote A5, reads %02X\n", before, after);
    /* The child appends to the file: close it until the child is done. */
    fclose(out);
    sprintf(cmd, "\"%s\" child", self);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        DWORD error = GetLastError();
        out = fopen("lowprobe.txt", "a");
        if (out) fprintf(out, "shared: CreateProcess fails, error %lu\n", error);
        return;
    }
    WaitForSingleObject(pi.hProcess, 30000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    out = fopen("lowprobe.txt", "a");
    if (!out) return;
    try_read(p, &after);
    fprintf(out, "shared: after the child, the parent reads %02X\n", after);
    try_write(p, before);
}

int main(int argc, char **argv)
{
    OSVERSIONINFOA v;
    unsigned i;

    SetUnhandledExceptionFilter(filter);

    if (argc > 1 && strcmp(argv[1], "child") == 0) {
        volatile BYTE *p = (volatile BYTE *)0xB0010;
        BYTE seen = 0;
        out = fopen("lowprobe.txt", "a");
        if (!out) return 1;
        if (try_read(p, &seen) && try_write(p, 0x3C)) {
            fprintf(out, "shared: the child reads %02X and writes 3C\n", seen);
        } else {
            fprintf(out, "shared: B0010 isn't there for the child\n");
        }
        fclose(out);
        return 0;
    }
    out = fopen("lowprobe.txt", "w");
    if (!out) return 1;
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    fprintf(out, "Windows %lu.%lu.%lu %s\n", v.dwMajorVersion, v.dwMinorVersion,
            v.dwBuildNumber & 0xFFFF, v.szCSDVersion);
    for (i = 0; i < sizeof addresses / sizeof addresses[0]; i++) {
        probe(addresses[i]);
    }
    shared(argv[0]);
    if (out) {
        map();
        fclose(out);
    }
    return 0;
}
