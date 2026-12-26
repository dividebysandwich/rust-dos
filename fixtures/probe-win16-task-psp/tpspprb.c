/* Parent Win16 probe program (TPSPPRB.EXE) for probe-win16-task-psp.
 * Holds WING.DLL resident across child exit, creates negative-control blocks
 * and a parent WinG bitmap, runs C:\PRB\TPSPCHD.EXE, waits until the child
 * task exits, then checks GlobalSize, GlobalHandle, TOOLHELP.GlobalEntryHandle,
 * GetObject, WinGGetDIBPointer, and DeleteObject on every block/bitmap.
 * Logs normalized symbolic results to C:\PRB\TPSPPRB.TXT and ends with "done".
 *
 * Core claims rely on docs/real-behaviour.md categories 1-5; VERR/LSL/
 * GetSelectorLimit/IsBadReadPtr serve strictly as diagnostic safety guards
 * (86Box remains the primary reference for segment/fault behaviour).
 */
#define STRICT
#include <windows.h>
#include <stdio.h>
#include <string.h>

#pragma pack(push, 1)
typedef struct {
    DWORD dwSize;
    DWORD dwAddress;
    DWORD dwBlockSize;
    HGLOBAL hBlock;
    WORD wcLock;
    WORD wcPageLock;
    WORD wFlags;
    BOOL wcHeapPresent;
    HGLOBAL hOwner;
    WORD wType;
    WORD wData;
    DWORD dwNext;
    DWORD dwNextAlt;
} PRB_GLOBALENTRY;
#pragma pack(pop)

typedef char check_ge_size[sizeof(PRB_GLOBALENTRY) == 36 ? 1 : -1];

typedef void (WINAPI *FarSetOwnerFn)(HGLOBAL, WORD);
typedef BOOL (WINAPI *GlobalEntryHandleFn)(PRB_GLOBALENTRY FAR *, HGLOBAL);
typedef DWORD (WINAPI *GetSelectorLimitFn)(WORD);
typedef BOOL (WINAPI *IsBadReadPtrFn)(const void FAR *, UINT);
typedef HDC (WINAPI *WinGCreateDCFn)(void);
typedef HBITMAP (WINAPI *WinGCreateBitmapFn)(HDC, BITMAPINFO FAR *, void FAR *FAR *);
typedef void FAR *(WINAPI *WinGGetDIBPointerFn)(HBITMAP, BITMAPINFO FAR *);

#define MK_FARPTR(sel, off) ((void FAR *)((((DWORD)(WORD)(sel)) << 16) | (WORD)(off)))

/* 286 protected-mode selector checks (diagnostic guards alongside API checks). */
static WORD sel_verr(WORD sel);
#pragma aux sel_verr = \
    0x33 0xD2 \
    0x0F 0x00 0xE0 \
    0x75 0x01 \
    0x42 \
    parm [ax] value [dx] modify [dx];

static WORD sel_lsl_ok(WORD sel);
#pragma aux sel_lsl_ok = \
    0x33 0xC9 \
    0x0F 0x03 0xD0 \
    0x75 0x01 \
    0x41 \
    parm [ax] value [cx] modify [cx dx];

static WORD sel_lsl_lim(WORD sel);
#pragma aux sel_lsl_lim = \
    0x33 0xD2 \
    0x0F 0x03 0xD0 \
    0x74 0x02 \
    0x33 0xD2 \
    parm [ax] value [dx] modify [dx];

#define GF_PDB_OWNER 0x0100

#define OWN_ZERO       0
#define OWN_CHILD_TASK 1
#define OWN_PAR_TASK   2
#define OWN_CHILD_PDB  3
#define OWN_PAR_PDB    4
#define OWN_CHILD_MOD  5
#define OWN_WING_MOD   6
#define OWN_OTHER      7

static HFILE out;
static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} bmi, got;

static BYTE dib2_buf[128];

static char log_path[] = "C:\\PRB\\TPSPPRB.TXT";
static BOOL log_started = FALSE;

static void say(const char *s) {
    OFSTRUCT of;
    HFILE f;
    _fmemset(&of, 0, sizeof(of));
    if (!log_started) {
        f = OpenFile(log_path, &of, OF_CREATE | OF_WRITE);
        log_started = TRUE;
    } else {
        f = OpenFile(log_path, &of, OF_WRITE);
        if (f != HFILE_ERROR) _llseek(f, 0L, 2);
    }
    if (f != HFILE_ERROR) {
        _lwrite(f, (LPCSTR)s, lstrlen(s));
        _lwrite(f, "\r\n", 2);
        _lclose(f);
    }
    (void)out;
}

static const char *owner_name(WORD cls) {
    switch (cls) {
    case OWN_ZERO:       return "zero";
    case OWN_CHILD_TASK: return "child_task";
    case OWN_PAR_TASK:   return "parent_task";
    case OWN_CHILD_PDB:  return "child_pdb";
    case OWN_PAR_PDB:    return "parent_pdb";
    case OWN_CHILD_MOD:  return "child_mod";
    case OWN_WING_MOD:   return "wing_mod";
    default:             return "other";
    }
}

static WORD classify_owner(WORD owner, WORD chd_task, WORD par_task,
                           WORD chd_pdb, WORD par_pdb, WORD chd_mod, WORD wing_mod) {
    if (owner == 0) return OWN_ZERO;
    if (chd_task && owner == chd_task) return OWN_CHILD_TASK;
    if (par_task && owner == par_task) return OWN_PAR_TASK;
    if (chd_pdb && owner == chd_pdb) return OWN_CHILD_PDB;
    if (par_pdb && owner == par_pdb) return OWN_PAR_PDB;
    if (chd_mod && owner == chd_mod) return OWN_CHILD_MOD;
    if (wing_mod && owner == wing_mod) return OWN_WING_MOD;
    return OWN_OTHER;
}

static void log_before(const char *label, WORD packed) {
    char line[160];
    sprintf(line, "before %s: found=%u gf_pdb=%u owner=%s size_nz=%u",
            label,
            (packed & 0x0001) ? 1U : 0U,
            (packed & 0x0002) ? 1U : 0U,
            owner_name((WORD)((packed >> 4) & 0x0F)),
            (packed & 0x0100) ? 1U : 0U);
    say(line);
}

static void log_after(const char *label, HGLOBAL h, GlobalEntryHandleFn entry_fn,
                      WORD chd_task, WORD par_task, WORD chd_pdb,
                      WORD par_pdb, WORD chd_mod, WORD wing_mod) {
    char line[200];
    DWORD gsz = h ? GlobalSize(h) : 0;
    DWORD gh = h ? GlobalHandle((WORD)h) : 0;
    PRB_GLOBALENTRY ge;
    BOOL found = FALSE;
    WORD gf_pdb = 0;
    WORD cls = OWN_ZERO;
    DWORD esz = 0;
    if (entry_fn && h) {
        _fmemset(&ge, 0, sizeof(ge));
        ge.dwSize = sizeof(ge);
        found = entry_fn(&ge, h);
        if (found) {
            gf_pdb = (ge.wFlags & GF_PDB_OWNER) ? 1U : 0U;
            cls = classify_owner((WORD)ge.hOwner, chd_task, par_task, chd_pdb,
                                 par_pdb, chd_mod, wing_mod);
            esz = ge.dwBlockSize;
        }
    }
    sprintf(line,
            "after %s: nonzero=%u gsize=%lu ghandle_nz=%u entry=%u gf_pdb=%u owner=%s esize=%lu",
            label, h ? 1U : 0U, gsz, gh ? 1U : 0U,
            found ? 1U : 0U, gf_pdb, owner_name(cls), esz);
    say(line);
}

static void log_sel_check(const char *label, WORD sel,
                          GetSelectorLimitFn gsel_fn,
                          IsBadReadPtrFn bad_rd_fn,
                          WORD *out_verr, WORD *out_bad_rd) {
    char line[200];
    WORD v = sel ? sel_verr(sel) : 0;
    WORD lok = sel ? sel_lsl_ok(sel) : 0;
    WORD llim = sel ? sel_lsl_lim(sel) : 0;
    DWORD glim = (gsel_fn && sel) ? gsel_fn(sel) : 0UL;
    WORD brd = (bad_rd_fn && sel) ? (bad_rd_fn(MK_FARPTR(sel, 0), 4) ? 1U : 0U) : 1U;
    sprintf(line,
            "sel_check %s: verr=%u lsl_ok=%u lsl_lim=%u gsel_lim=%lu bad_rd=%u",
            label, v ? 1U : 0U, lok ? 1U : 0U, llim, glim, brd ? 1U : 0U);
    say(line);
    if (out_verr) *out_verr = v;
    if (out_bad_rd) *out_bad_rd = brd;
}

static BOOL chd_msg_seen = FALSE;

LRESULT CALLBACK _export WndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_USER + 1) {
        chd_msg_seen = TRUE;
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void pump_once(void) {
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
    Yield();
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    WNDCLASS wc;
    HWND hwnd;
    HMODULE kernel, th, wing;
    FarSetOwnerFn far_set_owner = NULL;
    GlobalEntryHandleFn entry_fn = NULL;
    GetSelectorLimitFn gsel_fn = NULL;
    IsBadReadPtrFn bad_rd_fn = NULL;
    WinGCreateDCFn wing_dc_fn = NULL;
    WinGCreateBitmapFn wing_bm_fn = NULL;
    WinGGetDIBPointerFn wing_ptr_fn = NULL;
    WORD par_task, par_pdb, wing_mod = 0;
    WORD chd_task = 0, chd_pdb = 0, chd_mod = 0;
    HGLOBAL par_norm, par_pdb_fix;
    HDC par_dc = 0, par_dc_del = 0;
    HBITMAP par_hbm = 0, par_hbm_nodc = 0;
    void FAR *par_bits = NULL;
    void FAR *par_bits_nodc = NULL;
    WORD par_wsel = 0, par_wsel_nodc = 0;
    UINT exec_ret;
    unsigned int i, waited = 0;
    DWORD wait_from;
    BOOL exited = FALSE;
    OFSTRUCT of;
    char line[200];
    HGLOBAL h_norm, h_pdb_fix, h_pdb_fix2, h_pdb_mov, h_task, h_to_par, h_dde;
    HBITMAP chd_hbm, chd_hbm2;
    WORD chd_wsel, chd_wsel2, chd_go1_same;
    WORD wing_use_before = 0, wing_use_during = 0, wing_use_after = 0;
    (void)prev;
    (void)cmd;
    (void)show;

    _fmemset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = WndProc;
    wc.hInstance = inst;
    wc.lpszClassName = "TpspPrbWnd";
    RegisterClass(&wc);

    hwnd = CreateWindow("TpspPrbWnd", "TPSPPRB", WS_OVERLAPPEDWINDOW,
                        0, 0, 100, 100, NULL, NULL, inst, NULL);
    if (!hwnd) return 1;

    par_task = (WORD)GetCurrentTask();
    par_pdb  = (WORD)GetCurrentPDB();

    kernel = GetModuleHandle("KERNEL");
    if (kernel) {
        far_set_owner = (FarSetOwnerFn)GetProcAddress(kernel, MAKEINTRESOURCE(403));
        gsel_fn       = (GetSelectorLimitFn)GetProcAddress(kernel, MAKEINTRESOURCE(188));
        bad_rd_fn     = (IsBadReadPtrFn)GetProcAddress(kernel, MAKEINTRESOURCE(334));
    }
    th = LoadLibrary("TOOLHELP.DLL");
    if ((WORD)th >= 32) {
        entry_fn = (GlobalEntryHandleFn)GetProcAddress(th, "GLOBALENTRYHANDLE");
        if (!entry_fn) {
            entry_fn = (GlobalEntryHandleFn)GetProcAddress(th, "GlobalEntryHandle");
        }
        if (!entry_fn) {
            entry_fn = (GlobalEntryHandleFn)GetProcAddress(th, MAKEINTRESOURCE(54));
        }
    } else {
        th = 0;
    }

    /* Hold WING.DLL loaded across child exit to isolate task exit from
     * DLL unload. */
    wing = LoadLibrary("WING.DLL");
    if ((WORD)wing >= 32) {
        wing_mod = (WORD)GetModuleHandle("WING");
        wing_use_before = wing_mod ? GetModuleUsage((HMODULE)wing_mod) : 0;
        wing_dc_fn  = (WinGCreateDCFn)GetProcAddress(wing, MAKEINTRESOURCE(1001));
        wing_bm_fn  = (WinGCreateBitmapFn)GetProcAddress(wing, MAKEINTRESOURCE(1003));
        wing_ptr_fn = (WinGGetDIBPointerFn)GetProcAddress(wing, MAKEINTRESOURCE(1004));
        if (wing_dc_fn && wing_bm_fn) {
            par_dc = wing_dc_fn();
            if (par_dc) {
                _fmemset(&bmi, 0, sizeof(bmi));
                bmi.h.biSize = sizeof(BITMAPINFOHEADER);
                bmi.h.biWidth = 37;
                bmi.h.biHeight = 5;
                bmi.h.biPlanes = 1;
                bmi.h.biBitCount = 8;
                bmi.h.biCompression = BI_RGB;
                bmi.h.biClrUsed = 2;
                bmi.colors[1].rgbRed = 255;
                bmi.colors[1].rgbGreen = 255;
                bmi.colors[1].rgbBlue = 255;
                par_hbm = wing_bm_fn(par_dc, (BITMAPINFO FAR *)&bmi, &par_bits);
                if (par_bits) par_wsel = SELECTOROF(par_bits);
            }
            /* Symmetric parent control: delete WinG DC immediately, matching child. */
            par_dc_del = wing_dc_fn();
            if (par_dc_del) {
                par_hbm_nodc = wing_bm_fn(par_dc_del, (BITMAPINFO FAR *)&bmi, &par_bits_nodc);
                if (par_bits_nodc) par_wsel_nodc = SELECTOROF(par_bits_nodc);
                DeleteDC(par_dc_del);
                par_dc_del = 0;
            }
        }
    } else {
        wing = 0;
    }

    par_norm = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 0x1C00);
    par_pdb_fix = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 0x1E00);
    if (far_set_owner && par_pdb_fix) {
        far_set_owner(par_pdb_fix, par_pdb);
    }

    SetProp(hwnd, "par_task", (HANDLE)par_task);
    SetProp(hwnd, "par_pdb",  (HANDLE)par_pdb);
    SetProp(hwnd, "wing_mod", (HANDLE)wing_mod);

    exec_ret = WinExec("C:\\PRB\\TPSPCHD.EXE", SW_SHOWNORMAL);

    /* Wait on our own posted WM_USER+1 (or chd_done prop) and child exit,
     * for up to 20 s: IsTask can stay TRUE for thousands of polls after the
     * child's module is gone. */
    wait_from = GetTickCount();
    for (i = 0; GetTickCount() - wait_from < 20000UL; i++) {
        MSG msg;
        waited = 1;
        if (!chd_msg_seen && !GetProp(hwnd, "chd_done")) {
            if (GetMessage(&msg, NULL, 0, 0)) {
                TranslateMessage(&msg);
                DispatchMessage(&msg);
            }
        } else {
            pump_once();
        }
        if (GetProp(hwnd, "chd_done")) {
            chd_task = (WORD)GetProp(hwnd, "chd_task");
            chd_mod  = (WORD)GetProp(hwnd, "chd_mod");
            if (!IsTask((HTASK)chd_task)) {
                exited = TRUE;
                break;
            }
        }
    }

    out = 0;
    _fmemset(&of, 0, sizeof(of));
    wing_use_during = (WORD)GetProp(hwnd, "chd_wing_use");
    wing_use_after = wing_mod ? GetModuleUsage((HMODULE)wing_mod) : 0;
    sprintf(line, "version %08lX", GetVersion());
    say(line);
    sprintf(line, "setup: par_fso=%u toolhelp=%u wing_parent=%u par_hbm=%u par_wsel=%u wing_use=%u/%u/%u",
            far_set_owner ? 1U : 0U, entry_fn ? 1U : 0U,
            wing ? 1U : 0U, par_hbm ? 1U : 0U, par_wsel ? 1U : 0U,
            wing_use_before, wing_use_during, wing_use_after);
    say(line);
    sprintf(line, "child_run: exec_ok=%u chd_done=%u exited=%u polled=%u is_task=%u mod_use=%u chd_fso=%u chd_wing=%u",
            exec_ret >= 32 ? 1U : 0U, GetProp(hwnd, "chd_done") ? 1U : 0U,
            exited ? 1U : 0U, waited,
            chd_task ? (IsTask((HTASK)chd_task) ? 1U : 0U) : 0U,
            chd_mod ? (unsigned)GetModuleUsage((HMODULE)chd_mod) : 0U,
            GetProp(hwnd, "chd_fso") ? 1U : 0U,
            GetProp(hwnd, "chd_wing_ok") ? 1U : 0U);
    say(line);

    chd_task = (WORD)GetProp(hwnd, "chd_task");
    chd_pdb  = (WORD)GetProp(hwnd, "chd_pdb");
    chd_mod  = (WORD)GetProp(hwnd, "chd_mod");
    if (!wing_mod) wing_mod = (WORD)GetProp(hwnd, "chd_wing_m");

    sprintf(line, "alias_check: chd_task_eq_par=%u chd_pdb_eq_par=%u chd_task_eq_chd_pdb=%u chd_hbm_nz=%u chd_wsel_nz=%u chd_hbm2_nz=%u chd_wsel2_nz=%u",
            (chd_task && chd_task == par_task) ? 1U : 0U,
            (chd_pdb && chd_pdb == par_pdb) ? 1U : 0U,
            (chd_task && chd_task == chd_pdb) ? 1U : 0U,
            GetProp(hwnd, "chd_hbm") ? 1U : 0U,
            GetProp(hwnd, "chd_wsel") ? 1U : 0U,
            GetProp(hwnd, "chd_hbm2") ? 1U : 0U,
            GetProp(hwnd, "chd_wsel2") ? 1U : 0U);
    say(line);

    log_before("h_norm",     (WORD)GetProp(hwnd, "p_norm"));
    log_before("h_pdb_fix",  (WORD)GetProp(hwnd, "p_pdb_fix"));
    log_before("h_pdb_fix2", (WORD)GetProp(hwnd, "p_pdb_fix2"));
    log_before("h_pdb_mov",  (WORD)GetProp(hwnd, "p_pdb_mov"));
    log_before("h_task",     (WORD)GetProp(hwnd, "p_task"));
    log_before("h_to_par",   (WORD)GetProp(hwnd, "p_to_par"));
    log_before("h_dde",      (WORD)GetProp(hwnd, "p_dde"));
    log_before("chd_wsel",   (WORD)GetProp(hwnd, "p_wing"));

    h_norm       = (HGLOBAL)GetProp(hwnd, "h_norm");
    h_pdb_fix    = (HGLOBAL)GetProp(hwnd, "h_pdb_fix");
    h_pdb_fix2   = (HGLOBAL)GetProp(hwnd, "h_pdb_fix2");
    h_pdb_mov    = (HGLOBAL)GetProp(hwnd, "h_pdb_mov");
    h_task       = (HGLOBAL)GetProp(hwnd, "h_task");
    h_to_par     = (HGLOBAL)GetProp(hwnd, "h_to_par");
    h_dde        = (HGLOBAL)GetProp(hwnd, "h_dde");
    chd_hbm      = (HBITMAP)GetProp(hwnd, "chd_hbm");
    chd_wsel     = (WORD)GetProp(hwnd, "chd_wsel");
    chd_go1_same = (WORD)GetProp(hwnd, "chd_go1_same");
    chd_hbm2     = (HBITMAP)GetProp(hwnd, "chd_hbm2");
    chd_wsel2    = (WORD)GetProp(hwnd, "chd_wsel2");

    say("mark: after_h_norm");
    log_after("h_norm",     h_norm,     entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    say("mark: after_h_pdb_fix");
    log_after("h_pdb_fix",  h_pdb_fix,  entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    say("mark: after_h_pdb_fix2");
    log_after("h_pdb_fix2", h_pdb_fix2, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    say("mark: after_h_pdb_mov");
    log_after("h_pdb_mov",  h_pdb_mov,  entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    say("mark: after_h_to_par");
    log_after("h_to_par",   h_to_par,   entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    if (h_to_par && GlobalSize(h_to_par) == 0x1800) {
        BYTE FAR *tp = (BYTE FAR *)GlobalLock(h_to_par);
        if (tp) {
            sprintf(line, "h_to_par_bytes: px=%02X%02X", (unsigned)tp[0], (unsigned)tp[1]);
            say(line);
            GlobalUnlock(h_to_par);
        }
    }
    say("mark: after_h_dde");
    log_after("h_dde",      h_dde,      entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);

    /* Negative controls owned by surviving parent. */
    log_after("neg_par_norm",    par_norm,    entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    log_after("neg_par_pdb_fix", par_pdb_fix, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    if (par_hbm) {
        BITMAP bm;
        int nobj;
        _fmemset(&bm, 0, sizeof(bm));
        nobj = GetObject(par_hbm, 14, &bm);
        sprintf(line, "neg_par_hbm: getobj=%d", nobj);
        say(line);
        log_after("neg_par_wsel", (HGLOBAL)par_wsel, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    }
    if (par_hbm_nodc) {
        BITMAP bm;
        int nobj;
        _fmemset(&bm, 0, sizeof(bm));
        nobj = GetObject(par_hbm_nodc, 14, &bm);
        sprintf(line, "neg_par_hbm_nodc: getobj=%d", nobj);
        say(line);
        log_after("neg_par_wsel_nodc", (HGLOBAL)par_wsel_nodc, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    }

    /* Child WinG bitmap and selector lifetime checks. */
    if (chd_hbm || chd_wsel) {
        BITMAP bm;
        int nobj;
        void FAR *p = NULL;
        WORD new_sel = 0, go_sel = 0, go_off = 0;
        BOOL del_ok = FALSE;
        HGLOBAL pad[16];
        unsigned int k, ok_count = 0, hit_wsel1 = 0, hit_wsel2 = 0;

        /* Claim 16 small fixed blocks before inspecting WinG selectors to
         * rule out LIFO selector-reuse coincidence across child exit. */
        for (k = 0; k < 16U; k++) {
            pad[k] = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 32);
            if (pad[k]) {
                ok_count++;
                if (chd_wsel && (WORD)pad[k] == chd_wsel) hit_wsel1++;
                if (chd_wsel2 && (WORD)pad[k] == chd_wsel2) hit_wsel2++;
            }
        }
        sprintf(line, "pad_alloc: ok_count=%u hit_wsel1=%u hit_wsel2=%u",
                ok_count, hit_wsel1, hit_wsel2);
        say(line);

        log_after("chd_wsel", (HGLOBAL)chd_wsel, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
        _fmemset(&bm, 0, sizeof(bm));
        nobj = chd_hbm ? GetObject(chd_hbm, 14, &bm) : 0;
        go_sel = bm.bmBits ? SELECTOROF(bm.bmBits) : 0;
        go_off = bm.bmBits ? OFFSETOF(bm.bmBits) : 0;
        sprintf(line, "chd_hbm: getobj=%d chd_go1_same=%u bm_bits_nz=%u bm_bits_same_sel=%u bm_bits_off=%u",
                nobj, chd_go1_same ? 1U : 0U, bm.bmBits ? 1U : 0U,
                (go_sel && go_sel == chd_wsel) ? 1U : 0U, go_off);
        say(line);
        if (wing_ptr_fn && chd_hbm) {
            unsigned int px0 = 0, px1 = 0, px2 = 0, px3 = 0;
            say("mark: before_chd_dibptr");
            _fmemset(&got, 0x55, sizeof(got));
            p = wing_ptr_fn(chd_hbm, (BITMAPINFO FAR *)&got);
            new_sel = p ? SELECTOROF(p) : 0;
            if (p) {
                BYTE FAR *bp = (BYTE FAR *)p;
                px0 = bp[0];
                px1 = bp[1];
                px2 = bp[2];
                px3 = bp[3];
            }
            sprintf(line, "chd_dibptr: nonzero=%u same_sel=%u same_as_getobj=%u bi_size=%ld w=%ld h=%ld px=%02X%02X%02X%02X",
                    p ? 1U : 0U,
                    (new_sel && new_sel == chd_wsel) ? 1U : 0U,
                    (new_sel && go_sel && new_sel == go_sel) ? 1U : 0U,
                    got.h.biSize, got.h.biWidth, got.h.biHeight,
                    px0, px1, px2, px3);
            say(line);
            if (new_sel) {
                log_after("chd_dibptr_sel", (HGLOBAL)new_sel, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
            }
        }
        if (chd_hbm) {
            say("mark: before_chd_delete");
            del_ok = DeleteObject(chd_hbm);
            sprintf(line, "chd_delete: ok=%u", del_ok ? 1U : 0U);
            say(line);
            _fmemset(&bm, 0, sizeof(bm));
            nobj = GetObject(chd_hbm, 14, &bm);
            sprintf(line, "chd_hbm_postdel: getobj=%d", nobj);
            say(line);
            if (new_sel) {
                log_after("chd_dibptr_sel_postdel", (HGLOBAL)new_sel, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
            }
            if (chd_wsel && chd_wsel != new_sel) {
                log_after("chd_wsel_postdel", (HGLOBAL)chd_wsel, entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
            }
            if (wing_ptr_fn) {
                say("mark: before_chd_dibptr_postdel");
                _fmemset(&got, 0x55, sizeof(got));
                p = wing_ptr_fn(chd_hbm, (BITMAPINFO FAR *)&got);
                sprintf(line, "chd_dibptr_postdel: nonzero=%u bi_size=%ld",
                        p ? 1U : 0U, got.h.biSize);
                say(line);
            }
        }
        for (k = 0; k < 16U; k++) {
            if (pad[k]) GlobalFree(pad[k]);
        }
    } else {
        say("chd_wing: skipped_no_bitmap");
    }

    /* Check h_task last because Win98SE may fault inspecting it if freed/corrupt. */
    say("mark: after_h_task");
    log_after("h_task",    h_task,    entry_fn, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    if (h_task && GlobalSize(h_task) == 0x1600) {
        BYTE FAR *tk = (BYTE FAR *)GlobalLock(h_task);
        if (tk) {
            sprintf(line, "h_task_bytes: px=%02X%02X", (unsigned)tk[0], (unsigned)tk[1]);
            say(line);
            GlobalUnlock(h_task);
        }
    }

    /* Stage 1: selector self-test and chd_hbm2 positive control BEFORE FreeLibrary(wing). */
    {
        HGLOBAL neg_tmp = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 32);
        WORD v = 0, brd = 1;
        if (neg_tmp) {
            log_sel_check("ctrl_live_gmem", (WORD)neg_tmp, gsel_fn, bad_rd_fn, &v, &brd);
            GlobalFree(neg_tmp);
            log_sel_check("ctrl_freed_gmem", (WORD)neg_tmp, gsel_fn, bad_rd_fn, &v, &brd);
        } else {
            say("ctrl_gmem: alloc_failed");
        }
    }
    if (chd_hbm2) {
        BITMAP bm;
        int nobj;
        WORD go_sel = 0, go_off = 0, v = 0, brd = 1;
        WORD wing_loaded = GetModuleHandle("WING") ? 1U : 0U;
        _fmemset(&bm, 0, sizeof(bm));
        nobj = GetObject(chd_hbm2, 14, &bm);
        go_sel = bm.bmBits ? SELECTOROF(bm.bmBits) : 0;
        go_off = bm.bmBits ? OFFSETOF(bm.bmBits) : 0;
        sprintf(line,
                "chd_hbm2_prewing: wing_loaded=%u getobj=%d bm_bits_nz=%u bm_bits_same_sel=%u bm_bits_off=%u",
                wing_loaded, nobj, bm.bmBits ? 1U : 0U,
                (go_sel && go_sel == chd_wsel2) ? 1U : 0U, go_off);
        say(line);
        log_sel_check("chd_wsel2_prewing", chd_wsel2, gsel_fn, bad_rd_fn, &v, &brd);
        if (v && !brd && chd_wsel2) {
            BYTE FAR *bp = (BYTE FAR *)MK_FARPTR(chd_wsel2, 0);
            sprintf(line, "chd_hbm2_prewing_read: ok=1 px=%02X%02X%02X%02X",
                    (unsigned)bp[0], (unsigned)bp[1], (unsigned)bp[2], (unsigned)bp[3]);
            say(line);
        } else {
            sprintf(line, "chd_hbm2_prewing_read: ok=0 verr=%u bad_rd=%u",
                    v ? 1U : 0U, brd ? 1U : 0U);
            say(line);
        }
    }

    /* Stage 2: clean up parent resources, unload WING.DLL, then test chd_hbm2. */
    say("mark: cleanup");
    if (par_hbm) DeleteObject(par_hbm);
    if (par_hbm_nodc) DeleteObject(par_hbm_nodc);
    if (par_dc) DeleteDC(par_dc);
    if (par_norm) GlobalFree(par_norm);
    if (par_pdb_fix) GlobalFree(par_pdb_fix);
    if (h_to_par && GlobalSize(h_to_par)) GlobalFree(h_to_par);
    if (wing) {
        FreeLibrary(wing);
        wing = 0;
    }
    sprintf(line, "wing_unloaded: wing_loaded=%u", GetModuleHandle("WING") ? 1U : 0U);
    say(line);
    if (chd_hbm2) {
        BITMAP bm;
        int nobj, lines;
        WORD go_sel = 0, go_off = 0, v = 0, brd = 1;
        WORD wing_loaded = GetModuleHandle("WING") ? 1U : 0U;
        BOOL del2_ok;
        HGLOBAL pad2[16], pad3[16];
        unsigned int k, ok2 = 0, hit2 = 0, ok3 = 0, hit3 = 0;
        HDC hdc_tmp;

        for (k = 0; k < 16U; k++) {
            pad2[k] = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 32);
            if (pad2[k]) {
                ok2++;
                if (chd_wsel2 && (WORD)pad2[k] == chd_wsel2) hit2++;
            }
        }
        sprintf(line, "pad2_alloc_postwing: ok_count=%u hit_wsel2=%u", ok2, hit2);
        say(line);

        _fmemset(&bm, 0, sizeof(bm));
        nobj = GetObject(chd_hbm2, 14, &bm);
        go_sel = bm.bmBits ? SELECTOROF(bm.bmBits) : 0;
        go_off = bm.bmBits ? OFFSETOF(bm.bmBits) : 0;
        sprintf(line,
                "chd_hbm2_postwing: wing_loaded=%u getobj=%d bm_bits_nz=%u bm_bits_same_sel=%u bm_bits_off=%u",
                wing_loaded, nobj, bm.bmBits ? 1U : 0U,
                (go_sel && go_sel == chd_wsel2) ? 1U : 0U, go_off);
        say(line);

        _fmemset(&got, 0, sizeof(got));
        _fmemset(dib2_buf, 0xCC, sizeof(dib2_buf));
        got.h.biSize = sizeof(BITMAPINFOHEADER);
        got.h.biWidth = 19;
        got.h.biHeight = 3;
        got.h.biPlanes = 1;
        got.h.biBitCount = 8;
        got.h.biCompression = BI_RGB;
        hdc_tmp = GetDC(hwnd);
        lines = hdc_tmp ? GetDIBits(hdc_tmp, chd_hbm2, 0, 3, dib2_buf, (BITMAPINFO FAR *)&got, DIB_RGB_COLORS) : 0;
        if (hdc_tmp) ReleaseDC(hwnd, hdc_tmp);
        sprintf(line, "chd_hbm2_postwing_dibits: lines=%d px=%02X%02X%02X%02X",
                lines,
                (unsigned)dib2_buf[0], (unsigned)dib2_buf[1],
                (unsigned)dib2_buf[2], (unsigned)dib2_buf[3]);
        say(line);

        log_sel_check("chd_wsel2_postwing", chd_wsel2, gsel_fn, bad_rd_fn, &v, &brd);
        say("mark: before_chd_hbm2_postwing_read");
        if (!hit2 && v && !brd && chd_wsel2) {
            BYTE FAR *bp = (BYTE FAR *)MK_FARPTR(chd_wsel2, 0);
            sprintf(line, "chd_hbm2_postwing_read: ok=1 px=%02X%02X%02X%02X",
                    (unsigned)bp[0], (unsigned)bp[1], (unsigned)bp[2], (unsigned)bp[3]);
            say(line);
        } else {
            sprintf(line, "chd_hbm2_postwing_read: ok=0 hit=%u verr=%u bad_rd=%u",
                    hit2, v ? 1U : 0U, brd ? 1U : 0U);
            say(line);
        }
        say("mark: after_chd_hbm2_postwing_read");

        for (k = 0; k < 16U; k++) {
            if (pad2[k]) GlobalFree(pad2[k]);
        }

        /* Stage 3: DeleteObject(chd_hbm2) and post-delete negative control. */
        del2_ok = DeleteObject(chd_hbm2);
        sprintf(line, "chd_hbm2_delete: ok=%u", del2_ok ? 1U : 0U);
        say(line);
        _fmemset(&bm, 0, sizeof(bm));
        nobj = GetObject(chd_hbm2, 14, &bm);
        sprintf(line, "chd_hbm2_postdel: getobj=%d", nobj);
        say(line);
        log_sel_check("chd_wsel2_postdel", chd_wsel2, gsel_fn, bad_rd_fn, &v, &brd);

        for (k = 0; k < 16U; k++) {
            pad3[k] = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 32);
            if (pad3[k]) {
                ok3++;
                if (chd_wsel2 && (WORD)pad3[k] == chd_wsel2) hit3++;
            }
        }
        sprintf(line, "pad3_alloc_postdel: ok_count=%u hit_wsel2=%u", ok3, hit3);
        say(line);
        for (k = 0; k < 16U; k++) {
            if (pad3[k]) GlobalFree(pad3[k]);
        }
    }
    if (th) FreeLibrary(th);
    DestroyWindow(hwnd);

    say("done");
    return 0;
}
