/* LOWMAP: what a Win32 program finds below its own image, from 00100000 to
 * 003FFFFF, on Windows 98, and at the end of the first megabyte.
 *
 * - a map of the first 4 MB: '.' where a read faults, 'r' where only a
 *   write does, 'w' where both work. It is made again after the pages were
 *   looked at;
 * - whether ring 3 can read the page tables where VMM keeps them
 *   (FF800000), and if so each page's physical page and the entry's low 12
 *   bits;
 * - for each page from 000F0000 on that can be read, whether it holds the
 *   same as the page 1 MB below it (as with the A20 line off), nothing but
 *   zeros, or something else. What it holds is the system's, so it isn't
 *   written out;
 * - dword, word and byte reads across 000FFFFF, compared with the bytes on
 *   both sides, and a dword write there that puts back what it read;
 * - whether a byte written at 00100000 shows at 00110000, one of the video
 *   memory at 001A0000 and 001B0000, and one at 0000A000 at 0010A000. The
 *   bytes are put back at once;
 * - a byte at 0010FFE0, near the end of the high memory area: whether a
 *   second process and a DOS program (HMADOS.COM, which reads FFFF:FFF0)
 *   find what this one wrote, and whether this one finds what they wrote.
 *   The byte is put back.
 * - VirtualQuery and IsBadReadPtr of some addresses, and whether
 *   VirtualAlloc reserves or commits memory there, asked for by address.
 *
 * The log is lowmap.txt in the current folder; its last line is "done".
 * README.md says how it is built and run. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <setjmp.h>

#define PAGE 0x1000UL
#define TABLES 0xFF800000UL
#define MARK ((volatile BYTE *)0x0010FFE0)

static FILE *out;

/* A fault while `armed` jumps back to the setjmp of the access that made
 * it, as in tests/win32/data/win98-first-megabyte.c. */
static jmp_buf jump;
static volatile int armed;

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    if (armed) {
        armed = 0;
        longjmp(jump, 1);
    }
    /* Not one the probe expects: say where, for the log. */
    if (out) {
        fprintf(out, "exception %08lX at %08lX, address %08lX\n",
                e->ExceptionRecord->ExceptionCode,
                (DWORD)e->ExceptionRecord->ExceptionAddress,
                e->ExceptionRecord->ExceptionInformation[1]);
        fprintf(out, "done\n");
        fclose(out);
        ExitProcess(1);
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

static int try_read(DWORD at, BYTE *value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    *value = *(volatile BYTE *)at;
    armed = 0;
    return 1;
}

static int try_write(DWORD at, BYTE value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    *(volatile BYTE *)at = value;
    armed = 0;
    return 1;
}

static int try_read_n(DWORD at, int size, DWORD *value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    if (size == 4) *value = *(volatile DWORD *)at;
    else if (size == 2) *value = *(volatile WORD *)at;
    else *value = *(volatile BYTE *)at;
    armed = 0;
    return 1;
}

static int try_write4(DWORD at, DWORD value)
{
    if (setjmp(jump)) return 0;
    armed = 1;
    *(volatile DWORD *)at = value;
    armed = 0;
    return 1;
}

/* Whether the page at `at` can be read (1), and written too (2). Writing
 * back the byte read changes nothing. */
static int access(DWORD at)
{
    BYTE value;
    if (!try_read(at, &value)) return 0;
    return try_write(at, value) ? 2 : 1;
}

static void map(void)
{
    DWORD page;
    for (page = 0; page < 0x400; page++) {
        if (page % 64 == 0) fprintf(out, "%08lX ", page * PAGE);
        fputc(".rw"[access(page * PAGE)], out);
        if (page % 64 == 63) fputc('\n', out);
    }
}

/* What the page holds, each byte read as `try_read` reads it. */
static const char *holds(DWORD page)
{
    DWORD at = page * PAGE, i;
    int zeros = 1, below = page >= 0x100 && page < 0x110;
    BYTE here, there;
    for (i = 0; i < PAGE; i++) {
        if (!try_read(at + i, &here)) return "a byte that faults";
        if (here) zeros = 0;
        /* The page a megabyte below, if a program may read it: with the
         * A20 line off the two are one. */
        if (below && (!try_read(at + i - 0x100000, &there) || there != here)) below = 0;
    }
    return zeros ? "zeros" : below ? "as 1 MB below" : "data";
}

static void entries(void)
{
    DWORD page, entry = 0;
    int tables = 0, ok;
    /* The entry of the first page, then of all that can be read. */
    if (try_read_n(TABLES + 0x100 * 4, 4, &entry)) tables = 1;
    fprintf(out, "page tables at FF800000: %s\n",
            tables ? "ring 3 reads them" : "ring 3 can't read them");
    for (page = 0xF0; page < 0x400; page++) {
        ok = access(page * PAGE);
        if (tables && !try_read_n(TABLES + page * 4, 4, &entry)) entry = 0;
        if (!ok && !(tables && entry & 1)) continue;
        fprintf(out, "%08lX %c", page * PAGE, ".rw"[ok]);
        if (tables) {
            fprintf(out, " physical %08lX flags %03lX", entry & 0xFFFFF000,
                    entry & 0xFFF);
        }
        fprintf(out, " %s\n", ok ? holds(page) : "");
    }
}

static void across(void)
{
    static const struct { DWORD at; int size; } reads[] = {
        {0xFFFFC, 4}, {0xFFFFD, 4}, {0xFFFFE, 4}, {0xFFFFF, 4},
        {0xFFFFF, 2}, {0xFFFFF, 1}, {0x100000, 1}, {0x100000, 4},
    };
    int i, k;
    for (i = 0; i < sizeof reads / sizeof reads[0]; i++) {
        DWORD value = 0, sum = 0;
        BYTE b;
        int bytes = 1, writes = 0;
        if (!try_read_n(reads[i].at, reads[i].size, &value)) {
            fprintf(out, "%08lX size %d: read faults\n", reads[i].at, reads[i].size);
            continue;
        }
        for (k = 0; k < reads[i].size; k++) {
            if (try_read(reads[i].at + k, &b)) sum |= (DWORD)b << 8 * k;
            else bytes = 0;
        }
        if (reads[i].size == 4) writes = try_write4(reads[i].at, value);
        fprintf(out, "%08lX size %d: reads, %s its bytes%s\n", reads[i].at,
                reads[i].size, bytes && sum == value ? "equals" : "isn't",
                reads[i].size != 4 ? "" : writes ? ", writes" : ", write faults");
    }
}

/* Whether a byte written at `a` is at `b` too, on five of their pages. */
static void same_memory(DWORD a, DWORD b, DWORD step)
{
    int i, same = 0, other = 0, faults = 0;
    for (i = 0; i < 5; i++) {
        DWORD off = 0xFE0 + i * step;
        BYTE was, there, now;
        if (!try_read(a + off, &was) || !try_read(b + off, &there)) {
            faults++;
            continue;
        }
        if (!try_write(a + off, (BYTE)~there) || !try_read(b + off, &now)) {
            faults++;
            continue;
        }
        try_write(a + off, was);
        if (now == (BYTE)~there) same++;
        else other++;
    }
    fprintf(out, "a write at %08lX shows at %08lX: on %d pages of 5, not on %d, %d fault\n",
            a, b, same, other, faults);
}

static void query(DWORD at)
{
    MEMORY_BASIC_INFORMATION m;
    memset(&m, 0, sizeof m);
    VirtualQuery((void *)at, &m, sizeof m);
    fprintf(out, "%08lX: VirtualQuery state %08lX protect %08lX type %08lX base %08lX size %08lX "
            "allocation %08lX %08lX, "
            "IsBadReadPtr %d IsBadWritePtr %d\n",
            at, m.State, m.Protect, m.Type, (DWORD)m.BaseAddress, m.RegionSize,
            (DWORD)m.AllocationBase, m.AllocationProtect, IsBadReadPtr((void *)at, 4), IsBadWritePtr((void *)at, 4));
}

static void alloc(DWORD at)
{
    static const DWORD kinds[] = {MEM_RESERVE, MEM_COMMIT, MEM_RESERVE | MEM_COMMIT};
    int i;
    for (i = 0; i < 3; i++) {
        void *p;
        SetLastError(0);
        p = VirtualAlloc((void *)at, 0x1000, kinds[i], PAGE_READWRITE);
        fprintf(out, "VirtualAlloc %08lX type %04lX: %08lX, error %lu\n", at, kinds[i],
                (DWORD)p, p ? 0 : GetLastError());
        if (p) VirtualFree(p, 0, MEM_RELEASE);
    }
}

/* Start `cmd` and wait for it, with the log closed meanwhile. */
static void run(char *cmd)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    fclose(out); /* The other program adds its lines. */
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, 60000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        out = fopen("lowmap.txt", "a");
    } else {
        DWORD error = GetLastError();
        out = fopen("lowmap.txt", "a");
        fprintf(out, "CreateProcess fails, error %lu\n", error);
    }
}

static void shared(const char *self)
{
    BYTE before, now;
    char cmd[MAX_PATH + 16];
    if (!try_read((DWORD)MARK, &before) || !try_write((DWORD)MARK, 0xA5)) {
        fprintf(out, "0010FFE0 isn't there for the program\n");
        return;
    }
    fprintf(out, "this process writes A5 at 0010FFE0\n");
    sprintf(cmd, "\"%s\" child", self);
    run(cmd);
    now = *MARK;
    fprintf(out, "after the second process, this one reads %02X\n", now);
    *MARK = 0x5A;
    fprintf(out, "this process writes 5A there\n");
    strcpy(cmd, "hmados.com");
    run(cmd);
    now = *MARK;
    fprintf(out, "after the DOS program, this one reads %02X\n", now);
    *MARK = before;
}

int main(int argc, char **argv)
{
    OSVERSIONINFOA v;
    static const DWORD queries[] = {0x0, 0x10000, 0xB0000, 0xF0000, 0x100000, 0x10F000, 0x110000,
                                    0x120000, 0x124000, 0x125000, 0x190000,
                                    0x1A0000, 0x1BF000, 0x1C0000, 0x1C1000,
                                    0x30000000, 0x9F000000};
    static const DWORD allocs[] = {0x10000, 0xB0000, 0x100000, 0x110000, 0x120000, 0x130000,
                                   0x1A0000, 0x1D0000, 0x300000,
                                   0x3F0000, 0x400000, 0x30000000};
    int i;

    SetUnhandledExceptionFilter(filter);
    if (argc > 1) {
        BYTE seen;
        out = fopen("lowmap.txt", "a");
        if (try_read((DWORD)MARK, &seen) && try_write((DWORD)MARK, 0x3C)) {
            fprintf(out, "the second process reads %02X and writes 3C\n", seen);
        } else {
            fprintf(out, "0010FFE0 isn't there for the second process\n");
        }
        fclose(out);
        return 0;
    }
    out = fopen("lowmap.txt", "w");
    if (!out) return 1;
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    fprintf(out, "Windows %lu.%lu.%lu %s\n", v.dwMajorVersion, v.dwMinorVersion,
            v.dwBuildNumber & 0xFFFF, v.szCSDVersion);
    map();
    entries();
    fprintf(out, "the map again\n");
    map();
    across();
    same_memory(0x100000, 0x110000, 0x3000);
    same_memory(0x0A0000, 0x1A0000, 0x7000);
    same_memory(0x0B0000, 0x1B0000, 0x3000);
    same_memory(0x00A000, 0x10A000, 0x1000);
    for (i = 0; i < sizeof queries / sizeof queries[0]; i++) query(queries[i]);
    for (i = 0; i < sizeof allocs / sizeof allocs[0]; i++) alloc(allocs[i]);
    shared(argv[0]);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
