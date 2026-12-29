#include <windows.h>
#include <stdio.h>

extern WORD FAR PASCAL ProbeValue(void);
extern WORD FAR PASCAL ProbeAX(void);
extern LRESULT FAR PASCAL ProbeWindow(HWND, UINT, WPARAM, LPARAM);
extern WORD FAR PASCAL RunProc(FARPROC, WORD);
extern DWORD FAR PASCAL RunWindowProc(FARPROC, HWND, WORD, WORD FAR *);

extern void FAR PASCAL RunReturn(HWND, DWORD FAR *, WORD);

extern LRESULT FAR PASCAL ProbeThrowOuter(HWND, UINT, WPARAM, LPARAM);
typedef FARPROC (FAR PASCAL *GetDllProbe)(WORD FAR *);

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
    HWND hwnd, throw_window;
    HINSTANCE callback_dll;
    GetDllProbe get_dll_probe;
    FARPROC dll_probe;
    WORD dll_ds;
    WORD after[2];
    int caught;
    DWORD registers, changed[10];

    (void)previous;
    (void)cmd;
    (void)show;
    if (!log)
        return 1;
    setvbuf(log, NULL, _IONBF, 0);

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
    registers = RunWindowProc((FARPROC)ProbeAX, NULL, other_ds, after);
    fprintf(log, "CallWindowProc null incoming AX=%04X\n",
            LOWORD(registers));
    RunReturn(hwnd, changed, 0);
    fprintf(log, "changed return EAX=%08lX EDX=%08lX EBX=%08lX ECX=%08lX\n",
            changed[0], changed[1], changed[2], changed[3]);
    fprintf(log, "changed return ESI=%08lX EDI=%08lX BP=%04X ES=%04X CF=%u\n",
            changed[4], changed[5], LOWORD(changed[6]), LOWORD(changed[7]),
            HIWORD(changed[7]) & 1);
    fprintf(log, "return selectors CS=%04X SS=%04X DS=%04X SP=%04X\n",
            LOWORD(changed[8]), HIWORD(changed[8]),
            LOWORD(changed[9]), HIWORD(changed[9]));
    RunReturn(hwnd, changed, 1);
    fprintf(log, "alternate callback ECX=%08lX\n", changed[3]);
    RunReturn(NULL, changed, 0);
    fprintf(log, "null window ECX=%08lX\n", changed[3]);
    RunReturn(NULL, changed, 1);
    fprintf(log, "null window alternate ECX=%08lX\n", changed[3]);
    caught = Catch(back);
    if (!caught)
        RunWindowProc((FARPROC)escape, hwnd, other_ds, after);
    fprintf(log, "CallWindowProc nonlocal return=%d\n", caught);
    registers = RunWindowProc((FARPROC)ProbeWindow, (HWND)0x7FFC, other_ds, after);
    fprintf(log, "unresolved window valid=%d DS=%04X ES=%04X\n",
            IsWindow((HWND)0x7FFC), LOWORD(registers), HIWORD(registers));
    registers = RunWindowProc((FARPROC)ProbeWindow, GetDesktopWindow(), other_ds, after);
    fprintf(log, "desktop window DS=%04X ES=%04X\n",
            LOWORD(registers), HIWORD(registers));
    registers = RunWindowProc((FARPROC)ProbeAX, GetDesktopWindow(), other_ds, after);
    fprintf(log, "desktop instance=%04X incoming AX=%04X retained ES=%04X\n",
            GetWindowWord(GetDesktopWindow(), GWW_HINSTANCE),
            LOWORD(registers), after[1]);
    callback_dll = LoadLibrary("D:\\CALLBACK.DLL");
    if (callback_dll >= 32) {
        get_dll_probe = (GetDllProbe)GetProcAddress(callback_dll, "GETPROBE");
        if (get_dll_probe) {
            dll_probe = get_dll_probe(&dll_ds);
            registers = RunWindowProc(dll_probe, hwnd, other_ds, after);
            fprintf(log, "DLL callback owner=%04X incoming AX=%04X DS=%04X ES=%04X\n",
                    dll_ds, LOWORD(registers), HIWORD(registers), after[1]);
            registers = RunWindowProc(dll_probe, GetDesktopWindow(), other_ds, after);
            fprintf(log, "DLL callback desktop incoming AX=%04X DS=%04X ES=%04X\n",
                    LOWORD(registers), HIWORD(registers), after[1]);
        } else {
            fputs("DLL callback export unavailable\n", log);
        }
        FreeLibrary(callback_dll);
    } else {
        fprintf(log, "DLL callback load error=%u\n", callback_dll);
    }
    wc.lpfnWndProc = ProbeThrowOuter;
    wc.lpszClassName = "NestedThrowProbeWindow";
    RegisterClass(&wc);
    throw_window = CreateWindow(wc.lpszClassName, "Nested throw probe",
                                WS_OVERLAPPED, 0, 0, 100, 100, NULL, NULL,
                                owner, NULL);
    if (throw_window) {
        registers = SendMessage(throw_window, WM_USER, 0, 0);
        fprintf(log, "nested SendMessage returned=%08lX\n", registers);
        DestroyWindow(throw_window);
    }
    UnregisterClass(wc.lpszClassName, owner);
    wc.lpszClassName = "ThunkProbeWindow";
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
