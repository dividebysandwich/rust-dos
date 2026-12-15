#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define MCIWNDM_GETDEVICEID      (WM_USER + 100)
#define MCIWNDM_SETACTIVETIMER   (WM_USER + 130)
#define MCIWNDM_SETINACTIVETIMER (WM_USER + 131)
#define MCIWNDM_GETACTIVETIMER   (WM_USER + 132)
#define MCIWNDM_GETINACTIVETIMER (WM_USER + 133)
#define MCIWNDM_GET_SOURCE       (WM_USER + 140)
#define MCIWNDM_PUT_SOURCE       (WM_USER + 141)
#define MCIWNDM_GET_DEST         (WM_USER + 142)
#define MCIWNDM_PUT_DEST         (WM_USER + 143)
#define MCIWNDF_NOPLAYBAR        0x0002
#define MCIWNDF_NOMENU           0x0008
#define MCIWNDF_NOERRORDLG       0x4000

typedef BOOL (__cdecl *PFN_MCIWndReg)(void);

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    FILE *f;
    HMODULE hMsv;
    PFN_MCIWndReg pReg;
    HWND parent, w, w2, w3;
    RECT rc, rsrc, rdst;
    LRESULT ret;
    UINT dev, t1, t2;
    (void)hPrev; (void)lpCmd; (void)nShow;

    f = fopen("C:\\PRB\\PRBMCI32.TXT", "w");
    if (!f) return 1;

    hMsv = LoadLibraryA("MSVFW32.DLL");
    pReg = (PFN_MCIWndReg)GetProcAddress(hMsv, "MCIWndRegisterClass");
    fprintf(f, "w32_reg=%d\n", pReg ? (int)pReg() : -1);

    parent = CreateWindowA("STATIC", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                           10, 10, 200, 200, NULL, NULL, hInst, NULL);

    /* 1. Direct CreateWindowA with NULL lpParam */
    w = CreateWindowA("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, NULL);
    dev = (UINT)SendMessageA(w, MCIWNDM_GETDEVICEID, 0, 0);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessageA(w, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_empty: hwnd_nz=%d dev=%u getsrc_ret=%ld src=%ld,%ld,%ld,%ld\n",
            (int)(w != NULL), dev, (long)ret, rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
    ret = SendMessageA(w, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_empty_dst: ret=%ld dst=%ld,%ld,%ld,%ld\n",
            (long)ret, rdst.left, rdst.top, rdst.right, rdst.bottom);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_def: active=%u inactive=%u\n", t1, t2);
    SendMessageA(w, MCIWNDM_SETACTIVETIMER, 123, 0);
    SendMessageA(w, MCIWNDM_SETINACTIVETIMER, 456, 0);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_set: active=%u inactive=%u\n", t1, t2);
    DestroyWindow(w);

    /* 2. Direct CreateWindowA with filename in lpParam */
    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
    dev = (UINT)SendMessageA(w2, MCIWNDM_GETDEVICEID, 0, 0);
    GetClientRect(w2, &rc);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_create_avi: hwnd_nz=%d dev_nz=%d cli=%ld,%ld getsrc_ret=%ld src=%ld,%ld,%ld,%ld\n",
            (int)(w2 != NULL), (int)(dev != 0), rc.right, rc.bottom,
            (long)ret, rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
    ret = SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_create_avi_dst: ret=%ld dst=%ld,%ld,%ld,%ld\n",
            (long)ret, rdst.left, rdst.top, rdst.right, rdst.bottom);

    MoveWindow(w2, 0, 0, 32, 24, FALSE);
    ret = SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_after_move_dst: ret=%ld dst=%ld,%ld,%ld,%ld\n",
            (long)ret, rdst.left, rdst.top, rdst.right, rdst.bottom);

    rdst.left = 1; rdst.top = 2; rdst.right = 17; rdst.bottom = 14;
    ret = SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_put_dst: ret=%ld\n", (long)ret);
    rdst.left = rdst.top = rdst.right = rdst.bottom = 0;
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_after_put_dst: dst=%ld,%ld,%ld,%ld\n", rdst.left, rdst.top, rdst.right, rdst.bottom);

    rsrc.left = 2; rsrc.top = 2; rsrc.right = 10; rsrc.bottom = 8;
    ret = SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_put_src: ret=%ld\n", (long)ret);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 0;
    SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_after_put_src: src=%ld,%ld,%ld,%ld\n", rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
    DestroyWindow(w2);

    /* 3. Direct CreateWindowA with missing filename in lpParam */
    w3 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\NOPE.AVI");
    dev = (UINT)SendMessageA(w3, MCIWNDM_GETDEVICEID, 0, 0);
    fprintf(f, "w32_create_missing: hwnd_nz=%d dev=%u\n", (int)(w3 != NULL), dev);
    if (w3) DestroyWindow(w3);

    DestroyWindow(parent);
    FreeLibrary(hMsv);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
