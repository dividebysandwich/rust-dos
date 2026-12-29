#include <windows.h>
#include <stdio.h>

extern WORD FAR PASCAL ProbeValue(void);
extern WORD FAR PASCAL ProbeAX(void);
extern LRESULT FAR PASCAL ProbeWindow(HWND, UINT, WPARAM, LPARAM);
extern WORD FAR PASCAL RunProc(FARPROC, WORD);
extern DWORD FAR PASCAL RunWindowProc(FARPROC, HWND, WORD, WORD FAR *);

static CATCHBUF back;

static LRESULT FAR PASCAL escape(HWND hwnd, UINT msg, WPARAM w, LPARAM l)
{
    (void)hwnd;
    (void)msg;
    (void)w;
    (void)l;
    Throw(back, 7);
    return 0;
}

int PASCAL WinMain(HINSTANCE owner, HINSTANCE previous, LPSTR cmd, int show)
{
    static WNDCLASS wc;
    FILE *log = fopen("C:\\PRB\\PROCINST.TXT", "w");
    HGLOBAL block;
    WORD other_ds;
    FARPROC value, window;
    HWND hwnd;
    WORD after[2];
    int caught;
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
    value = MakeProcInstance((FARPROC)ProbeValue, owner);
    window = MakeProcInstance((FARPROC)ProbeWindow, owner);
    fprintf(log, "direct raw DS=%04X\n",
            RunProc((FARPROC)ProbeValue, other_ds));
    fprintf(log, "direct instance DS=%04X\n", RunProc(value, other_ds));
    registers = RunWindowProc((FARPROC)ProbeWindow, hwnd, other_ds,
                              after);
    fprintf(log, "CallWindowProc raw DS=%04X ES=%04X returned DS=%04X ES=%04X\n",
            LOWORD(registers), HIWORD(registers), after[0], after[1]);
    registers = RunWindowProc(window, hwnd, other_ds, after);
    fprintf(log, "CallWindowProc instance DS=%04X ES=%04X returned DS=%04X ES=%04X\n",
            LOWORD(registers), HIWORD(registers), after[0], after[1]);
    registers = RunWindowProc(window, NULL, other_ds, after);
    fprintf(log, "CallWindowProc null window DS=%04X ES=%04X returned DS=%04X ES=%04X\n",
            LOWORD(registers), HIWORD(registers), after[0], after[1]);
    registers = RunWindowProc((FARPROC)ProbeAX, hwnd, other_ds, after);
    fprintf(log, "CallWindowProc raw incoming AX=%04X\n", LOWORD(registers));
    caught = Catch(back);
    if (!caught)
        RunWindowProc((FARPROC)escape, hwnd, other_ds, after);
    fprintf(log, "CallWindowProc nonlocal return=%d\n", caught);
    FreeProcInstance(value);
    FreeProcInstance(window);
    DestroyWindow(hwnd);
    UnregisterClass(wc.lpszClassName, owner);
    GlobalUnlock(block);
    GlobalFree(block);
    fputs("done\n", log);
    fclose(log);
    return 0;
}
