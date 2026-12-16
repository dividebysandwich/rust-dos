#define STRICT
#include <windows.h>
#include <mmsystem.h>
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
#define MCIWNDM_OPEN             (WM_USER + 153)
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

typedef BOOL (FAR _cdecl *PFN_MCIWndReg)(void);

static HFILE g_hf;
static char g_line[256];
static unsigned char g_avi[1024];

static void put(LPCSTR s) {
    _lwrite(g_hf, s, lstrlen(s));
}

static void w32le(unsigned char *p, unsigned long v) {
    p[0] = (unsigned char)(v & 0xFF);
    p[1] = (unsigned char)((v >> 8) & 0xFF);
    p[2] = (unsigned char)((v >> 16) & 0xFF);
    p[3] = (unsigned char)((v >> 24) & 0xFF);
}
static void w16le(unsigned char *p, unsigned int v) {
    p[0] = (unsigned char)(v & 0xFF);
    p[1] = (unsigned char)((v >> 8) & 0xFF);
}

static void write_wav(LPCSTR path) {
    unsigned char wav[52];
    HFILE f;
    memset(wav, 0, sizeof(wav));
    memcpy(wav + 0, "RIFF", 4); w32le(wav + 4, 44);
    memcpy(wav + 8, "WAVEfmt ", 8); w32le(wav + 16, 16);
    w16le(wav + 20, 1); w16le(wav + 22, 1);
    w32le(wav + 24, 11025); w32le(wav + 28, 11025);
    w16le(wav + 32, 1); w16le(wav + 34, 8);
    memcpy(wav + 36, "data", 4); w32le(wav + 40, 8);
    memset(wav + 44, 0x80, 8);
    f = _lcreat(path, 0);
    if (f != HFILE_ERROR) {
        _lwrite(f, (LPCSTR)wav, 52);
        _lclose(f);
    }
}

static void write_avi_wh(LPCSTR path, int w, int h) {
    int img_sz = w * h * 3;
    int hdrl_sz, strl_sz, movi_sz, riff_sz, pos = 0;
    HFILE f;
    static unsigned char big[2048];
    unsigned char *buf = (img_sz + 256 <= (int)sizeof(g_avi)) ? g_avi : big;

    memset(buf, 0, (size_t)(img_sz + 256));
    strl_sz = 4 + (8 + 56) + (8 + 40);
    hdrl_sz = 4 + (8 + 56) + (8 + strl_sz);
    movi_sz = 4 + (8 + img_sz);
    riff_sz = 4 + (8 + hdrl_sz) + (8 + movi_sz);

    memcpy(buf + pos, "RIFF", 4); w32le(buf + pos + 4, (unsigned long)riff_sz); pos += 8;
    memcpy(buf + pos, "AVI ", 4); pos += 4;
    memcpy(buf + pos, "LIST", 4); w32le(buf + pos + 4, (unsigned long)hdrl_sz); pos += 8;
    memcpy(buf + pos, "hdrl", 4); pos += 4;
    memcpy(buf + pos, "avih", 4); w32le(buf + pos + 4, 56); pos += 8;
    w32le(buf + pos + 0, 100000UL);
    w32le(buf + pos + 16, 1);
    w32le(buf + pos + 24, 1);
    w32le(buf + pos + 28, (unsigned long)img_sz);
    w32le(buf + pos + 32, (unsigned long)w);
    w32le(buf + pos + 36, (unsigned long)h);
    pos += 56;
    memcpy(buf + pos, "LIST", 4); w32le(buf + pos + 4, (unsigned long)strl_sz); pos += 8;
    memcpy(buf + pos, "strl", 4); pos += 4;
    memcpy(buf + pos, "strh", 4); w32le(buf + pos + 4, 56); pos += 8;
    memcpy(buf + pos + 0, "vids", 4);
    memcpy(buf + pos + 4, "DIB ", 4);
    w32le(buf + pos + 20, 1);
    w32le(buf + pos + 24, 10);
    w32le(buf + pos + 32, 1);
    w32le(buf + pos + 36, (unsigned long)img_sz);
    w16le(buf + pos + 52, (unsigned int)w);
    w16le(buf + pos + 54, (unsigned int)h);
    pos += 56;
    memcpy(buf + pos, "strf", 4); w32le(buf + pos + 4, 40); pos += 8;
    w32le(buf + pos + 0, 40);
    w32le(buf + pos + 4, (unsigned long)w);
    w32le(buf + pos + 8, (unsigned long)h);
    w16le(buf + pos + 12, 1);
    w16le(buf + pos + 14, 24);
    w32le(buf + pos + 20, (unsigned long)img_sz);
    pos += 40;
    memcpy(buf + pos, "LIST", 4); w32le(buf + pos + 4, (unsigned long)movi_sz); pos += 8;
    memcpy(buf + pos, "movi", 4); pos += 4;
    memcpy(buf + pos, "00db", 4); w32le(buf + pos + 4, (unsigned long)img_sz); pos += 8;
    memset(buf + pos, 0x80, (size_t)img_sz); pos += img_sz;

    f = _lcreat(path, 0);
    if (f != HFILE_ERROR) {
        _lwrite(f, (LPCSTR)buf, (UINT)pos);
        _lclose(f);
    }
}

static void write_avi(LPCSTR path) {
    write_avi_wh(path, 16, 12);
}

int PASCAL WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    HINSTANCE hMsv;
    PFN_MCIWndReg pReg;
    HWND parent, w, w2, w3, w4, w5;
    RECT rc, rsrc, rdst;
    MY_MCI_DGV_RECT_PARMS rp;
    LONG ret, ret2;
    DWORD merr;
    UINT dev, t1, t2;
    (void)hPrev; (void)lpCmd; (void)nShow;

    g_hf = _lcreat("C:\\PRB\\PRBMCI16.TXT", 0);
    if (g_hf == HFILE_ERROR) return 1;

    write_avi("C:\\PRB\\T.AVI");
    write_avi_wh("C:\\PRB\\W.AVI", 160, 2);
    write_wav("C:\\PRB\\T.WAV");
    wsprintf(g_line, "w16_sm_cxmin=%d\r\n", GetSystemMetrics(SM_CXMIN));
    put(g_line);

    hMsv = LoadLibrary("MSVIDEO.DLL");
    pReg = (PFN_MCIWndReg)GetProcAddress(hMsv, MAKEINTRESOURCE(251));
    wsprintf(g_line, "w16_reg=%d\r\n", pReg ? (int)pReg() : -1);
    put(g_line);

    parent = CreateWindow("STATIC", "P", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          10, 10, 200, 200, NULL, NULL, hInst, NULL);

    /* 1. Empty window: GET/PUT source/dest, timers */
    w = CreateWindow("MCIWndClass", "",
                     WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                     0, 0, 0, 0, parent, NULL, hInst, NULL);
    dev = (UINT)SendMessage(w, MCIWNDM_GETDEVICEID, 0, 0);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessage(w, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_empty: hwnd_nz=%d dev=%u getsrc_ret=%ld "
             "src_changed=%d\r\n",
             (int)(w != NULL), dev, ret,
             rsrc.left != 77 || rsrc.top != 77 || rsrc.right != 77 || rsrc.bottom != 77);
    put(g_line);
    ret = SendMessage(w, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_empty_dst: ret=%ld dst_changed=%d\r\n",
             ret,
             rdst.left != 88 || rdst.top != 88 || rdst.right != 88 || rdst.bottom != 88);
    put(g_line);
    rsrc.left = 0; rsrc.top = 0; rsrc.right = 10; rsrc.bottom = 10;
    ret = SendMessage(w, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    ret2 = SendMessage(w, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_empty_put: src_ret=%ld dst_ret=%ld\r\n", ret, ret2);
    put(g_line);

    /* Timers: default, SETACTIVE/INACTIVE return values & 0, SETTIMERS */
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_timers_def: active=%u inactive=%u\r\n", t1, t2);
    put(g_line);
    ret = SendMessage(w, MCIWNDM_SETACTIVETIMER, 123, 0);
    ret2 = SendMessage(w, MCIWNDM_SETINACTIVETIMER, 456, 0);
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_timers_set: ret1=%ld ret2=%ld active=%u inactive=%u\r\n", ret, ret2, t1, t2);
    put(g_line);
    SendMessage(w, MCIWNDM_SETACTIVETIMER, 0, 0);
    SendMessage(w, MCIWNDM_SETINACTIVETIMER, 0, 0);
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_timers_zero: active=%u inactive=%u\r\n", t1, t2);
    put(g_line);
    ret = SendMessage(w, MCIWNDM_SETTIMERS, 150, 2500);
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_settimers: ret=%ld active=%u inactive=%u\r\n", ret, t1, t2);
    put(g_line);
    SendMessage(w, MCIWNDM_SETTIMERS, 0, 3000);
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_settimers_0_3000: active=%u inactive=%u\r\n", t1, t2);
    put(g_line);
    SendMessage(w, MCIWNDM_SETTIMERS, 222, 0);
    t1 = (UINT)SendMessage(w, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_settimers_222_0: active=%u inactive=%u\r\n", t1, t2);
    put(g_line);
    SendMessage(w, MCIWNDM_SETTIMERS, 150, 70000L);
    ret = SendMessage(w, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_settimers_70000: inactive=%ld\r\n", ret);
    put(g_line);
    DestroyWindow(w);

    /* 2. Open AVI via WM_CREATE lpParam, cross-check RECT vs MCI_WHERE */
    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.AVI");
    dev = (UINT)SendMessage(w2, MCIWNDM_GETDEVICEID, 0, 0);
    GetClientRect(w2, &rc);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessage(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_create_avi: hwnd_nz=%d dev_nz=%d cli=%d,%d getsrc_ret=%ld src=%d,%d,%d,%d\r\n",
             (int)(w2 != NULL), (int)(dev != 0), rc.right, rc.bottom,
             ret, rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
    put(g_line);
    ret = SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_create_avi_dst: ret=%ld dst=%d,%d,%d,%d\r\n",
             ret, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);

    MoveWindow(w2, 0, 0, 32, 24, FALSE);
    ret = SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_after_move_dst: ret=%ld dst=%d,%d,%d,%d\r\n",
             ret, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);

    rdst.left = 1; rdst.top = 2; rdst.right = 17; rdst.bottom = 14;
    ret = SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_put_dst: ret=%ld\r\n", ret);
    put(g_line);
    memset(&rp, 0, sizeof(rp));
    merr = mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)(LPVOID)&rp);
    wsprintf(g_line, "w16_mci_where_dst: err=%lu xywh=%d,%d,%d,%d\r\n",
             merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
    put(g_line);
    rdst.left = rdst.top = rdst.right = rdst.bottom = 0;
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_after_put_dst: dst=%d,%d,%d,%d\r\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);

    /* MoveWindow after PUT_DEST */
    MoveWindow(w2, 0, 0, 40, 30, FALSE);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_move_after_put_dst: dst=%d,%d,%d,%d\r\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);

    rsrc.left = 2; rsrc.top = 2; rsrc.right = 10; rsrc.bottom = 8;
    ret = SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_put_src: ret=%ld\r\n", ret);
    put(g_line);
    memset(&rp, 0, sizeof(rp));
    merr = mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_SOURCE, (DWORD)(LPVOID)&rp);
    wsprintf(g_line, "w16_mci_where_src: err=%lu xywh=%d,%d,%d,%d\r\n",
             merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
    put(g_line);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 0;
    SendMessage(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    GetClientRect(w2, &rc);
    wsprintf(g_line, "w16_after_put_src: src=%d,%d,%d,%d cli=%d,%d\r\n",
             rsrc.left, rsrc.top, rsrc.right, rsrc.bottom, rc.right, rc.bottom);
    put(g_line);

    /* Non-positive rects & range checks: compare direct MCI_PUT vs MCIWNDM_PUT_SOURCE/PUT_DEST */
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
            SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
            SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);

            memset(&rp, 0, sizeof(rp));
            rp.rc.left = cases[ci].l; rp.rc.top = cases[ci].t;
            rp.rc.right = cases[ci].r - cases[ci].l;
            rp.rc.bottom = cases[ci].b - cases[ci].t;
            merr = mciSendCommand(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_SOURCE, (DWORD)(LPVOID)&rp);
            memset(&rp, 0, sizeof(rp));
            mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_SOURCE, (DWORD)(LPVOID)&rp);
            wsprintf(g_line, "w16_mciput_src_%s: err=%lu xywh=%d,%d,%d,%d\r\n",
                     (LPSTR)cases[ci].name, merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
            put(g_line);

            memset(&rp, 0, sizeof(rp));
            rp.rc.left = cases[ci].l; rp.rc.top = cases[ci].t;
            rp.rc.right = cases[ci].r - cases[ci].l;
            rp.rc.bottom = cases[ci].b - cases[ci].t;
            merr = mciSendCommand(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_DEST, (DWORD)(LPVOID)&rp);
            memset(&rp, 0, sizeof(rp));
            mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)(LPVOID)&rp);
            wsprintf(g_line, "w16_mciput_dst_%s: err=%lu xywh=%d,%d,%d,%d\r\n",
                     (LPSTR)cases[ci].name, merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
            put(g_line);

            rsrc.left = 0; rsrc.top = 0; rsrc.right = 6; rsrc.bottom = 4;
            rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 20;
            SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
            SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
            rsrc.left = cases[ci].l; rsrc.top = cases[ci].t;
            rsrc.right = cases[ci].r; rsrc.bottom = cases[ci].b;
            ret = SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
            ret2 = SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rsrc);
            SendMessage(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
            SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
            wsprintf(g_line, "w16_wndput_%s: sret=%ld dret=%ld src=%d,%d,%d,%d dst=%d,%d,%d,%d\r\n",
                     (LPSTR)cases[ci].name, ret, ret2,
                     rsrc.left, rsrc.top, rsrc.right, rsrc.bottom,
                     rdst.left, rdst.top, rdst.right, rdst.bottom);
            put(g_line);
        }
        MoveWindow(w2, 0, 0, 44, 34, FALSE);
        memset(&rp, 0, sizeof(rp));
        rp.rc.left = 2; rp.rc.top = 2; rp.rc.right = -1; rp.rc.bottom = -1;
        merr = mciSendCommand(dev, MCI_PUT, MCI_DGV_RECT | MCI_DGV_PUT_DEST, (DWORD)(LPVOID)&rp);
        memset(&rp, 0, sizeof(rp));
        mciSendCommand(dev, MCI_WHERE, MCI_DGV_WHERE_DEST, (DWORD)(LPVOID)&rp);
        wsprintf(g_line, "w16_mciput_dst_after_move: err=%lu xywh=%d,%d,%d,%d\r\n",
                 merr, rp.rc.left, rp.rc.top, rp.rc.right, rp.rc.bottom);
        put(g_line);
    }

    /* Timer persistence across MCI_CLOSE (both active and inactive) */
    SendMessage(w2, MCIWNDM_SETACTIVETIMER, 333, 0);
    SendMessage(w2, MCIWNDM_SETINACTIVETIMER, 444, 0);
    SendMessage(w2, MCI_CLOSE, 0, 0);
    t1 = (UINT)SendMessage(w2, MCIWNDM_GETACTIVETIMER, 0, 0);
    t2 = (UINT)SendMessage(w2, MCIWNDM_GETINACTIVETIMER, 0, 0);
    wsprintf(g_line, "w16_timer_after_close: active=%u inactive=%u\r\n", t1, t2);
    put(g_line);
    DestroyWindow(w2);

    /* WS_BORDER autosize + MCIWNDM_SETZOOM(200) */
    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_BORDER | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.AVI");
    GetClientRect(w2, &rc);
    GetWindowRect(w2, &rdst);
    wsprintf(g_line, "w16_border_avi: cli=%d,%d win=%d,%d\r\n",
             rc.right, rc.bottom, rdst.right - rdst.left, rdst.bottom - rdst.top);
    put(g_line);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w2, &rc);
    GetWindowRect(w2, &rdst);
    wsprintf(g_line, "w16_border_zoom200: cli=%d,%d win=%d,%d\r\n",
             rc.right, rc.bottom, rdst.right - rdst.left, rdst.bottom - rdst.top);
    put(g_line);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 50);
    GetClientRect(w2, &rc);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_border_zoom50: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 100);
    rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 10;
    SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 100);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_samesize_zoom100: dst=%d,%d,%d,%d\r\n",
             rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    DestroyWindow(w2);

    /* MCIWNDF_NOAUTOSIZEMOVIE: open -> MoveWindow, PUT_DEST -> MoveWindow, zoom != 100 */
    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.AVI");
    MoveWindow(w2, 0, 0, 40, 30, FALSE);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosizemovie_move1: dst=%d,%d,%d,%d\r\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    rdst.left = 1; rdst.top = 2; rdst.right = 17; rdst.bottom = 14;
    SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
    MoveWindow(w2, 0, 0, 50, 40, FALSE);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosizemovie_move2: dst=%d,%d,%d,%d\r\n", rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w2, &rc);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosizemovie_zoom200_after: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    rdst.left = 1; rdst.top = 2; rdst.right = 26; rdst.bottom = 10;
    SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 200);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosizemovie_samesize_zoom200: dst=%d,%d,%d,%d\r\n",
             rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    DestroyWindow(w2);

    /* MCIWNDF_NOAUTOSIZEMOVIE: SETZOOM(200) before Win16 MCI_OPEN (0x0803) */
    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, NULL);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 200);
    SendMessage(w2, MCI_OPEN, 0, (LPARAM)(LPSTR)"C:\\PRB\\T.AVI");
    GetClientRect(w2, &rc);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosizemovie_zoom200_before: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    DestroyWindow(w2);

    /* Wide 160x2 AVI autosize (100% and 50%) and non-video WAV GET/PUT source+dest */
    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\W.AVI");
    GetClientRect(w2, &rc);
    wsprintf(g_line, "w16_wide_avi: cli=%d,%d\r\n", rc.right, rc.bottom);
    put(g_line);
    SendMessage(w2, MCIWNDM_SETZOOM, 0, 50);
    GetClientRect(w2, &rc);
    SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_wide_avi_zoom50: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    /* Check whether zoom uses the cropped source or the full AVI. */
    rsrc.left = 0;
    rsrc.top = 0;
    rsrc.right = 80;
    rsrc.bottom = 2;
    ret = SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_crop_put: ret=%ld\r\n", ret);
    put(g_line);
    {
        int zoom;
        for (zoom = 200; zoom >= 100; zoom -= 100) {
            SendMessage(w2, MCIWNDM_SETZOOM, 0, zoom);
            GetClientRect(w2, &rc);
            SendMessage(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
            SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
            wsprintf(g_line,
                     "w16_crop_zoom%d: cli=%d,%d dst=%d,%d,%d,%d "
                     "src=%d,%d,%d,%d\r\n",
                     zoom, rc.right, rc.bottom,
                     rdst.left, rdst.top, rdst.right, rdst.bottom,
                     rsrc.left, rsrc.top, rsrc.right, rsrc.bottom);
            put(g_line);
        }
    }
    DestroyWindow(w2);

    w2 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.WAV");
    dev = (UINT)SendMessage(w2, MCIWNDM_GETDEVICEID, 0, 0);
    rsrc.left = rsrc.top = rsrc.right = rsrc.bottom = 77;
    rdst.left = rdst.top = rdst.right = rdst.bottom = 88;
    ret = SendMessage(w2, MCIWNDM_GET_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    ret2 = SendMessage(w2, MCIWNDM_PUT_SOURCE, 0, (LPARAM)(LPRECT)&rsrc);
    wsprintf(g_line, "w16_wav_src: dev_nz=%d getsrc=%ld src=%d,%d,%d,%d putsrc=%ld\r\n",
             (int)(dev != 0), ret, rsrc.left, rsrc.top, rsrc.right, rsrc.bottom, ret2);
    put(g_line);
    ret = SendMessage(w2, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    ret2 = SendMessage(w2, MCIWNDM_PUT_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_wav_dst: getdst=%ld dst=%d,%d,%d,%d putdst=%ld\r\n",
             ret, rdst.left, rdst.top, rdst.right, rdst.bottom, ret2);
    put(g_line);
    DestroyWindow(w2);

    /* 3. Missing file, empty string, and NOAUTOSIZEWINDOW */
    w3 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"C:\\PRB\\NOPE.AVI");
    dev = (UINT)SendMessage(w3, MCIWNDM_GETDEVICEID, 0, 0);
    wsprintf(g_line, "w16_create_missing: hwnd_nz=%d dev=%u\r\n", (int)(w3 != NULL), dev);
    put(g_line);
    if (w3) DestroyWindow(w3);

    w4 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 0, 0, parent, NULL, hInst, (LPSTR)"");
    dev = (UINT)SendMessage(w4, MCIWNDM_GETDEVICEID, 0, 0);
    wsprintf(g_line, "w16_create_emptystr: hwnd_nz=%d dev=%u\r\n", (int)(w4 != NULL), dev);
    put(g_line);
    if (w4) DestroyWindow(w4);

    w5 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEWINDOW | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 20, 20, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.AVI");
    GetClientRect(w5, &rc);
    SendMessage(w5, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosize: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    SendMessage(w5, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w5, &rc);
    SendMessage(w5, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosize_zoom200: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    if (w5) DestroyWindow(w5);

    w5 = CreateWindow("MCIWndClass", "",
                      WS_CHILD | WS_CLIPSIBLINGS | MCIWNDF_NOAUTOSIZEWINDOW | MCIWNDF_NOAUTOSIZEMOVIE | MCIWNDF_NOPLAYBAR | MCIWNDF_NOMENU | MCIWNDF_NOERRORDLG,
                      0, 0, 20, 20, parent, NULL, hInst, (LPSTR)"C:\\PRB\\T.AVI");
    GetClientRect(w5, &rc);
    SendMessage(w5, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosize_both: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    MoveWindow(w5, 0, 0, 40, 30, FALSE);
    SendMessage(w5, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosize_both_move: dst=%d,%d,%d,%d\r\n",
             rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    SendMessage(w5, MCIWNDM_SETZOOM, 0, 200);
    GetClientRect(w5, &rc);
    SendMessage(w5, MCIWNDM_GET_DEST, 0, (LPARAM)(LPRECT)&rdst);
    wsprintf(g_line, "w16_noautosize_both_zoom200: cli=%d,%d dst=%d,%d,%d,%d\r\n",
             rc.right, rc.bottom, rdst.left, rdst.top, rdst.right, rdst.bottom);
    put(g_line);
    if (w5) DestroyWindow(w5);

    DestroyWindow(parent);
    FreeLibrary(hMsv);
    put("done\r\n");
    _lclose(g_hf);
#ifdef RUN_WIN32_PROBE
    WinExec("C:\\PRB\\PRBMCI32.EXE", SW_SHOWNORMAL);
#endif
    return 0;
}
