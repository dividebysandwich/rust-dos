/* The file handles a 16-bit Windows task starts with, and what
 * SetHandleCount does, on Windows 98 (issues 2554 and the MOHAWK.WIN
 * open). Writes its results to HNDPRB.TXT, in its own folder.
 *
 * 1. Its own PDB (GetCurrentPDB): the 20 bytes of the handle table at
 *    18h, the parent PSP at 16h, the table's size at 32h and its far
 *    pointer at 34h.
 * 2. It opens its own EXE with INT 21h AH=3Dh (_dos_open, read only)
 *    until an open fails or 300 are open: the count, the first and last
 *    handle, and the error. Then it closes them all.
 * 3. SetHandleCount(10), (30), (10), (300): each return, and the PDB's
 *    size and pointer after it. After (30) and after (300) it counts
 *    opens again as in 2.
 *
 * The results are kept in memory while files are open, and written
 * only when none of the probe's own are, so the log can't take a handle
 * that the counts need. It looks for no particular result.
 */
#include <windows.h>
#include <dos.h>
#include <fcntl.h>

#define MAX_OPEN 300
#define LINES 40

static char exe_name[260];
static char log_name[260];
static char lines[LINES][200];
static int line_count;
static int handles[MAX_OPEN];

static char *next_line(void)
{
    if (line_count < LINES)
        return lines[line_count++];
    return lines[LINES - 1];
}

static void pdb_line(const char *label)
{
    UINT pdb = GetCurrentPDB();
    BYTE FAR *p = (BYTE FAR *)MAKELP(pdb, 0);
    char *t = next_line();
    int i;

    wsprintf(t, "%s: PDB %04X parent %04X size %u table %04X:%04X jft",
             (LPSTR)label, pdb, *(WORD FAR *)(p + 0x16),
             *(WORD FAR *)(p + 0x32), *(WORD FAR *)(p + 0x36),
             *(WORD FAR *)(p + 0x34));
    for (i = 0; i < 20; i++)
        wsprintf(t + lstrlen(t), " %02X", p[0x18 + i]);
}

static void count_opens(const char *label)
{
    char *t = next_line();
    unsigned error = 0;
    int n = 0;
    int i;

    while (n < MAX_OPEN) {
        error = _dos_open(exe_name, O_RDONLY, &handles[n]);
        if (error != 0)
            break;
        n++;
    }
    wsprintf(t, "%s: %d opens, first handle %d, last %d, then error %u",
             (LPSTR)label, n, n > 0 ? handles[0] : -1,
             n > 0 ? handles[n - 1] : -1, error);
    for (i = 0; i < n; i++)
        _dos_close(handles[i]);
}

static void set_count(UINT asked)
{
    UINT got = SetHandleCount(asked);
    char label[40];

    wsprintf(next_line(), "SetHandleCount(%u) = %u", asked, got);
    wsprintf(label, "after SetHandleCount(%u)", asked);
    pdb_line(label);
}

static void write_log(void)
{
    HFILE file = _lcreat(log_name, 0);
    int i;

    if (file == HFILE_ERROR) {
        MessageBox(NULL, "HNDPRB.TXT can't be made.", "HNDPRB", MB_OK);
        return;
    }
    for (i = 0; i < line_count; i++) {
        _lwrite(file, lines[i], lstrlen(lines[i]));
        _lwrite(file, "\r\n", 2);
    }
    _lclose(file);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    DWORD version;
    int end;

    (void)previous;
    (void)command;
    (void)show;
    GetModuleFileName(instance, exe_name, sizeof(exe_name));
    lstrcpy(log_name, exe_name);
    end = lstrlen(log_name);
    while (end > 0 && log_name[end - 1] != '\\')
        end--;
    lstrcpy(log_name + end, "HNDPRB.TXT");

    version = GetVersion();
    wsprintf(next_line(), "== start, GetVersion %04X%04X, exe %s",
             HIWORD(version), LOWORD(version), (LPSTR)exe_name);
    pdb_line("at start");
    count_opens("default");
    pdb_line("after the count");
    set_count(10);
    set_count(30);
    count_opens("after SetHandleCount(30)");
    set_count(10);
    set_count(300);
    count_opens("after SetHandleCount(300)");
    lstrcpy(next_line(), "== end");
    write_log();
    MessageBox(NULL, "Done.", "HNDPRB", MB_OK);
    return 0;
}
