/* mem.c: what a Win16 program learns about memory on Windows 98:
 * TOOLHELP's MemManInfo, KERNEL's GetFreeSpace and GlobalCompact, and
 * DPMI's free memory information (INT 31h AX=0500h) and page size
 * (AX=0604h). Each is written before and after the program takes a
 * moveable block of 4 MB, and again after it frees it. Then whether
 * GlobalAlloc and GlobalReAlloc give blocks of sizes about
 * GlobalCompact(0)'s, and their GlobalSize. The results go to
 * C:\PRB\MEM.TXT.
 * Build: wcl -bt=windows -l=windows -zW mem.c toolhelp.lib */
#include <windows.h>
#include <toolhelp.h>
#include <dos.h>
#include <string.h>

static char line[200];
static HFILE out;
static DWORD info[12];

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

static void report(const char *when)
{
    MEMMANINFO m;
    union REGS r;
    struct SREGS s;
    DWORD FAR *p = info;
    BOOL ok;
    int i;

    wsprintf(line, "[%s]\r\n", (LPSTR)when);
    put(line);
    _fmemset(&m, 0, sizeof m);
    m.dwSize = sizeof m;
    ok = MemManInfo(&m);
    wsprintf(line, "MemManInfo=%d dwSize=%lu\r\n", ok, m.dwSize);
    put(line);
    wsprintf(line, "LargestFreeBlock=%lu MaxPagesAvailable=%lu MaxPagesLockable=%lu\r\n",
             m.dwLargestFreeBlock, m.dwMaxPagesAvailable, m.dwMaxPagesLockable);
    put(line);
    wsprintf(line, "TotalLinearSpace=%lu TotalUnlockedPages=%lu FreePages=%lu\r\n",
             m.dwTotalLinearSpace, m.dwTotalUnlockedPages, m.dwFreePages);
    put(line);
    wsprintf(line, "TotalPages=%lu FreeLinearSpace=%lu SwapFilePages=%lu PageSize=%u\r\n",
             m.dwTotalPages, m.dwFreeLinearSpace, m.dwSwapFilePages, m.wPageSize);
    put(line);
    wsprintf(line, "GetFreeSpace=%lu GlobalCompact0=%lu\r\n", GetFreeSpace(0),
             GlobalCompact(0));
    put(line);
    _fmemset(info, 0xFF, sizeof info);
    segread(&s);
    r.x.ax = 0x0500;
    r.x.di = FP_OFF(p);
    s.es = FP_SEG(p);
    int86x(0x31, &r, &r, &s);
    put("DPMI0500");
    for (i = 0; i < 12; i++) {
        wsprintf(line, " %lu", info[i]);
        put(line);
    }
    put("\r\n");
    r.x.ax = 0x0604;
    int86x(0x31, &r, &r, &s);
    wsprintf(line, "DPMI0604 cf=%d bx=%u cx=%u\r\n", r.x.cflag, r.x.bx, r.x.cx);
    put(line);
}

/* GlobalAlloc(GMEM_MOVEABLE, size): the handle and GlobalSize, then
 * frees the block. */
static void big(DWORD size)
{
    HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, size);

    wsprintf(line, "GlobalAlloc %lX=%s size=%lX\r\n", size,
             (LPSTR)(h ? "ok" : "0"), h ? GlobalSize(h) : 0L);
    put(line);
    if (h)
        GlobalFree(h);
}

/* GlobalReAlloc of a moveable block of 16 bytes to `size`: whether it
 * gave the block and GlobalSize, then frees it. */
static void grow(DWORD size)
{
    HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, 16);
    HGLOBAL r = GlobalReAlloc(h, size, GMEM_MOVEABLE);

    wsprintf(line, "GlobalReAlloc %lX=%s size=%lX\r\n", size,
             (LPSTR)(r ? "ok" : "0"), r ? GlobalSize(r) : 0L);
    put(line);
    GlobalFree(r ? r : h);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HGLOBAL h;

    out = OpenFile("C:\\PRB\\MEM.TXT", &of, OF_CREATE | OF_WRITE);
    wsprintf(line, "WinFlags=%lX Version=%lX\r\n", GetWinFlags(), GetVersion());
    put(line);
    report("start");
    h = GlobalAlloc(GMEM_MOVEABLE, 4L * 1024 * 1024);
    GlobalLock(h);
    wsprintf(line, "GlobalAlloc 4 MB=%u\r\n", h);
    put(line);
    report("4 MB taken");
    GlobalUnlock(h);
    GlobalFree(h);
    report("freed");
    /* The largest block GlobalAlloc gives, against GlobalCompact(0). */
    big(GlobalCompact(0));
    big(0xFF0000L);
    big(0xFF0001L);
    big(0xFEFFE0L);
    big(0xFEFFE1L);
    big(0xFEFFFFL);
    grow(0xFF0000L);
    grow(0xFF0001L);
    grow(0xFEFFE1L);
    put("done\r\n");
    _lclose(out);
    return 0;
}
