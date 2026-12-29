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
 *   memory at 001A0000 and 001B0000 and the other way round, one at
 *   0000A000 at 0010A000, and one of the pages from 00120000 and 001A0000
 *   on in the next page or in the other block. Each is read back at its own
 *   address first ("doesn't stay" if it isn't there), and put back at once;
 * - a byte at 0010FFE0, near the end of the high memory area: whether a
 *   second process and a DOS program (HMADOS.COM, which reads FFFF:FFF0)
 *   find what this one wrote, and whether this one finds what they wrote.
 *   The byte is put back. The same for a byte at 00124FE0 and 001A0FE0
 *   and a second process;
 * - VirtualQuery and IsBadReadPtr of some addresses, and of free ones
 *   around a block that was just reserved. Each is asked twice, with the
 *   structure filled with CC and with 33 before: a field that differs is
 *   one that Windows left alone, and is written as "left";
 * - whether VirtualAlloc reserves or commits memory, asked for by address:
 *   free, taken, in a view, and across the end of a block or an arena;
 * - the lines of C:\CONFIG.SYS, first.
 *
 * The log is lowmap.txt in the current folder; its last line is "done".
 * README.md says how it is built and run. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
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

/* Whether a byte written at `a` is at `b` too, on five of their pages, or
 * five times on one pair of pages where `step` is 0. */
static void same_memory(DWORD a, DWORD b, DWORD step)
{
    int i, same = 0, other = 0, faults = 0, lost = 0;
    for (i = 0; i < 5; i++) {
        DWORD off = 0xFE0 + i * step;
        BYTE was, there, now, own;
        if (!try_read(a + off, &was) || !try_read(b + off, &there)) {
            faults++;
            continue;
        }
        if (!try_write(a + off, (BYTE)~there) || !try_read(a + off, &own)
            || !try_read(b + off, &now)) {
            faults++;
            continue;
        }
        try_write(a + off, was);
        if (own != (BYTE)~there) lost++;
        else if (now == (BYTE)~there) same++;
        else other++;
    }
    fprintf(out, "a write at %08lX shows at %08lX: on %d pages of 5, not on %d, "
            "%d fault, on %d it doesn't stay\n",
            a, b, same, other, faults, lost);
}

static void query(DWORD at)
{
    static const char *const names[] = {"base", "allocation", "allocation protect", "size",
                                        "state", "protect", "type"};
    DWORD a[7], b[7];
    DWORD sizes[2];
    int i;
    memset(a, 0xCC, sizeof a);
    memset(b, 0x33, sizeof b);
    sizes[0] = VirtualQuery((void *)at, (MEMORY_BASIC_INFORMATION *)a, sizeof a);
    sizes[1] = VirtualQuery((void *)at, (MEMORY_BASIC_INFORMATION *)b, sizeof b);
    fprintf(out, "%08lX: VirtualQuery %lu %lu", at, sizes[0], sizes[1]);
    for (i = 0; i < 7; i++) {
        if (a[i] == 0xCCCCCCCC && b[i] == 0x33333333) fprintf(out, ", %s left", names[i]);
        else if (a[i] == b[i]) fprintf(out, ", %s %08lX", names[i], a[i]);
        else fprintf(out, ", %s %08lX then %08lX", names[i], a[i], b[i]);
    }
    fprintf(out, "; IsBadReadPtr %d IsBadWritePtr %d\n", IsBadReadPtr((void *)at, 4),
            IsBadWritePtr((void *)at, 4));
}

/* VirtualAlloc of `size` bytes at `at`, reserved, committed and both. */
static void alloc(DWORD at, DWORD size)
{
    static const DWORD kinds[] = {MEM_RESERVE, MEM_COMMIT, MEM_RESERVE | MEM_COMMIT};
    int i;
    for (i = 0; i < 3; i++) {
        void *p;
        SetLastError(0);
        p = VirtualAlloc((void *)at, size, kinds[i], PAGE_READWRITE);
        fprintf(out, "VirtualAlloc %08lX size %lX type %04lX: %08lX, error %lu\n", at, size,
                kinds[i], (DWORD)p, p ? 0 : GetLastError());
        if (p && kinds[i] != MEM_COMMIT) VirtualFree(p, 0, MEM_RELEASE);
    }
}

/* Free memory around a block of 128 KB at 30000000, and what VirtualAlloc
 * says of ranges that touch it, a view, and the ends of the arenas. */
static void blocks(void)
{
    static const DWORD around[] = {0x20000000, 0x2FFF0000, 0x30000000, 0x30010000, 0x30020000,
                                   0x30021000, 0x40000000, 0x7FFF0000};
    static const DWORD far_away[] = {0x80000000, 0x9F000000, 0xBE000000, 0xBFFF0000, 0xC0000000,
                                     0xD0000000, 0xFFFF0000};
    HANDLE file;
    BYTE *view;
    void *p = VirtualAlloc((void *)0x30000000, 0x20000, MEM_RESERVE, PAGE_READWRITE);
    void *q;
    int i;
    fprintf(out, "reserved %08lX size 20000\n", (DWORD)p);
    for (i = 0; i < sizeof around / sizeof around[0]; i++) query(around[i]);
    alloc(0x30010000, 0x1000);
    alloc(0x30010000, 0x20000);
    alloc(0x2FFF0000, 0x20000);
    q = VirtualAlloc((void *)0x30040000, 0x10000, MEM_RESERVE, PAGE_READWRITE);
    fprintf(out, "reserved %08lX size 10000 too\n", (DWORD)q);
    query(0x30020000);
    query(0x30030000);
    query(0x30050000);
    if (q) VirtualFree(q, 0, MEM_RELEASE);
    if (p) VirtualFree(p, 0, MEM_RELEASE);
    fprintf(out, "both released\n");
    query(0x30020000);
    p = VirtualAlloc((void *)0x30000000, 0x1000, MEM_RESERVE, PAGE_READWRITE);
    fprintf(out, "reserved %08lX size 1000\n", (DWORD)p);
    query(0x30000000);
    query(0x30001000);
    query(0x30010000);
    if (p) VirtualFree(p, 0, MEM_RELEASE);
    file = CreateFileMappingA((HANDLE)0xFFFFFFFF, NULL, PAGE_READWRITE, 0, 0x10000, NULL);
    view = (BYTE *)MapViewOfFile(file, FILE_MAP_WRITE, 0, 0, 0);
    fprintf(out, "a view of 10000 bytes: %s\n", view ? "mapped" : "fails");
    if (view) {
        /* Where it is differs from run to run: say it relative to it. */
        static const DWORD kinds[] = {MEM_RESERVE, MEM_COMMIT, MEM_RESERVE | MEM_COMMIT};
        for (i = 0; i < 3; i++) {
            SetLastError(0);
            q = VirtualAlloc(view, 0x1000, kinds[i], PAGE_READWRITE);
            fprintf(out, "VirtualAlloc of the view type %04lX: %s, error %lu\n", kinds[i],
                    !q ? "0" : q == view ? "the view" : "elsewhere", q ? 0 : GetLastError());
        }
        UnmapViewOfFile(view);
    }
    if (file) CloseHandle(file);
    for (i = 0; i < sizeof far_away / sizeof far_away[0]; i++) {
        query(far_away[i]);
        alloc(far_away[i], 0x1000);
    }
    alloc(0x1000, 0x1000);
    alloc(0x8000, 0x1000);
    alloc(0x3F0000, 0x20000);
    alloc(0x7FFF0000, 0x20000);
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

/* Whether a byte this process writes in one of the pages after the high
 * memory area is there for a second process, and the other way round. */
static void shared_system(const char *self, DWORD at)
{
    BYTE was, now;
    char cmd[MAX_PATH + 32];
    if (!try_read(at, &was) || !try_write(at, (BYTE)(was ^ 0xFF))) {
        fprintf(out, "%08lX isn't there for the program\n", at);
        return;
    }
    sprintf(cmd, "\"%s\" at %lX %X", self, at, was);
    run(cmd);
    if (!try_read(at, &now)) fprintf(out, "%08lX faults now\n", at);
    else fprintf(out, "after it, this one finds %s at %08lX\n",
                 now == (BYTE)(was ^ 0x0F) ? "what the second wrote"
                 : now == (BYTE)(was ^ 0xFF) ? "what it wrote itself" : "something else", at);
    try_write(at, was);
}

static void config(void)
{
    char line[256];
    FILE *f = fopen("C:\\CONFIG.SYS", "r");
    if (!f) {
        fprintf(out, "no C:\\CONFIG.SYS\n");
        return;
    }
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\r\n")] = 0;
        fprintf(out, "CONFIG.SYS: %s\n", line);
    }
    fclose(f);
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
        if (argc > 3) {
            DWORD at = strtoul(argv[2], NULL, 16);
            BYTE was = (BYTE)strtoul(argv[3], NULL, 16);
            if (try_read(at, &seen) && try_write(at, (BYTE)(was ^ 0x0F))) {
                fprintf(out, "the second process finds %s at %08lX\n",
                        seen == (BYTE)(was ^ 0xFF) ? "what the first wrote"
                        : seen == was ? "what was there before" : "something else", at);
            } else {
                fprintf(out, "%08lX isn't there for the second process\n", at);
            }
            fclose(out);
            return 0;
        }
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
    config();
    map();
    entries();
    fprintf(out, "the map again\n");
    map();
    across();
    same_memory(0x100000, 0x110000, 0x3000);
    same_memory(0x0A0000, 0x1A0000, 0x7000);
    same_memory(0x1A0000, 0x0A0000, 0x7000);
    same_memory(0x0B0000, 0x1B0000, 0x3000);
    same_memory(0x1B0000, 0x0B0000, 0x3000);
    same_memory(0x120000, 0x121000, 0x0000);
    same_memory(0x120000, 0x1A0000, 0x1000);
    same_memory(0x1A0000, 0x1A1000, 0x6000);
    same_memory(0x1A0000, 0x1B0000, 0x3000);
    same_memory(0x00A000, 0x10A000, 0x1000);
    for (i = 0; i < sizeof queries / sizeof queries[0]; i++) query(queries[i]);
    for (i = 0; i < sizeof allocs / sizeof allocs[0]; i++) alloc(allocs[i], 0x1000);
    blocks();
    shared(argv[0]);
    shared_system(argv[0], 0x124FE0);
    shared_system(argv[0], 0x1A0FE0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
