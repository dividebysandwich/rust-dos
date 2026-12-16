/* Compile the prior AVI generator, then run only the coexistence case. */
#define WinMain earlier_mciwnd_probe
#include "prb16.c"
#undef WinMain

#define HOST_CLASS "PrbScopeHost"
#define USER_VALUE (WM_USER + 129)
#define USER_PARAM 0x23456789UL
#define ATOM_INDEX (-32)

static char local_param[] = "C:\\PRB\\LOCAL.AVI";

static LRESULT CALLBACK local_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_CREATE) {
        CREATESTRUCT FAR *cs = (CREATESTRUCT FAR *)lp;
        return cs->lpCreateParams == (LPVOID)local_param ? 0 : -1;
    }
    if (msg == USER_VALUE)
        return lp == USER_PARAM ? 1 : 0;
    return DefWindowProc(hwnd, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HINSTANCE vfw;
    PFN_MCIWndReg reg;
    HWND local, global, host;
    ATOM atom = 0;
    int registered, name_ok = 0, atom_ok = 0, global_ok;
    MSG msg;
    (void)prev; (void)cmd; (void)show;

    write_avi("C:\\PRB\\FIRST.AVI");
    write_avi(local_param);
    write_avi("C:\\PRB\\SECOND.AVI");
    vfw = LoadLibrary("MSVIDEO.DLL");
    if ((UINT)vfw < 32)
        return 2;
    reg = (PFN_MCIWndReg)GetProcAddress(vfw, MAKEINTRESOURCE(251));
    if (!reg || !reg())
        return 3;

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = inst;
    wc.lpfnWndProc = local_proc;
    wc.lpszClassName = "MCIWndClass";
    registered = RegisterClass(&wc) != 0;
    if (registered) {
        local = CreateWindow("MCIWndClass", "", WS_POPUP, 0, 0, 32, 32,
                             0, 0, inst, (LPVOID)local_param);
        if (local) {
            name_ok = SendMessage(local, USER_VALUE, 0, USER_PARAM) == 1;
            atom = GetClassWord(local, ATOM_INDEX);
            DestroyWindow(local);
        }
        if (atom) {
            local = CreateWindow(MAKEINTRESOURCE(atom), "", WS_POPUP,
                                 0, 0, 32, 32, 0, 0, inst, (LPVOID)local_param);
            if (local) {
                atom_ok = SendMessage(local, USER_VALUE, 0, USER_PARAM) == 1;
                DestroyWindow(local);
            }
        }
    }
    global = CreateWindow("MCIWndClass", "", WS_POPUP | 0x400A,
                          0, 0, 32, 32, 0, 0, 0,
                          (LPVOID)"C:\\PRB\\FIRST.AVI");
    global_ok = global && SendMessage(global, MCIWNDM_GETDEVICEID, 0, 0);
    if (global)
        DestroyWindow(global);
    g_hf = _lcreat("C:\\PRB\\SCOPE.TXT", 0);
    if (g_hf == HFILE_ERROR)
        return 4;
    wsprintf(g_line, "coexist_win16: registered=%d name=%d atom=%d global=%d\r\n",
             registered, name_ok, atom_ok, global_ok);
    put(g_line);
    _lclose(g_hf);

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = inst;
    wc.lpfnWndProc = (WNDPROC)DefWindowProc;
    wc.lpszClassName = HOST_CLASS;
    RegisterClass(&wc);
    host = CreateWindow(HOST_CLASS, HOST_CLASS, WS_OVERLAPPEDWINDOW,
                        0, 0, 120, 100, 0, 0, inst, 0);
    if (WinExec("C:\\PRB\\SCOPE32.EXE", SW_SHOWNORMAL) < 32)
        return 5;
    while (IsWindow(host) && GetMessage(&msg, 0, 0, 0))
        DispatchMessage(&msg);
    return 0;
}
