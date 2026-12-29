#include <windows.h>
#include <stdio.h>

extern WORD FAR PASCAL ProbeValue(void);
extern LRESULT FAR PASCAL ProbeWindow(HWND, UINT, WPARAM, LPARAM);
extern WORD FAR PASCAL RunProc(FARPROC, WORD);
extern DWORD FAR PASCAL RunWindowProc(FARPROC, HWND, WORD, WORD FAR *);

static void prologue(FILE *log, const char *label, FARPROC proc)
{
    const unsigned char FAR *bytes = (const unsigned char FAR *)proc;
    fprintf(log, "%s=%02X %02X %02X\n", label,
            bytes[0], bytes[1], bytes[2]);
}

int PASCAL WinMain(HINSTANCE owner, HINSTANCE previous, LPSTR cmd, int show)
{
    static WNDCLASS wc;
    FILE *log = fopen("C:\\PRB\\PROCINST.TXT", "w");
    HGLOBAL block;
    WORD other_ds;
    FARPROC value, window;
    HWND hwnd;
    WORD returned_ds;
    DWORD registers;

    (void)previous;
    (void)cmd;
    (void)show;
    if (!log)
        return 1;

    block = GlobalAlloc(GMEM_MOVEABLE, 256);
    other_ds = HIWORD((DWORD)GlobalLock(block));
    if (!other_ds)
        return 2;
    wc.hInstance = owner;
    wc.lpfnWndProc = DefWindowProc;
    wc.lpszClassName = "ThunkProbeWindow";
    RegisterClass(&wc);
    hwnd = CreateWindow(wc.lpszClassName, "Procedure-instance probe",
                        WS_OVERLAPPED, 0, 0, 100, 100, NULL, NULL,
                        owner, NULL);
    fprintf(log, "valid window=%d owner=%04X foreign=%04X\n",
            hwnd != NULL, owner, other_ds);
    prologue(log, "value before", (FARPROC)ProbeValue);
    prologue(log, "window before", (FARPROC)ProbeWindow);
    value = MakeProcInstance((FARPROC)ProbeValue, owner);
    window = MakeProcInstance((FARPROC)ProbeWindow, owner);
    prologue(log, "value after", (FARPROC)ProbeValue);
    prologue(log, "window after", (FARPROC)ProbeWindow);
    prologue(log, "value thunk", value);
    prologue(log, "window thunk", window);
    fprintf(log, "direct raw DS=%04X\n",
            RunProc((FARPROC)ProbeValue, other_ds));
    fprintf(log, "direct instance DS=%04X\n", RunProc(value, other_ds));
    registers = RunWindowProc((FARPROC)ProbeWindow, hwnd, other_ds,
                              &returned_ds);
    fprintf(log, "CallWindowProc raw DS=%04X ES=%04X returned DS=%04X\n",
            LOWORD(registers), HIWORD(registers), returned_ds);
    registers = RunWindowProc(window, hwnd, other_ds, &returned_ds);
    fprintf(log, "CallWindowProc instance DS=%04X ES=%04X returned DS=%04X\n",
            LOWORD(registers), HIWORD(registers), returned_ds);
    registers = RunWindowProc(window, NULL, other_ds, &returned_ds);
    fprintf(log, "CallWindowProc null window DS=%04X ES=%04X returned DS=%04X\n",
            LOWORD(registers), HIWORD(registers), returned_ds);
    FreeProcInstance(value);
    FreeProcInstance(window);
    prologue(log, "value after free", (FARPROC)ProbeValue);
    prologue(log, "window after free", (FARPROC)ProbeWindow);
    DestroyWindow(hwnd);
    UnregisterClass(wc.lpszClassName, owner);
    GlobalUnlock(block);
    GlobalFree(block);
    fputs("done\n", log);
    fclose(log);
    return 0;
}
