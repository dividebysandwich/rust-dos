/* thhook.c: KERNEL's THHOOK variable on Windows 98 and the selector
 * table it points to, which Macromedia Director 5's 16-bit projector
 * walks to count the selectors in use. Writes THHOOK's fields, the
 * table's used entries (those that aren't 0) before and after the
 * program takes 100 blocks of 16 KB and after it frees them, and the
 * entries of its own data segment and of one block, with the 16 bytes
 * they point to in the global heap's segment. The results go to
 * C:\PRB\THHOOK.TXT.
 * Build: wcl -bt=windows -l=windows -zW thhook.c */
#include <windows.h>
#include <string.h>

DWORD FAR PASCAL GetSelectorBase(UINT);
UINT FAR PASCAL SetSelectorBase(UINT, DWORD);
UINT FAR PASCAL SetSelectorLimit(UINT, DWORD);

static char line[200];
static HFILE out;
static WORD FAR *hook;
static UINT table;

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

/* The table's entries that aren't 0, through the selector `table`. */
static WORD used(void)
{
    DWORD FAR *t = (DWORD FAR *)MAKELP(table, 0);
    WORD n = 0, i;

    for (i = 0; i < hook[0x16 / 2] / 4; i++)
        if (t[i] != 0)
            n++;
    return n;
}

/* The table's entry for `sel` and the 16 bytes it points to. */
static void entry(const char *what, UINT sel)
{
    DWORD FAR *t = (DWORD FAR *)MAKELP(table, 0);
    DWORD e = t[sel >> 3];
    BYTE FAR *heap = (BYTE FAR *)MAKELP(hook[1], 0);
    int i;

    wsprintf(line, "%s sel=%04X entry=%08lX arena", (LPSTR)what, sel, e);
    put(line);
    if (e != 0 && e < 0x10000L - 16)
        for (i = 0; i < 16; i++) {
            wsprintf(line, " %02X", heap[(WORD)e + i]);
            put(line);
        }
    put("\r\n");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HGLOBAL h[100];
    int i;
    UINT ds;

    out = OpenFile("C:\\PRB\\THHOOK.TXT", &of, OF_CREATE | OF_WRITE);
    hook = (WORD FAR *)GetProcAddress(GetModuleHandle("KERNEL"), "THHOOK");
    wsprintf(line, "THHOOK=%08lX\r\n", (DWORD)hook);
    put(line);
    if (hook == NULL) {
        put("done\r\n");
        _lclose(out);
        return 0;
    }
    put("words");
    for (i = 0; i < 14; i++) {
        wsprintf(line, " %04X", hook[i]);
        put(line);
    }
    put("\r\n");
    wsprintf(line, "hGlobalHeap=%04X pGlobalHeap=%04X base=%08lX\r\n", hook[0],
             hook[1], GetSelectorBase(hook[1]));
    put(line);
    wsprintf(line, "SelTableLen=%04X SelTableStart=%08lX\r\n", hook[0x16 / 2],
             *(DWORD FAR *)&hook[0x18 / 2]);
    put(line);
    ds = HIWORD((DWORD)(LPVOID)&line);
    table = AllocSelector(ds);
    SetSelectorBase(table, GetSelectorBase(hook[1]) + *(DWORD FAR *)&hook[0x18 / 2]);
    SetSelectorLimit(table, hook[0x16 / 2] - 1);
    wsprintf(line, "used start=%u\r\n", used());
    put(line);
    entry("ds", ds);
    for (i = 0; i < 100; i++)
        h[i] = GlobalAlloc(GMEM_MOVEABLE, 16384);
    wsprintf(line, "used after 100 blocks=%u\r\n", used());
    put(line);
    entry("block", (UINT)h[0] | 7);
    for (i = 0; i < 100; i++)
        GlobalFree(h[i]);
    wsprintf(line, "used after freeing=%u\r\n", used());
    put(line);
    FreeSelector(table);
    put("done\r\n");
    _lclose(out);
    return 0;
}
