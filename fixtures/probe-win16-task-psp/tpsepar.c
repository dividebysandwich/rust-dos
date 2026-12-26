/* What outlives a Win16 task, in the cases that tpspprb.c leaves out. One
 * source, built as three programs whose modules differ: TPSEPAR.EXE, which
 * runs the tests, and TPSECHD.EXE and TPSEC40.EXE, the children it starts
 * (the second one marked for Windows 4.0). README.md says what each test
 * is. The log is C:\PRB\TPSEPAR.TXT.
 */
#define STRICT
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    DWORD dwSize, dwAddress, dwBlockSize;
    HGLOBAL hBlock;
    WORD wcLock, wcPageLock, wFlags, wcHeapPresent;
    WORD hOwner, wType, wData;
    DWORD dwNext, dwNextAlt;
} ENTRY;

typedef void (WINAPI *SetOwnerFn)(HGLOBAL, WORD);
typedef void (WINAPI *FreeAllFn)(WORD);
typedef DWORD (WINAPI *ExeVersionFn)(void);
typedef BOOL (WINAPI *EntryFn)(ENTRY FAR *, HGLOBAL);
typedef HDC (WINAPI *WinGDcFn)(void);
typedef HBITMAP (WINAPI *WinGBitmapFn)(HDC, BITMAPINFO FAR *, void FAR *FAR *);
typedef void FAR *(WINAPI *WinGPointerFn)(HBITMAP, BITMAPINFO FAR *);

#define GF_PDB_OWNER 0x0100
#define KERNEL(n) GetProcAddress(GetModuleHandle("KERNEL"), MAKEINTRESOURCE(n))

static const char wnd_class[] = "TpseWnd";
static HWND wnd;
static EntryFn entry_fn;
static char line[240];
static struct {
    BITMAPINFOHEADER h;
    RGBQUAD colors[256];
} info;

static void say(const char *s) {
    FILE *f = fopen("C:\\PRB\\TPSEPAR.TXT", "a");
    if (f) {
        fprintf(f, "%s\n", s);
        fclose(f);
    }
}

static WORD prop(const char *name) {
    return (WORD)GetProp(wnd, name);
}

static void put(const char *name, WORD v) {
    SetProp(wnd, name, (HANDLE)v);
}

/* Whether two selectors or handles are of one entry of the LDT. */
static BOOL same(WORD a, WORD b) {
    return a && (a | 7) == (b | 7);
}

/* A block's state: 0 when it is gone, else 1, 2 for GF_PDB_OWNER, and 4 when
 * its owner is `owner`. */
static WORD state(HGLOBAL h, WORD size, WORD owner) {
    ENTRY e;
    WORD s;
    if (!h || GlobalSize(h) != size) return 0;
    s = 1;
    _fmemset(&e, 0, sizeof(e));
    e.dwSize = sizeof(e);
    if (entry_fn && entry_fn(&e, h)) {
        if (e.wFlags & GF_PDB_OWNER) s |= 2;
        if (e.hOwner == owner) s |= 4;
    }
    return s;
}

static void say_block(const char *what, const char *name, WORD size, WORD owner) {
    WORD s = state((HGLOBAL)prop(name), size, owner);
    sprintf(line, "%s %s: kept=%u gf_pdb=%u owner_same=%u", what, name, s & 1, s >> 1 & 1, s >> 2 & 1);
    say(line);
}

static void header(int width, int height) {
    memset(&info, 0, sizeof(info));
    info.h.biSize = sizeof(info.h);
    info.h.biWidth = width;
    info.h.biHeight = height;
    info.h.biPlanes = 1;
    info.h.biBitCount = 8;
}

/* A child's bitmap after its end: GetObject, its bits' selector and what
 * GetDIBits reads of the pixels the child wrote through that selector. */
static void say_bitmap(const char *what, const char *name, const char *sel_name, int width, int height) {
    static BYTE bits[256];
    BITMAP bm;
    HBITMAP h = (HBITMAP)prop(name);
    WORD sel = prop(sel_name);
    int got, lines;
    HDC dc = GetDC(wnd);
    memset(&bm, 0, sizeof(bm));
    memset(bits, 0, sizeof(bits));
    got = GetObject(h, sizeof(bm), &bm);
    header(width, height);
    lines = GetDIBits(dc, h, 0, height, bits, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS);
    ReleaseDC(wnd, dc);
    sprintf(line, "%s %s: made=%u getobj=%d same_sel=%u lines=%d px=%02X%02X gsize=%lu ghandle_nz=%u", what, name,
            h && sel, got, sel && SELECTOROF(bm.bmBits) == sel, lines, bits[0], bits[1], GlobalSize((HGLOBAL)sel),
            LOWORD(GlobalHandle(sel)) != 0);
    say(line);
}

/* Start `exe` with `args` and wait until its task is gone, for up to 60 s. */
static void run(const char *exe, const char *args) {
    char cmd[80];
    MSG msg;
    DWORD from = GetTickCount();
    UINT r;
    BOOL gone = FALSE;
    RemoveProp(wnd, "task");
    RemoveProp(wnd, "done");
    sprintf(cmd, "C:\\PRB\\%s.EXE %s", exe, args);
    r = WinExec(cmd, SW_HIDE);
    while (r >= 32 && !gone && GetTickCount() - from < 60000UL) {
        while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
        Yield();
        gone = prop("task") && !IsTask((HTASK)prop("task"));
    }
    if (!gone || !prop("done")) {
        sprintf(line, "run %s: exec=%u gone=%u done=%u", cmd + 7, r >= 32, gone, prop("done"));
        say(line);
    }
}

/* The child's side. */

static HGLOBAL block(const char *name, UINT flags, WORD size, WORD owner) {
    HGLOBAL h = GlobalAlloc(flags, size);
    if (owner) ((SetOwnerFn)KERNEL(403))(h, owner);
    put(name, (WORD)h);
    return h;
}

static void mark(void FAR *bits, BYTE v) {
    if (bits) {
        ((BYTE FAR *)bits)[0] = v;
        ((BYTE FAR *)bits)[1] = (BYTE)~v;
    }
}

static void child_blocks(WORD task, BOOL unload) {
    HMODULE wing = LoadLibrary("WING.DLL");
    WinGDcFn make_dc = (WinGDcFn)GetProcAddress(wing, MAKEINTRESOURCE(1001));
    WinGBitmapFn make = (WinGBitmapFn)GetProcAddress(wing, MAKEINTRESOURCE(1003));
    WinGPointerFn pointer = (WinGPointerFn)GetProcAddress(wing, MAKEINTRESOURCE(1004));
    HDC dc = make_dc();
    HBITMAP bmp;
    void FAR *bits;
    block("own_fixed", GMEM_FIXED, 0x1000, task);
    block("own_moveable", GMEM_MOVEABLE, 0x1200, task);
    block("parents_task", GMEM_MOVEABLE, 0x1400, prop("par_task"));
    block("own_plain", GMEM_MOVEABLE, 0x1600, 0);
    block("own_pdb", GMEM_MOVEABLE, 0x1800, (WORD)GetCurrentPDB());
    block("own_pdb_fixed", GMEM_FIXED, 0x1A00, (WORD)GetCurrentPDB());

    bits = NULL;
    header(20, 3);
    bmp = make(dc, (BITMAPINFO FAR *)&info, &bits);
    mark(bits, 0x11);
    put("plain", (WORD)bmp);
    put("plain_sel", SELECTOROF(bits));

    bits = NULL;
    header(24, 3);
    bmp = make(dc, (BITMAPINFO FAR *)&info, &bits);
    mark(bits, 0x22);
    put("selected", (WORD)bmp);
    put("selected_sel", SELECTOROF(bits));
    SelectObject(dc, bmp);

    /* A bitmap of GDI's, compatible with WinG's DC, which holds a WinG
     * bitmap now. */
    bmp = CreateCompatibleBitmap(dc, 28, 3);
    bits = pointer(bmp, NULL);
    mark(bits, 0x33);
    put("compatible", (WORD)bmp);
    put("compatible_sel", SELECTOROF(bits));

    /* One of more than 64 KB, which takes five selectors. */
    bits = NULL;
    header(640, 480);
    bmp = make(dc, (BITMAPINFO FAR *)&info, &bits);
    mark(bits, 0x44);
    if (bits) mark(MAKELP(SELECTOROF(bits) + 4 * 8, 0), 0x55);
    put("large", (WORD)bmp);
    put("large_sel", SELECTOROF(bits));

    /* The DC stays, with its bitmap in it, and WING.DLL if it isn't to go. */
    if (unload) FreeLibrary(wing);
}

/* `state` of a block of the task's own, whatever its size is. */
static WORD own_state(WORD h, WORD task) {
    return state((HGLOBAL)h, (WORD)GlobalSize((HGLOBAL)h), task) & (GlobalSize((HGLOBAL)h) ? 7 : 0);
}

static void child(int test) {
    WORD task = (WORD)GetCurrentTask(), pdb = (WORD)GetCurrentPDB(), owner, env, now;
    HFILE file;
    char byte;
    HGLOBAL plain, to_pdb, to_task;
    put("task", task);
    put("pdb", pdb);
    put("version", LOWORD(((ExeVersionFn)KERNEL(105))()));
    if (test == 1 || test == 5) {
        child_blocks(task, test == 5);
    } else if (test == 2) {
        put("module", (WORD)GetModuleHandle("TPSECHD"));
        put("seen7", state((HGLOBAL)prop("given7"), 0x1600, task));
        put("seen6", state((HGLOBAL)prop("given6"), 0x1800, task));
    } else {
        plain = block("fa_plain", GMEM_MOVEABLE, 0x1000, 0);
        to_pdb = block("fa_pdb", GMEM_MOVEABLE, 0x1200, pdb);
        to_task = block("fa_task", GMEM_MOVEABLE, 0x1400, task);
        owner = test == 3 ? 0 : pdb;
        env = *(WORD FAR *)MAKELP(pdb, 0x2C);
        file = _lopen("C:\\PRB\\TPSECHD.EXE", 0);
        put("fa_before", 0x100 | own_state(task, task) | own_state(env, task) << 4);
        ((FreeAllFn)KERNEL(26))(owner);
        put("fa_after", 0x100 | own_state(task, task) | own_state(env, task) << 4);
        now = (WORD)GetCurrentPDB();
        put("fa_pdb_now", now);
        put("fa_pdb", pdb);
        put("fa_pdb_limit", (WORD)GetSelectorLimit(pdb));
        put("fa_goes_on", 0x100 | same(now, pdb) | (_lread(file, &byte, 1) == 1 && byte == 'M') << 1
                              | (_lclose(file) == 0) << 2);
        put("fa_seen", 0x100 | (GlobalSize(plain) == 0x1000) | (GlobalSize(to_pdb) == 0x1200) << 1
                           | (GlobalSize(to_task) == 0x1400) << 2);
    }
    put("done", 1);
}

/* The parent's side. */

/* The first and the last selector of the large bitmap. */
static void say_large(const char *what) {
    WORD sel = prop("large_sel"), last = sel + 4 * 8;
    BOOL bad = IsBadReadPtr(MAKELP(sel, 0), 2), bad_last = IsBadReadPtr(MAKELP(last, 0), 2);
    sprintf(line, "%s large: made=%u limits=%lX,%lX base_step=%lX px=%02X,%02X gsize=%lu,%lu ghandle_nz=%u,%u", what, sel != 0,
            GetSelectorLimit(sel), GetSelectorLimit(last), GetSelectorBase(last) - GetSelectorBase(sel),
            bad ? 0 : *(BYTE FAR *)MAKELP(sel, 0), bad_last ? 0 : *(BYTE FAR *)MAKELP(last, 0),
            GlobalSize((HGLOBAL)sel), GlobalSize((HGLOBAL)last), LOWORD(GlobalHandle(sel)) != 0,
            LOWORD(GlobalHandle(last)) != 0);
    say(line);
}

static void after_blocks(const char *exe, const char *args) {
    HGLOBAL pads[16];
    int i;
    WORD hits = 0;
    run(exe, args);
    for (i = 0; i < 16; i++) {
        pads[i] = GlobalAlloc(GMEM_FIXED, 32);
        if (same((WORD)pads[i], prop("plain_sel"))) hits |= 1;
        if (same((WORD)pads[i], prop("selected_sel"))) hits |= 2;
        if (same((WORD)pads[i], prop("compatible_sel"))) hits |= 4;
    }
    sprintf(line, "%s: version=%X wing_loaded=%u selectors_reused=%X", exe, prop("version"),
            GetModuleHandle("WING") != 0, hits);
    say(line);
    say_block(exe, "own_fixed", 0x1000, prop("task"));
    say_block(exe, "own_moveable", 0x1200, prop("task"));
    say_block(exe, "parents_task", 0x1400, prop("par_task"));
    say_block(exe, "own_plain", 0x1600, prop("task"));
    say_block(exe, "own_pdb", 0x1800, prop("task"));
    say_block(exe, "own_pdb_fixed", 0x1A00, prop("task"));
    say_bitmap(exe, "plain", "plain_sel", 20, 3);
    say_bitmap(exe, "selected", "selected_sel", 24, 3);
    say_bitmap(exe, "compatible", "compatible_sel", 28, 3);
    say_large(exe);
    for (i = 0; i < 16; i++) GlobalFree(pads[i]);
}

/* Blocks given to a free selector, which a later task's PDB (`want` 1) or
 * module (2) then gets: two blocks, for the selector with its low bits set
 * and with bit 0 clear. `i` other selectors are given out before it. */
static void reuse(WORD want) {
    WORD pads[64], sel, got;
    HGLOBAL a, b;
    int i, k;
    for (i = 0; i < 64; i++) {
        sel = AllocSelector(0) | 7;
        a = GlobalAlloc(GMEM_MOVEABLE, 0x1600);
        b = GlobalAlloc(GMEM_MOVEABLE, 0x1800);
        ((SetOwnerFn)KERNEL(403))(a, sel);
        ((SetOwnerFn)KERNEL(403))(b, sel & ~1);
        put("given7", (WORD)a);
        put("given6", (WORD)b);
        for (k = 0; k < i; k++) pads[k] = AllocSelector(0);
        FreeSelector(sel);
        while (k-- > 0) FreeSelector(pads[k]);
        run("TPSECHD", "2");
        got = prop(want == 1 ? "pdb" : "module");
        if (same(got, sel)) {
            sprintf(line, "reuse by a %s: low_bits=%X while it runs: given7=%X given6=%X", want == 1 ? "pdb" : "module",
                    got & 7, prop("seen7"), prop("seen6"));
            say(line);
            sprintf(line, "reuse by a %s: after: given7=%X given6=%X", want == 1 ? "pdb" : "module",
                    state(a, 0x1600, sel), state(b, 0x1800, sel & ~1));
            say(line);
            return;
        }
        GlobalFree(a);
        GlobalFree(b);
    }
    sprintf(line, "reuse by a %s: none", want == 1 ? "pdb" : "module");
    say(line);
}

/* What the caller of GlobalFreeAll saw of its own task. */
static void say_own(const char *call) {
    WORD a = prop("fa_before"), b = prop("fa_after"), c = prop("fa_goes_on");
    WORD pdb = prop("fa_pdb"), now = prop("fa_pdb_now");
    sprintf(line, "freeall(%s): task_database=%X,%X environment=%X,%X same_pdb=%u file_reads=%u file_closes=%u", call,
            a & 7, b & 7, a >> 4 & 7, b >> 4 & 7, c & 1, c >> 1 & 1, c >> 2 & 1);
    say(line);
    sprintf(line, "freeall(%s): pdb_now=%s low_bits=%X,%X pdb_limit=%X", call,
            !now ? "zero" : now == pdb ? "same" : same(now, pdb) ? "same entry" : now == prop("task") ? "task" : "other",
            pdb & 7, now & 7, prop("fa_pdb_limit"));
    say(line);
}

/* FreeSelector of a WinG bitmap's selector, which AllocSelector then gives
 * the parent, and DeleteObject of the bitmap. */
static void free_selector(void) {
    HBITMAP h = (HBITMAP)prop("plain");
    WORD sel = prop("plain_sel"), freed = FreeSelector(sel);
    WORD taken = AllocSelector(SELECTOROF((void FAR *)line));
    BITMAP bm;
    int got;
    BOOL deleted;
    SetSelectorLimit(taken, 0x123);
    memset(&bm, 0, sizeof(bm));
    got = GetObject(h, sizeof(bm), &bm);
    sprintf(line, "freeselector: result=%u taken_is_it=%u getobj=%d bits_same_sel=%u bits_nz=%u", freed, same(taken, sel), got,
            same(SELECTOROF(bm.bmBits), sel), bm.bmBits != NULL);
    say(line);
    deleted = DeleteObject(h);
    sprintf(line, "freeselector: deleted=%u taken_limit=%lX", deleted, GetSelectorLimit(taken));
    say(line);
}

/* The calls that take a block's handle, with a selector that isn't one:
 * each one's result, and the selector's limit after it. */
static void say_calls(const char *what, WORD sel) {
    static const char *const names[] = {"none", "GlobalLock", "GlobalUnlock", "GlobalWire", "GlobalFlags", "LockSegment",
                                        "GlobalPageLock"};
    int i;
    for (i = 0; i < 7; i++) {
        DWORD r = 0;
        switch (i) {
        case 1: r = (DWORD)GlobalLock((HGLOBAL)sel); break;
        case 2: r = GlobalUnlock((HGLOBAL)sel); break;
        case 3: r = (DWORD)GlobalWire((HGLOBAL)sel); break;
        case 4: r = GlobalFlags((HGLOBAL)sel); break;
        case 5: r = (WORD)LockSegment(sel); break;
        case 6: r = GlobalPageLock((HGLOBAL)sel); break;
        }
        sprintf(line, "%s %s: result=%s limit=%lX", what, names[i],
                !r ? "0" : r == (DWORD)MAKELP(sel, 0) ? "sel:0" : same(HIWORD(r), sel) ? "sel:other" : "other",
                GetSelectorLimit(sel));
        say(line);
    }
}

static void parent(void) {
    static const char *const calls[] = {"0", "pdb"};
    static const char *const exes[] = {"TPSECHD", "TPSEC40"};
    WORD sel;
    int i, k;
    char arg[4];

    /* The child is WING.DLL's last user, and unloads it. */
    after_blocks("TPSECHD", "5");
    sel = prop("plain_sel");
    say_calls("wing_selector", sel);
    sel = AllocSelector(SELECTOROF((void FAR *)line));
    SetSelectorLimit(sel, 0x123);
    say_calls("alias_selector", sel);
    FreeSelector(sel);
    say_calls("freed_selector", sel);
    k = DeleteObject((HBITMAP)prop("large"));
    sprintf(line, "large deleted=%u limits=%lX,%lX", k, GetSelectorLimit(prop("large_sel")),
            GetSelectorLimit(prop("large_sel") + 4 * 8));
    say(line);
    free_selector();

    /* The child leaves WING.DLL loaded. */
    after_blocks("TPSECHD", "1");

    /* GlobalFree of a WinG bitmap's selector. */
    sprintf(line, "globalfree wing_selector: returned_it=%u", (WORD)GlobalFree((HGLOBAL)prop("plain_sel")) == prop("plain_sel"));
    say(line);
    say_bitmap("globalfree", "plain", "plain_sel", 20, 3);

    reuse(1);
    reuse(2);

    after_blocks("TPSEC40", "1");

    ((FreeAllFn)KERNEL(26))(prop("task"));
    say_block("freeall(ended task)", "own_moveable", 0x1200, prop("task"));
    say_block("freeall(ended task)", "own_fixed", 0x1000, prop("task"));

    for (i = 0; i < 4; i++) {
        RemoveProp(wnd, "fa_seen");
        RemoveProp(wnd, "fa_after");
        RemoveProp(wnd, "fa_pdb_now");
        RemoveProp(wnd, "fa_goes_on");
        sprintf(arg, "%d", 3 + i % 2);
        run(exes[i / 2], arg);
        k = prop("fa_seen");
        sprintf(line, "%s freeall(%s): returned=%u plain_kept=%u pdb_kept=%u task_kept=%u", exes[i / 2], calls[i % 2], k >> 8 & 1, k & 1,
                k >> 1 & 1, k >> 2 & 1);
        say(line);
        say_own(calls[i % 2]);
    }
    say("done");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    WNDCLASS wc;
    HMODULE th = LoadLibrary("TOOLHELP.DLL");
    char arg[8];
    (void)prev;
    (void)show;
    entry_fn = (EntryFn)GetProcAddress(th, "GLOBALENTRYHANDLE");
    _fstrncpy(arg, cmd, 7);
    arg[7] = 0;
    if (atoi(arg)) {
        wnd = FindWindow(wnd_class, NULL);
        if (wnd) child(atoi(arg));
        return 0;
    }
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = DefWindowProc;
    wc.hInstance = inst;
    wc.lpszClassName = wnd_class;
    RegisterClass(&wc);
    wnd = CreateWindow(wnd_class, "", WS_POPUP, 0, 0, 1, 1, NULL, NULL, inst, NULL);
    put("par_task", (WORD)GetCurrentTask());
    parent();
    DestroyWindow(wnd);
    return 0;
}
