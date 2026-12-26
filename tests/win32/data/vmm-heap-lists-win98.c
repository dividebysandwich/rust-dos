/* PRB0.EXE: runs prb0.asm's calls at level 0 and prints what they
   wrote, with this process's ID and that ID XORed with the handle
   VWIN32's service 0Dh gave. Run it twice: the second run shows whether
   that XOR stays the same. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static DWORD out[4096];
extern DWORD RunRing0(DWORD *buffer);

int main(void)
{
    DWORD got, i, pid = GetCurrentProcessId(), tid = GetCurrentThreadId();
    FILE *log = fopen("PRB0.TXT", "a");

    if (!log)
        return 1;
    fprintf(log, "run: pid %08lX tid %08lX\n", pid, tid);
    fflush(log);
    got = RunRing0(out);
    fprintf(log, "bytes %lu\n", got);
    for (i = 0; i < got / 4;) {
        char t[5];
        int n = 3, k;
        /* The tags are MASM character constants: the last character
           is first in memory. */
        t[0] = (char)(out[i] >> 24);
        t[1] = (char)(out[i] >> 16);
        t[2] = (char)(out[i] >> 8);
        t[3] = (char)out[i];
        t[4] = 0;
        if (!strcmp(t, "END "))
            break;
        if (!strcmp(t, "LCD ") || !strcmp(t, "LAD ") || !strcmp(t, "LND "))
            n = 4;
        fprintf(log, "%s", t);
        for (k = 1; k <= n && i + k < got / 4; k++)
            fprintf(log, " %08lX", out[i + k]);
        if (!strcmp(t, "PH1 "))
            fprintf(log, "  (pid xor: %08lX)", pid ^ out[i + 1]);
        fprintf(log, "\n");
        i += n + 1;
    }
    fclose(log);
    return 0;
}
