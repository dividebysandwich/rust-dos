#include <windows.h>
#include <stdio.h>
#include <i86.h>

static FILE *log_file;

static void measure(HINSTANCE module, unsigned id)
{
    HRSRC res = FindResource(module, MAKEINTRESOURCE(id), RT_RCDATA);
    HGLOBAL a, b;
    char FAR *bytes;
    unsigned freed;

    a = LoadResource(module, res);
    bytes = LockResource(a);
    fprintf(log_file, "%u initial=%c flags=%04x handle-matches-seg=%u size=%lu\n",
            id, *bytes, GlobalFlags(a), a == FP_SEG(bytes), GlobalSize(a));
    *bytes = 'X';
    GlobalUnlock(a);

    b = LoadResource(module, res);
    bytes = LockResource(b);
    fprintf(log_file, "two loads same=%u byte=%c\n", a == b, *bytes);
    GlobalUnlock(b);

    freed = FreeResource(a);
    fprintf(log_file, "first free==handle=%u flags=%04x size=%lu\n",
            freed == a, GlobalFlags(b), GlobalSize(b));
    bytes = LockResource(b);
    fprintf(log_file, "after first free=%c\n", bytes ? *bytes : '-');
    if (bytes)
        GlobalUnlock(b);

    freed = FreeResource(b);
    fprintf(log_file, "final free=%u flags=%04x size=%lu\n", freed, GlobalFlags(b), GlobalSize(b));
    b = LoadResource(module, res);
    bytes = LockResource(b);
    fprintf(log_file, "reload byte=%c\n", bytes ? *bytes : '-');

    freed = FreeResource(b);
    fprintf(log_file, "free locked=%u flags=%04x size=%lu\n", freed, GlobalFlags(b), GlobalSize(b));
    b = LoadResource(module, res);
    bytes = LockResource(b);
    fprintf(log_file, "reload after locked free=%c\n", bytes ? *bytes : '-');
    if (bytes)
        GlobalUnlock(b);
    FreeResource(b);
}

int PASCAL WinMain(HINSTANCE module, HINSTANCE prev, LPSTR cmd, int show)
{
    HGLOBAL ordinary;
    unsigned freed;
    log_file = fopen("C:\\PROBE.TXT", "wt");
    if (!log_file)
        return 1;
    measure(module, 1);
    measure(module, 2);
    measure(module, 3);
    measure(module, 4);
    measure(module, 5);

    ordinary = GlobalAlloc(GMEM_MOVEABLE, 64);
    freed = FreeResource(ordinary);
    fprintf(log_file, "free nonresource=%u flags=%04x size=%lu\n",
            freed, GlobalFlags(ordinary), GlobalSize(ordinary));
    GlobalFree(ordinary);
    fprintf(log_file, "free null=%u\ndone\n", FreeResource(0));
    fclose(log_file);
    return 0;
}
