/* Reuse the authored AVI writer without running the earlier cases. */
#define WinMain earlier_mciwnd_probe
#include "prb16.c"
#undef WinMain

#define USER_VALUE (WM_USER + 129)
#define HOST_CLASS "PrbBridgeHost"
#define LOCAL_PARAM 0x12345678UL
#define USER_PARAM 0x23456789UL
#define ID_BRIDGE 42
#define ATOM_INDEX (-32)

static WNDPROC previous;
static unsigned crossed_get;
static unsigned crossed_put;

static LRESULT CALLBACK local_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_CREATE) {
        CREATESTRUCT FAR *cs = (CREATESTRUCT FAR *)lp;
        return (DWORD)cs->lpCreateParams == LOCAL_PARAM ? 0 : -1;
    }
    if (msg == USER_VALUE)
        return lp == USER_PARAM ? 1 : 0;
    return DefWindowProc(hwnd, msg, wp, lp);
}

static LRESULT CALLBACK bridge_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == MCIWNDM_GET_DEST || msg == MCIWNDM_PUT_DEST) {
        if (msg == MCIWNDM_GET_DEST)
            ++crossed_get;
        else
            ++crossed_put;
        if (!lp || IsBadWritePtr((LPVOID)lp, sizeof(RECT)))
            return 0x2468;
    }
    return CallWindowProc(previous, hwnd, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    ATOM registered, local_atom = 0, builtin_atom = 0;
    HINSTANCE vfw;
    PFN_MCIWndReg reg;
    HWND local_name = 0, local_id = 0, host, builtin = 0, by_atom = 0;
    int by_name_ok = 0, by_id_ok = 0;
    MSG msg;
    (void)prev; (void)cmd; (void)show;

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = inst;
    wc.lpfnWndProc = local_proc;
    wc.lpszClassName = "MCIWndClass";
    registered = RegisterClass(&wc);
    if (registered) {
        local_name = CreateWindow("MCIWndClass", "", WS_POPUP, 0, 0, 40, 30,
                                  0, 0, inst, (LPVOID)LOCAL_PARAM);
        by_name_ok = local_name && SendMessage(local_name, USER_VALUE, 0, USER_PARAM);
        if (local_name) {
            local_atom = GetClassWord(local_name, ATOM_INDEX);
            DestroyWindow(local_name);
        }
        if (local_atom)
            local_id = CreateWindow(MAKEINTRESOURCE(local_atom), "", WS_POPUP,
                                0, 0, 40, 30, 0, 0, inst, (LPVOID)LOCAL_PARAM);
        by_id_ok = local_id && SendMessage(local_id, USER_VALUE, 0, USER_PARAM);
        if (local_id)
            DestroyWindow(local_id);
        UnregisterClass("MCIWndClass", inst);
    }
    g_hf = _lcreat("C:\\PRB\\BR16.TXT", 0);
    if (g_hf == HFILE_ERROR)
        return 2;
    wsprintf(g_line, "local_win16: name=%d atom=%d\r\n", by_name_ok, by_id_ok);
    put(g_line);

    write_avi("C:\\PRB\\FIRST.AVI");
    write_avi("C:\\PRB\\SECOND.AVI");
    write_avi("C:\\PRB\\THIRD.AVI");
    vfw = LoadLibrary("MSVIDEO.DLL");
    if ((UINT)vfw < 32)
        return 3;
    reg = (PFN_MCIWndReg)GetProcAddress(vfw, MAKEINTRESOURCE(251));
    if (!reg || !reg())
        return 4;

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = inst;
    wc.lpfnWndProc = (WNDPROC)DefWindowProc;
    wc.lpszClassName = HOST_CLASS;
    RegisterClass(&wc);
    host = CreateWindow(HOST_CLASS, HOST_CLASS, WS_OVERLAPPEDWINDOW,
                        0, 0, 120, 100, 0, 0, inst, 0);
#ifndef PROBE_NEW_CASES_ONLY
    builtin = CreateWindow("MCIWndClass", "", WS_CHILD | 0x400A,
                           0, 0, 32, 32, host, (HMENU)ID_BRIDGE, 0,
                           (LPVOID)"C:\\PRB\\FIRST.AVI");
    if (builtin) {
        builtin_atom = GetClassWord(builtin, ATOM_INDEX);
        previous = (WNDPROC)SetWindowLong(builtin, GWL_WNDPROC,
                       (LONG)MakeProcInstance((FARPROC)bridge_proc, inst));
    }
    if (builtin_atom) {
        by_atom = CreateWindow(MAKEINTRESOURCE(builtin_atom), "",
                               WS_POPUP | 0x400A, 0, 0, 32, 32, 0, 0, 0,
                               (LPVOID)"C:\\PRB\\SECOND.AVI");
    }
    wsprintf(g_line, "builtin_win16: name_device=%d atom_device=%d\r\n",
             builtin && SendMessage(builtin, MCIWNDM_GETDEVICEID, 0, 0),
             by_atom && SendMessage(by_atom, MCIWNDM_GETDEVICEID, 0, 0));
    put(g_line);
    if (by_atom)
        DestroyWindow(by_atom);
#endif
    _lclose(g_hf);

    if (WinExec("C:\\PRB\\BR32.EXE", SW_SHOWNORMAL) < 32)
        return 5;
    while (IsWindow(host) && GetMessage(&msg, 0, 0, 0))
        DispatchMessage(&msg);
    g_hf = _lopen("C:\\PRB\\BR16.TXT", OF_WRITE);
    if (g_hf != HFILE_ERROR) {
        _llseek(g_hf, 0, 2);
        wsprintf(g_line, "subclass_win16: get=%u put=%u\r\ndone\r\n",
                 crossed_get, crossed_put);
        put(g_line);
        _lclose(g_hf);
    }
    return 0;
}
