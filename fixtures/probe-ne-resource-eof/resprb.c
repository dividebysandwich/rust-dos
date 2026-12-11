/* How 16-bit Windows reads a resource whose length in the NE resource
 * table, in alignment units, runs past the end of the file (#3889:
 * Mordor's UNWIP.EXE). The program has one RCDATA resource, 1000
 * bytes, last in the file. build.sh makes three copies: RESFULL.EXE as
 * linked, RESLONG.EXE with a table length 58 bytes past the end of the
 * file, and RESCUT.EXE cut 100 bytes into the data.
 *
 * Each copy logs to RESPRB.TXT, in its own folder, for resource 1:
 * FindResource, SizeofResource, LoadResource, GlobalSize of the block,
 * LockResource, the sum of the first 1000 bytes and the byte at 999,
 * then AccessResource and what _lread of SizeofResource bytes returns.
 * Then RESFULL.EXE starts RESLONG.EXE, which starts RESCUT.EXE, which
 * writes "done".
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static char path[260];
static char log_name[260];
static char buf[8192];

static void out(const char *text)
{
    FILE *f = fopen(log_name, "a");
    if (f) {
        fputs(text, f);
        fclose(f);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char line[300];
    HRSRC r;
    HGLOBAL h = 0;
    DWORD size = 0;
    char *slash;
    char next[260];
    char *p;
    (void)prev;
    (void)show;
    (void)cmd;

    GetModuleFileName(inst, path, sizeof(path));
    strcpy(log_name, path);
    slash = strrchr(log_name, '\\');
    strcpy(slash ? slash + 1 : log_name, "RESPRB.TXT");
    sprintf(line, "%s:\r\n", slash ? strrchr(path, '\\') + 1 : path);
    out(line);

    r = FindResource(inst, MAKEINTRESOURCE(1), RT_RCDATA);
    sprintf(line, "  FindResource: %s\r\n", r ? "found" : "0");
    out(line);
    if (r) {
        size = SizeofResource(inst, r);
        sprintf(line, "  SizeofResource: %lu\r\n", size);
        out(line);
        h = LoadResource(inst, r);
        sprintf(line, "  LoadResource: %s, GlobalSize %lu\r\n", h ? "a block" : "0",
                h ? GlobalSize(h) : 0UL);
        out(line);
        if (h) {
            unsigned char FAR *d = (unsigned char FAR *)LockResource(h);
            if (d) {
                unsigned long sum = 0;
                int i;
                for (i = 0; i < 1000; i++)
                    sum += d[i];
                sprintf(line, "  LockResource: sum of 1000 bytes %lu, byte 999 %u\r\n", sum,
                        d[999]);
            } else {
                sprintf(line, "  LockResource: NULL\r\n");
            }
            out(line);
            GlobalUnlock(h);
            FreeResource(h);
        }
        {
            int f = AccessResource(inst, r);
            sprintf(line, "  AccessResource: %s\r\n", f == -1 ? "-1" : "a handle");
            out(line);
            if (f != -1) {
                UINT got = _lread(f, buf, (UINT)(size < sizeof(buf) ? size : sizeof(buf)));
                sprintf(line, "  _lread of %lu: %d\r\n", size, (int)got);
                out(line);
                _lclose(f);
            }
        }
    }

    /* The next copy, by this one's name: the command line may not get
     * through the guest's start-up. */
    strcpy(next, path);
    slash = strrchr(next, '\\');
    p = slash ? slash + 1 : next;
    if (lstrcmpi(p, "RESFULL.EXE") == 0) {
        strcpy(p, "RESLONG.EXE");
        WinExec(next, SW_SHOW);
    } else if (lstrcmpi(p, "RESLONG.EXE") == 0) {
        strcpy(p, "RESCUT.EXE");
        WinExec(next, SW_SHOW);
    } else {
        out("done\r\n");
    }
    return 0;
}
