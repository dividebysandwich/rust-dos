/* What GlobalMemoryStatus reports, and how much a program can commit. */
#include <windows.h>
#include <stdio.h>

#define CHUNK 0x400000 /* 4 MB */
#define MOST 480       /* of them, short of the 2 GB arena */

static FILE *out;

static void report(const char *when)
{
    MEMORYSTATUS m;
    memset(&m, 0, sizeof m);
    m.dwLength = sizeof m;
    GlobalMemoryStatus(&m);
    fprintf(out, "%s: load %lu, phys %lu of %lu KB, page file %lu of %lu KB, virtual %lu of %lu KB\n",
            when, m.dwMemoryLoad, m.dwAvailPhys / 1024, m.dwTotalPhys / 1024,
            m.dwAvailPageFile / 1024, m.dwTotalPageFile / 1024,
            m.dwAvailVirtual / 1024, m.dwTotalVirtual / 1024);
    fflush(out);
}

static void disk(const char *when)
{
    DWORD s = 0, b = 0, f = 0, t = 0;
    GetDiskFreeSpaceA("C:\\", &s, &b, &f, &t);
    fprintf(out, "%s: C: has %lu KB free of %lu KB\n", when, s * b / 1024 * f, s * b / 1024 * t);
    fflush(out);
}

int main(void)
{
    static char *at[MOST];
    char when[40];
    int n, i;
    DWORD k, error;

    out = fopen("C:\\PRB\\PRB.TXT", "w");
    if (!out)
        return 1;
    fprintf(out, "version %08lX\n", GetVersion());
    disk("start");
    report("start");
    for (n = 0; n < MOST; n++) {
        SetLastError(0);
        at[n] = VirtualAlloc(NULL, CHUNK, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        if (!at[n])
            break;
        if (n + 1 == 4 || n + 1 == 16 || (n + 1) % 64 == 0) {
            sprintf(when, "%d MB committed", (n + 1) * 4);
            report(when);
        }
    }
    error = GetLastError();
    fprintf(out, "committed %d MB, then error %lu\n", n * 4, n < MOST ? error : 0);
    report("all committed");
    disk("all committed");
    /* Touch 24 MB of it: more than the smallest machine's RAM. */
    for (i = 0; i < n && i < 6; i++)
        for (k = 0; k < CHUNK; k += 4096)
            at[i][k] = (char)(k >> 12) | 1;
    report("24 MB touched");
    disk("24 MB touched");
    for (i = 0; i < n; i++)
        VirtualFree(at[i], 0, MEM_RELEASE);
    report("all released");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
