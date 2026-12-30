/* Where GlobalAlloc puts large moveable blocks: address, and its offset
   in 64 KB, after different numbers of small blocks. Log: C:\PRB\GABLOCK.TXT */
#include <windows.h>
#include <stdio.h>
static FILE *f;
static void one(const char *what, UINT flags, DWORD size) {
    HGLOBAL h = GlobalAlloc(flags, size);
    BYTE *p = GlobalLock(h);
    MEMORY_BASIC_INFORMATION m;
    memset(&m, 0, sizeof m);
    VirtualQuery(p, &m, sizeof m);
    fprintf(f, "%s flags %04X size %06lX: p %08lX off %04lX base %08lX alloc %08lX region %06lX size %06lX\n",
        what, flags, size, (DWORD)p, (DWORD)p & 0xFFFF, (DWORD)m.BaseAddress,
        (DWORD)m.AllocationBase, (DWORD)m.RegionSize, GlobalSize(h));
}
int main(void) {
    static const DWORD sizes[] = {0x1000, 0x8000, 0xFFF0, 0x10000, 0x20000, 0x26408, 0x26408, 0x40000, 0x100000, 0x200000};
    int i, j;
    f = fopen("C:\\PRB\\GABLOCK.TXT", "w");
    fprintf(f, "version %08lX heap %08lX\n", GetVersion(), (DWORD)GetProcessHeap());
    for (i = 0; i < 10; i++) one("fresh", 0x42, sizes[i]);
    for (i = 0; i < 10; i++) one("fixed", 0x40, sizes[i]);
    for (j = 0; j < 12; j++) {
        for (i = 0; i < 7 * j + 1; i++) GlobalAlloc(0x42, 0x123 + 0x31 * i);
        one("mixed", 0x42, 0x26408);
    }
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
