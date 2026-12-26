/* Helper child Win16 program (TPSPCHD.EXE) for probe-win16-task-psp.
 * Allocates global blocks with distinct owners (default task, FarSetOwner to
 * child PDB/task/parent PDB, GMEM_DDESHARE) and two WinG 1.0 bitmaps
 * (chd_hbm and chd_hbm2), records before-exit TOOLHELP.GlobalEntryHandle
 * status into properties on the parent's hidden window (no DOS IPC), and
 * exits WITHOUT freeing its blocks or deleting either WinG HBITMAP.
 */
#define STRICT
#include <windows.h>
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

/* Compile-time guard: GLOBALENTRY must be exactly 36 bytes. */
typedef char check_ge_size[sizeof(PRB_GLOBALENTRY) == 36 ? 1 : -1];

typedef void (WINAPI *FarSetOwnerFn)(HGLOBAL, WORD);
typedef BOOL (WINAPI *GlobalEntryHandleFn)(PRB_GLOBALENTRY FAR *, HGLOBAL);
typedef HDC (WINAPI *WinGCreateDCFn)(void);
typedef HBITMAP (WINAPI *WinGCreateBitmapFn)(HDC, BITMAPINFO FAR *, void FAR *FAR *);

#define GF_PDB_OWNER 0x0100

#define OWN_ZERO       0
#define OWN_CHILD_TASK 1
#define OWN_PAR_TASK   2
#define OWN_CHILD_PDB  3
#define OWN_PAR_PDB    4
#define OWN_CHILD_MOD  5
#define OWN_WING_MOD   6
#define OWN_OTHER      7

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

static WORD snap_entry(GlobalEntryHandleFn entry_fn, HGLOBAL h,
                       WORD chd_task, WORD par_task, WORD chd_pdb,
                       WORD par_pdb, WORD chd_mod, WORD wing_mod) {
    PRB_GLOBALENTRY ge;
    WORD packed = 0;
    if (!entry_fn || !h) return 0;
    _fmemset(&ge, 0, sizeof(ge));
    ge.dwSize = sizeof(ge);
    if (!entry_fn(&ge, h)) return 0;
    packed |= 0x0001; /* found */
    if (ge.wFlags & GF_PDB_OWNER) packed |= 0x0002;
    packed |= (classify_owner((WORD)ge.hOwner, chd_task, par_task, chd_pdb,
                              par_pdb, chd_mod, wing_mod) & 0x0F) << 4;
    if (ge.dwBlockSize != 0) packed |= 0x0100;
    return packed;
}

static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[2];
} bmi, bmi2;

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HWND hwnd;
    HMODULE kernel, th, wing;
    FarSetOwnerFn far_set_owner = NULL;
    GlobalEntryHandleFn entry_fn = NULL;
    WinGCreateDCFn wing_dc_fn = NULL;
    WinGCreateBitmapFn wing_bm_fn = NULL;
    WORD par_task, par_pdb, wing_mod, chd_task, chd_pdb, chd_mod;
    HGLOBAL h_norm, h_pdb_fix, h_pdb_fix2, h_pdb_mov, h_task, h_to_par, h_dde;
    HDC wing_dc = 0;
    HBITMAP hbm = 0, hbm2 = 0;
    void FAR *bits = NULL;
    void FAR *bits2 = NULL;
    WORD wing_sel = 0, wing_sel2 = 0, chd_go1_same = 0;
    WORD wing_loaded = 0;
    WORD p_norm = 0, p_pdb_fix = 0, p_pdb_fix2 = 0, p_pdb_mov = 0, p_task = 0;
    WORD p_to_par = 0, p_dde = 0, p_wing = 0;
    (void)prev;
    (void)cmd;
    (void)show;

    hwnd = FindWindow("TpspPrbWnd", NULL);
    if (!hwnd) return 1;

    par_task = (WORD)GetProp(hwnd, "par_task");
    par_pdb  = (WORD)GetProp(hwnd, "par_pdb");
    wing_mod = (WORD)GetProp(hwnd, "wing_mod");

    chd_task = (WORD)GetCurrentTask();
    chd_pdb  = (WORD)GetCurrentPDB();
    chd_mod  = (WORD)GetModuleHandle("TPSPCHD");
    if (!chd_mod) chd_mod = (WORD)inst;

    kernel = GetModuleHandle("KERNEL");
    if (kernel) {
        far_set_owner = (FarSetOwnerFn)GetProcAddress(kernel, MAKEINTRESOURCE(403));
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

    h_norm = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 0x1000);
    h_pdb_fix = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 0x1200);
    h_pdb_fix2 = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 0x1300);
    h_pdb_mov = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 0x1400);
    h_task = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 0x1600);
    h_to_par = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 0x1800);
    h_dde = GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE | GMEM_ZEROINIT, 0x1A00);

    if (h_to_par) {
        BYTE FAR *tp = (BYTE FAR *)GlobalLock(h_to_par);
        if (tp) {
            tp[0] = 0x71;
            tp[1] = 0x72;
            GlobalUnlock(h_to_par);
        }
    }
    if (h_task) {
        BYTE FAR *tk = (BYTE FAR *)GlobalLock(h_task);
        if (tk) {
            tk[0] = 0x81;
            tk[1] = 0x82;
            GlobalUnlock(h_task);
        }
    }

    if (far_set_owner) {
        if (h_pdb_fix)  far_set_owner(h_pdb_fix, chd_pdb);
        if (h_pdb_fix2) far_set_owner(h_pdb_fix2, chd_pdb);
        if (h_pdb_mov)  far_set_owner(h_pdb_mov, chd_pdb);
        if (h_task)     far_set_owner(h_task, chd_task);
        if (h_to_par && par_pdb) far_set_owner(h_to_par, par_pdb);
    }

    /* Parent holds WING.DLL loaded across child exit so FreeLibrary here
     * drops only the child's reference without unloading WING.DLL. */
    wing = LoadLibrary("WING.DLL");
    if ((WORD)wing >= 32) {
        wing_loaded = 1;
        if (!wing_mod) wing_mod = (WORD)GetModuleHandle("WING");
        SetProp(hwnd, "chd_wing_use", (HANDLE)(wing_mod ? GetModuleUsage((HMODULE)wing_mod) : 0));
        wing_dc_fn = (WinGCreateDCFn)GetProcAddress(wing, MAKEINTRESOURCE(1001));
        wing_bm_fn = (WinGCreateBitmapFn)GetProcAddress(wing, MAKEINTRESOURCE(1003));
        if (wing_dc_fn && wing_bm_fn) {
            wing_dc = wing_dc_fn();
            if (wing_dc) {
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
                hbm = wing_bm_fn(wing_dc, (BITMAPINFO FAR *)&bmi, &bits);
                if (bits) {
                    BYTE FAR *px = (BYTE FAR *)bits;
                    wing_sel = SELECTOROF(bits);
                    px[0] = 0xA5;
                    px[1] = 0x5A;
                    px[2] = 0x3C;
                    px[3] = 0xC3;
                }
                if (hbm) {
                    BITMAP bm;
                    int nobj;
                    _fmemset(&bm, 0, sizeof(bm));
                    nobj = GetObject(hbm, 14, &bm);
                    if (nobj == 14 && bm.bmBits && SELECTOROF(bm.bmBits) == wing_sel) {
                        chd_go1_same = 1;
                    }
                }
                /* Second WinG bitmap left alive past parent's FreeLibrary(wing). */
                _fmemset(&bmi2, 0, sizeof(bmi2));
                bmi2.h.biSize = sizeof(BITMAPINFOHEADER);
                bmi2.h.biWidth = 19;
                bmi2.h.biHeight = 3;
                bmi2.h.biPlanes = 1;
                bmi2.h.biBitCount = 8;
                bmi2.h.biCompression = BI_RGB;
                bmi2.h.biClrUsed = 2;
                bmi2.colors[1].rgbRed = 255;
                bmi2.colors[1].rgbGreen = 255;
                bmi2.colors[1].rgbBlue = 255;
                hbm2 = wing_bm_fn(wing_dc, (BITMAPINFO FAR *)&bmi2, &bits2);
                if (bits2) {
                    BYTE FAR *px2 = (BYTE FAR *)bits2;
                    wing_sel2 = SELECTOROF(bits2);
                    px2[0] = 0xDE;
                    px2[1] = 0xAD;
                    px2[2] = 0xBE;
                    px2[3] = 0xEF;
                }
                /* Delete the WinG DC to isolate the un-deleted HBITMAPs. */
                DeleteDC(wing_dc);
                wing_dc = 0;
            }
        }
        FreeLibrary(wing);
    }

    p_norm     = snap_entry(entry_fn, h_norm,     chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_pdb_fix  = snap_entry(entry_fn, h_pdb_fix,  chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_pdb_fix2 = snap_entry(entry_fn, h_pdb_fix2, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_pdb_mov  = snap_entry(entry_fn, h_pdb_mov,  chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_task     = snap_entry(entry_fn, h_task,     chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_to_par   = snap_entry(entry_fn, h_to_par,   chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_dde      = snap_entry(entry_fn, h_dde,      chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);
    p_wing     = snap_entry(entry_fn, (HGLOBAL)wing_sel, chd_task, par_task, chd_pdb, par_pdb, chd_mod, wing_mod);

    if (th) FreeLibrary(th);

    SetProp(hwnd, "chd_task",     (HANDLE)chd_task);
    SetProp(hwnd, "chd_pdb",      (HANDLE)chd_pdb);
    SetProp(hwnd, "chd_mod",      (HANDLE)chd_mod);
    SetProp(hwnd, "chd_fso",      (HANDLE)(far_set_owner ? 1 : 0));
    SetProp(hwnd, "chd_wing_ok",  (HANDLE)wing_loaded);
    SetProp(hwnd, "chd_wing_m",   (HANDLE)wing_mod);

    SetProp(hwnd, "h_norm",       (HANDLE)h_norm);
    SetProp(hwnd, "h_pdb_fix",    (HANDLE)h_pdb_fix);
    SetProp(hwnd, "h_pdb_fix2",   (HANDLE)h_pdb_fix2);
    SetProp(hwnd, "h_pdb_mov",    (HANDLE)h_pdb_mov);
    SetProp(hwnd, "h_task",       (HANDLE)h_task);
    SetProp(hwnd, "h_to_par",     (HANDLE)h_to_par);
    SetProp(hwnd, "h_dde",        (HANDLE)h_dde);
    SetProp(hwnd, "chd_hbm",      (HANDLE)hbm);
    SetProp(hwnd, "chd_wsel",     (HANDLE)wing_sel);
    SetProp(hwnd, "chd_go1_same", (HANDLE)chd_go1_same);
    SetProp(hwnd, "chd_hbm2",     (HANDLE)hbm2);
    SetProp(hwnd, "chd_wsel2",    (HANDLE)wing_sel2);

    SetProp(hwnd, "p_norm",       (HANDLE)p_norm);
    SetProp(hwnd, "p_pdb_fix",    (HANDLE)p_pdb_fix);
    SetProp(hwnd, "p_pdb_fix2",   (HANDLE)p_pdb_fix2);
    SetProp(hwnd, "p_pdb_mov",    (HANDLE)p_pdb_mov);
    SetProp(hwnd, "p_task",       (HANDLE)p_task);
    SetProp(hwnd, "p_to_par",     (HANDLE)p_to_par);
    SetProp(hwnd, "p_dde",        (HANDLE)p_dde);
    SetProp(hwnd, "p_wing",       (HANDLE)p_wing);

    /* Intentionally exit WITHOUT freeing global blocks or deleting chd_hbm/chd_hbm2. */
    SetProp(hwnd, "chd_done", (HANDLE)1);
    PostMessage(hwnd, WM_USER + 1, 0, 0);
    return 0;
}
