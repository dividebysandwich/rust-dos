#include <windows.h>
#include <stdio.h>

static FILE *log_file;

static void measure(HINSTANCE module, unsigned id)
{
    HRSRC res = FindResource(module, MAKEINTRESOURCE(id), RT_RCDATA);
    HGLOBAL h = LoadResource(module, res), reload, resized;
    char FAR *bytes;
    unsigned flags;
    bytes = GlobalLock(h);
    flags = GlobalFlags(h);
    fprintf(log_file, "%u lock=%u byte=%c flags=%04x\n",
            id, bytes != 0, bytes ? *bytes : '-', flags);
    if (bytes)
        *bytes = 'X';
    GlobalUnlock(h);
    bytes = GlobalWire(h);
    fprintf(log_file, "wire=%u flags=%04x\n", bytes != 0, GlobalFlags(h));
    GlobalUnWire(h);
    GlobalFix(h);
    fprintf(log_file, "fix flags=%04x\n", GlobalFlags(h));
    GlobalUnfix(h);
    fprintf(log_file, "free=%u\n", FreeResource(h));
    h = LoadResource(module, res);
    reload = GlobalDiscard(h);
    fprintf(log_file, "discard returned=%u same=%u size=%lu flags=%04x\n",
            reload != 0, reload == h, GlobalSize(h), GlobalFlags(h));
    bytes = LockResource(h);
    fprintf(log_file, "lock after discard=%u byte=%c\n",
            bytes != 0, bytes ? *bytes : '-');
    if (bytes)
        GlobalUnlock(h);
    reload = LoadResource(module, res);
    bytes = LockResource(reload);
    fprintf(log_file, "load after discard same=%u byte=%c\n",
            reload == h, bytes ? *bytes : '-');
    if (bytes)
        GlobalUnlock(reload);
    resized = GlobalReAlloc(reload, 70, GMEM_MOVEABLE);
    fprintf(log_file, "resize returned=%u same=%u size=%lu\n",
            resized != 0, resized == reload, GlobalSize(resized));
}

int PASCAL WinMain(HINSTANCE module, HINSTANCE prev, LPSTR cmd, int show)
{
    log_file = fopen("C:\\PROBE.TXT", "wt");
    if (!log_file)
        return 1;
    measure(module, 1);
    measure(module, 2);
    fprintf(log_file, "done\n");
    fclose(log_file);
    return 0;
}
