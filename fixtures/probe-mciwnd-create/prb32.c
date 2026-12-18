#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#define MCIWNDM_GETDEVICEID      (WM_USER + 100)
#define MCIWNDM_SETZOOM          (WM_USER + 108)
#define MCIWNDM_SETTIMERS        (WM_USER + 129)
#define MCIWNDM_SETACTIVETIMER   (WM_USER + 130)
#define MCIWNDM_SETINACTIVETIMER (WM_USER + 131)
#define MCIWNDM_GETACTIVETIMER   (WM_USER + 132)
#define MCIWNDM_GETINACTIVETIMER (WM_USER + 133)
#define MCIWNDM_GET_SOURCE       (WM_USER + 140)
#define MCIWNDM_PUT_SOURCE       (WM_USER + 141)
#define MCIWNDM_GET_DEST         (WM_USER + 142)
#define MCIWNDM_PUT_DEST         (WM_USER + 143)
#define MCIWNDM_OPENA            (WM_USER + 153)
#define MCIWNDF_NOAUTOSIZEWINDOW 0x0001
#define MCIWNDF_NOPLAYBAR        0x0002
#define MCIWNDF_NOAUTOSIZEMOVIE  0x0004
#define MCIWNDF_NOMENU           0x0008
#define MCIWNDF_NOERRORDLG       0x4000
#define MCI_PUT                  0x0842
#define MCI_WHERE                0x0843
#define MCI_DGV_RECT             0x00010000UL
#define MCI_DGV_PUT_SOURCE       0x00020000UL
#define MCI_DGV_PUT_DEST         0x00040000UL
#define MCI_DGV_WHERE_SOURCE     0x00020000UL
#define MCI_DGV_WHERE_DEST       0x00040000UL

typedef struct {
    DWORD dwCallback;
    RECT rc;
} MY_MCI_DGV_RECT_PARMS;

typedef BOOL (__cdecl *PFN_MCIWndReg)(void);

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    FILE *f;
    HMODULE hMsv;
    PFN_MCIWndReg pReg;
    HWND parent, w, w2, w3, w4, w5;
    RECT rc, rsrc, rdst;
    MY_MCI_DGV_RECT_PARMS rp;
    LRESULT ret, ret2;
    DWORD merr;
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
    fprintf(f, "w32_empty: hwnd_nz=%d dev=%u getsrc_ret=%ld "
            "src_changed=%d\n",
            (int)(w != NULL), dev, (long)ret,
             rsrc.left != 77 || rsrc.top != 77 || rsrc.right != 77 || rsrc.bottom != 77);
    ret = SendMessageA(w, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_empty_dst: ret=%ld dst_changed=%d\n",
            (long)ret,
             rdst.left != 88 || rdst.top != 88 || rdst.right != 88 || rdst.bottom != 88);
    rsrc.left = 0; rsrc.top = 0; rsrc.right = 10; rsrc.bottom = 10;
    ret = SendMessageA(w, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
    ret2 = SendMessageA(w, MCIWNDM_PUT_DEST, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_empty_put: src_ret=%ld dst_ret=%ld\n", (long)ret, (long)ret2);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_def: active=%u inactive=%u\n", t1, t2);
    ret = SendMessageA(w, MCIWNDM_SETACTIVETIMER, 123, 0);
    ret2 = SendMessageA(w, MCIWNDM_SETINACTIVETIMER, 456, 0);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_set: ret1=%ld ret2=%ld active=%u inactive=%u\n", (long)ret, (long)ret2, t1, t2);
    SendMessageA(w, MCIWNDM_SETACTIVETIMER, 0, 0);
    SendMessageA(w, MCIWNDM_SETINACTIVETIMER, 0, 0);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_zero: active=%u inactive=%u\n", t1, t2);
    SendMessageA(w, MCIWNDM_SETACTIVETIMER, 70000, 0);
    SendMessageA(w, MCIWNDM_SETINACTIVETIMER, 70001, 0);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timers_70000: active=%u inactive=%u\n", t1, t2);
    SendMessageA(w, MCIWNDM_SETTIMERS, 70002, 70003);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_settimers_70000: active=%u inactive=%u\n", t1, t2);
    ret = SendMessageA(w, MCIWNDM_SETTIMERS, 150, 2500);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_settimers: ret=%ld active=%u inactive=%u\n", (long)ret, t1, t2);
    SendMessageA(w, MCIWNDM_SETTIMERS, 0, 3000);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_settimers_0_3000: active=%u inactive=%u\n", t1, t2);
    SendMessageA(w, MCIWNDM_SETTIMERS, 222, 0);
    t1 = (UINT)SendMessageA(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_settimers_222_0: active=%u inactive=%u\n", t1, t2);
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
    memset(&rp, 0, sizeof(rp));
    merr = mciSendCommandA(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)&rp);
    fprintf(f, "w32_mci_where_dst: err=%lu xywh=%ld,%ld,%ld,%ld\n",
            (unsigned long)merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
    rdst.left = rdst.top = rdst.right = rdst.bottom = 0;
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_after_put_dst: dst=%ld,%ld,%ld,%ld\n", rdst.left, rdst.top, rdst.right, rdst.bottom);

    MoveWindow(w2, 0, 0, 40, 30, FALSE);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_move_after_put_dst: dst=%ld,%ld,%ld,%ld\n", rdst.left, rdst.top, rdst.right, rdst.bottom);

    rsrc.left = 2; rsrc.top = 2; rsrc.right = 10; rsrc.bottom = 8;
    ret = SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_put_src: ret=%ld\n", (long)ret);
    memset(&rp, 0, sizeof(rp));
    merr = mciSendCommandA(dev, MCI_WHERE, MCI_DGV_WHERE_SOURCE, (DWORD)&rp);
    fprintf(f, "w32_mci_where_src: err=%lu xywh=%ld,%ld,%ld,%ld\n",
            (unsigned long)merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 0;
    SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
    GetClientRect(w2, &rc);
    fprintf(f, "w32_after_put_src: src=%ld,%ld,%ld,%ld cli=%ld,%ld\n",
            rsrc.left, rsrc.top, rsrc.right, rsrc.bottom, rc.right, rc.bottom);

    /* Non-positive rects & range checks: compare direct MCI_PUT vs MCIWNDM_PUT_SOURCE/PUT_DEST
       after distinct prior rects: src=(0,0,6,4) in 16x12 AVI, dst=(1,2,26,20) [25x18] in 40x30 client. */
    {
        static const struct { const char *name; int l, t, r, b; } cases[] = {
            {"inv",          2,  2,  1,  1},
            {"zero",         2,  2,  2,  2},
            {"neg_h",        2,  2, 10,  1},
            {"neg_w",        2,  2,  1,  8},
            {"past",        20, 20, 10, 10},
            {"at_w_zero",   16,  0, 16,  0},
            {"at_w_pos",    16,  0, 20,  4},
            {"at_h_pos",     0, 12,  4, 16},
            {"past_pos",    20, 20, 24, 24},
            {"past_x_pos",  20,  2, 24,  6},
            {"neg_orig_z",  -2, -2, -2, -2},
            {"neg_orig_p",  -2, -2,  4,  4},
            {"neg_off_lt",  -6, -6, -2, -2},
            {"neg_off_eq",  -4, -4,  0,  0},
            {"neg_neg_ext", -2, -2, -4, -4},
            {"over_in",     10,  2, 20,  8},
            {"over_neg",    -2, -2, 24, 20},
        };
        int ci;
        for (ci = 0; ci < 17; ci++) {
            rsrc.left = 0; rsrc.top = 0; rsrc.right = 6; rsrc.bottom = 4;
            rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 20;
            SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
            SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);

            memset(&rp, 0, sizeof(rp));
            rp.rc.left = cases[ci].l; rp.rc.top = cases[ci].t;
            rp.rc.right = cases[ci].r - cases[ci].l;
            rp.rc.bottom = cases[ci].b - cases[ci].t;
            merr = mciSendCommandA(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_SOURCE, (DWORD)&rp);
            memset(&rp, 0, sizeof(rp));
            mciSendCommandA(dev, MCI_WHERE, MCI_DGV_WHERE_SOURCE, (DWORD)&rp);
            fprintf(f, "w32_mciput_src_%s: err=%lu xywh=%ld,%ld,%ld,%ld\n",
                    cases[ci].name, (unsigned long)merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);

            memset(&rp, 0, sizeof(rp));
            rp.rc.left = cases[ci].l; rp.rc.top = cases[ci].t;
            rp.rc.right = cases[ci].r - cases[ci].l;
            rp.rc.bottom = cases[ci].b - cases[ci].t;
            merr = mciSendCommandA(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_DEST, (DWORD)&rp);
            memset(&rp, 0, sizeof(rp));
            mciSendCommandA(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)&rp);
            fprintf(f, "w32_mciput_dst_%s: err=%lu xywh=%ld,%ld,%ld,%ld\n",
                    cases[ci].name, (unsigned long)merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);

            rsrc.left = 0; rsrc.top = 0; rsrc.right = 6; rsrc.bottom = 4;
            rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 20;
            SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
            SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
            rsrc.left = cases[ci].l; rsrc.top = cases[ci].t;
            rsrc.right = cases[ci].r; rsrc.bottom = cases[ci].b;
            ret = SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
            ret2 = SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rsrc);
            SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
            SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
            fprintf(f, "w32_wndput_%s: sret=%ld dret=%ld src=%ld,%ld,%ld,%ld dst=%ld,%ld,%ld,%ld\n",
                    cases[ci].name, (long)ret, (long)ret2,
                    rsrc.left, rsrc.top, rsrc.right, rsrc.bottom,
                    rdst.left, rdst.top, rdst.right, rdst.bottom);
        }
        /* Resize to 44x34 (distinct from 40x30) so WM_SIZE resets dest to client, then non-positive MCI_PUT */
        MoveWindow(w2, 0, 0, 44, 34, FALSE);
        memset(&rp, 0, sizeof(rp));
        rp.rc.left = 2; rp.rc.top = 2; rp.rc.right = -1; rp.rc.bottom = -1;
        merr = mciSendCommandA(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_DEST, (DWORD)&rp);
        memset(&rp, 0, sizeof(rp));
        mciSendCommandA(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)&rp);
        fprintf(f, "w32_mciput_dst_after_move: err=%lu xywh=%ld,%ld,%ld,%ld\n",
                (unsigned long)merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
    }

    /* Timer persistence across MCI_CLOSE (both active and inactive) */
    SendMessageA(w2, MCIWNDM_SETACTIVETIMER, 333, 0);
    SendMessageA(w2, MCIWNDM_SETINACTIVETIMER, 444, 0);
    SendMessageA(w2, MCI_CLOSE, 0, 0);
    t1 = (UINT)SendMessageA(w2, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessageA(w2, MCIWNDM_GETINACTIVETIMER, 0, 0);
    fprintf(f, "w32_timer_after_close: active=%u inactive=%u\n", t1, t2);
    DestroyWindow(w2);

    /* WS_BORDER autosize + MCIWNDM_SETZOOM(200) */
    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_BORDER | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
    GetClientRect(w2, &rc);
    GetWindowRect(w2, &rdst);
    fprintf(f, "w32_border_avi: cli=%ld,%ld win=%ld,%ld\n",
            rc.right, rc.bottom, rdst.right - rdst.left, rdst.bottom - rdst.top);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w2, &rc);
    GetWindowRect(w2, &rdst);
    fprintf(f, "w32_border_zoom200: cli=%ld,%ld win=%ld,%ld\n",
            rc.right, rc.bottom, rdst.right - rdst.left, rdst.bottom - rdst.top);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 50);
    GetClientRect(w2, &rc);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_border_zoom50: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    /* Same-size SETZOOM(100) after custom PUT_DEST (no NOAUTOSIZEMOVIE) */
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 100);
    rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 10;
    SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 100);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_samesize_zoom100: dst=%ld,%ld,%ld,%ld\n",
            rdst.left, rdst.top, rdst.right, rdst.bottom);
    DestroyWindow(w2);

    /* MCIWNDF_NOAUTOSIZEMOVIE: open -> MoveWindow, PUT_DEST -> MoveWindow, and zoom != 100 */
    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
    MoveWindow(w2, 0, 0, 40, 30, FALSE);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosizemovie_move1: dst=%ld,%ld,%ld,%ld\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    rdst.left = 1; rdst.top = 2; rdst.right = 17; rdst.bottom = 14;
    SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
    MoveWindow(w2, 0, 0, 50, 40, FALSE);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosizemovie_move2: dst=%ld,%ld,%ld,%ld\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w2, &rc);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosizemovie_zoom200_after: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 10;
    SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 200);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosizemovie_samesize_zoom200: dst=%ld,%ld,%ld,%ld\n",
            rdst.left, rdst.top, rdst.right, rdst.bottom);
    DestroyWindow(w2);

    /* MCIWNDF_NOAUTOSIZEMOVIE: SETZOOM(200) before open */
    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, NULL);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 200);
    SendMessageA(w2, MCIWNDM_OPENA, 0, (LPARAM)"C:\\PRB\\T.AVI");
    GetClientRect(w2, &rc);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosizemovie_zoom200_before: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    DestroyWindow(w2);

    /* Wide 160x2 AVI autosize (100% and 50%) and non-video WAV GET/PUT source+dest */
    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\W.AVI");
    GetClientRect(w2, &rc);
    fprintf(f, "w32_wide_avi: cli=%ld,%ld\n", rc.right, rc.bottom);
    SendMessageA(w2, MCIWNDM_SETZOOM, 0, 50);
    GetClientRect(w2, &rc);
    SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_wide_avi_zoom50: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    /* Check whether zoom uses the cropped source or the full AVI. */
    rsrc.left = 0;
    rsrc.top = 0;
    rsrc.right = 80;
    rsrc.bottom = 2;
    ret = SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_crop_put: ret=%ld\n", (long)ret);
    {
        int zoom;
        for (zoom = 200; zoom >= 100; zoom -= 100) {
            SendMessageA(w2, MCIWNDM_SETZOOM, 0, zoom);
            GetClientRect(w2, &rc);
            SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
            SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
            fprintf(f,
                     "w32_crop_zoom%d: cli=%ld,%ld dst=%ld,%ld,%ld,%ld "
                     "src=%ld,%ld,%ld,%ld\n",
                     zoom, rc.right, rc.bottom,
                     rdst.left, rdst.top, rdst.right, rdst.bottom,
                     rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
        }
    }
    DestroyWindow(w2);

    w2 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.WAV");
    dev = (UINT)SendMessageA(w2, MCIWNDM_GETDEVICEID, 0, 0);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessageA(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)&rsrc);
    ret2 = SendMessageA(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)&rsrc);
    fprintf(f, "w32_wav_src: dev_nz=%d getsrc=%ld src=%ld,%ld,%ld,%ld putsrc=%ld\n",
            (int)(dev != 0), (long)ret, rsrc.left, rsrc.top, rsrc.right, rsrc.bottom, (long)ret2);
    ret = SendMessageA(w2, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    ret2 = SendMessageA(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_wav_dst: getdst=%ld dst=%ld,%ld,%ld,%ld putdst=%ld\n",
            (long)ret, rdst.left, rdst.top, rdst.right, rdst.bottom, (long)ret2);
    DestroyWindow(w2);

    /* 3. Missing file, empty string, and NOAUTOSIZEWINDOW */
    w3 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\NOPE.AVI");
    dev = (UINT)SendMessageA(w3, MCIWNDM_GETDEVICEID, 0, 0);
    fprintf(f, "w32_create_missing: hwnd_nz=%d dev=%u\n", (int)(w3 != NULL), dev);
    if (w3) DestroyWindow(w3);

    w4 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"");
    dev = (UINT)SendMessageA(w4, MCIWNDM_GETDEVICEID, 0, 0);
    fprintf(f, "w32_create_emptystr: hwnd_nz=%d dev=%u\n", (int)(w4 != NULL), dev);
    if (w4) DestroyWindow(w4);

    w5 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEWINDOW | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 20, 20, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
    GetClientRect(w5, &rc);
    SendMessageA(w5, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosize: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    SendMessageA(w5, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w5, &rc);
    SendMessageA(w5, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosize_zoom200: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    if (w5) DestroyWindow(w5);

    w5 = CreateWindowA("MCIWndClass", "",
                       WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEWINDOW | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                       0, 0, 20, 20, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
    GetClientRect(w5, &rc);
    SendMessageA(w5, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosize_both: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    MoveWindow(w5, 0, 0, 40, 30, FALSE);
    SendMessageA(w5, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosize_both_move: dst=%ld,%ld,%ld,%ld\n",
            rdst.left, rdst.top, rdst.right, rdst.bottom);
    SendMessageA(w5, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w5, &rc);
    SendMessageA(w5, MCIWNDM_GET_DEST, 0, (LPARAM)&rdst);
    fprintf(f, "w32_noautosize_both_zoom200: cli=%ld,%ld dst=%ld,%ld,%ld,%ld\n",
            rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    if (w5) DestroyWindow(w5);

    /* SEH check of lParam == 0 on empty and open AVI windows */
    {
        HWND we = CreateWindowA("MCIWndClass", "",
                                WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                                0, 0, 0, 0, parent, NULL, hInst, NULL);
        HWND wo = CreateWindowA("MCIWndClass", "",
                                WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                                0, 0, 0, 0, parent, NULL, hInst, (LPVOID)"C:\\PRB\\T.AVI");
        UINT msgs[4] = { MCIWNDM_GET_SOURCE, MCIWNDM_PUT_SOURCE, MCIWNDM_GET_DEST, MCIWNDM_PUT_DEST };
        const char *names[4] = { "getsrc", "putsrc", "getdst", "putdst" };
        int k;
        for (k = 0; k < 4; k++) {
            int faulted = 0;
            __try { SendMessageA(we, msgs[k], 0, 0); } __except (1) { faulted = 1; }
            fprintf(f, "w32_null_empty_%s: fault=%d\n", names[k], faulted);
            faulted = 0;
            __try { SendMessageA(wo, msgs[k], 0, 0); } __except (1) { faulted = 1; }
            fprintf(f, "w32_null_open_%s: fault=%d\n", names[k], faulted);
        }
        DestroyWindow(we);
        DestroyWindow(wo);
    }

    DestroyWindow(parent);
    FreeLibrary(hMsv);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
