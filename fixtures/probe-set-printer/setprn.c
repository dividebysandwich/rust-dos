/* What GetPrinterA and SetPrinterA do: the levels, the sizes, the structures
 * and what a changed DEVMODE does to the DCs made after it.
 *
 * C:\PRB\SETPRN.EXE writes C:\PRB\SETPRN.TXT. The files of Windows' HP LaserJet
 * Series II driver have to be in the system folder (README.md). */
#include <windows.h>
#include <commdlg.h>
#include <winspool.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>

static FILE *out;
static int messages;
static char msgs[512];

static void put(const char *f, ...)
{
    va_list v;
    out = fopen("C:\\PRB\\SETPRN.TXT", "ab");
    va_start(v, f);
    vfprintf(out, f, v);
    va_end(v);
    fputs("\r\n", out);
    fclose(out);
}

static jmp_buf back;
static BOOL guarded;

static void resume(void)
{
    longjmp(back, 1);
}

/* A call that faults inside WINSPOOL is logged and left. */
static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    put("fault %08lX at %08lX, address %08lX, WINSPOOL at %p", e->ExceptionRecord->ExceptionCode,
        (DWORD)e->ExceptionRecord->ExceptionAddress, e->ExceptionRecord->ExceptionInformation[1],
        GetModuleHandleA("WINSPOOL.DRV"));
    if (!guarded) {
        put("done");
        ExitProcess(1);
    }
    e->ContextRecord->Eip = (DWORD)resume;
    return EXCEPTION_CONTINUE_EXECUTION;
}

static BOOL get(HANDLE h, DWORD level, void *b, DWORD size, DWORD *needed)
{
    volatile BOOL r = -1;
    guarded = TRUE;
    SetLastError(4242);
    if (!setjmp(back))
        r = GetPrinterA(h, level, b, size, needed);
    guarded = FALSE;
    return r;
}

static BOOL put_info(HANDLE h, DWORD level, void *b, DWORD command)
{
    volatile BOOL r = -1;
    guarded = TRUE;
    SetLastError(4242);
    if (!setjmp(back))
        r = SetPrinterA(h, level, b, command);
    guarded = FALSE;
    return r;
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    if ((m == WM_DEVMODECHANGE || m == WM_WININICHANGE) && strlen(msgs) < 400) {
        messages++;
        sprintf(msgs + strlen(msgs), " %04X(%u,%s)", m, (unsigned)a, b ? (char *)b : "null");
    }
    return DefWindowProcA(w, m, a, b);
}

static void pump(void)
{
    MSG m;
    DWORD end = GetTickCount() + 300;
    while ((int)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(10);
    }
}

static BYTE big[8192], other[8192];

static const char *text(const BYTE *base, const char *p)
{
    static char t[4][160];
    static int n;
    char *o = t[n++ & 3];
    if (!p)
        return "null";
    if ((BYTE *)p < base || (BYTE *)p >= base + sizeof big)
        sprintf(o, "outside \"%.80s\"", p);
    else
        sprintf(o, "+%d \"%.80s\"", (int)((BYTE *)p - base), p);
    return o;
}

static void devmode(const char *what, const BYTE *base, const DEVMODEA *d)
{
    if (!d) {
        put("%s devmode null", what);
        return;
    }
    put("%s devmode +%d \"%.32s\" size %d extra %d fields %08lX orientation %d paper %d "
        "quality %d dither %lu",
        what, base ? (int)((BYTE *)d - base) : -1, d->dmDeviceName, d->dmSize,
        d->dmDriverExtra, d->dmFields, d->dmOrientation, d->dmPaperSize, d->dmPrintQuality,
        d->dmDitherType);
#ifdef MORE
    put("      copies %d", d->dmCopies);
#endif
}

static void info2(const char *what, const BYTE *base)
{
    const PRINTER_INFO_2A *p = (const void *)base;
    put("%s server %s name %s share %s", what, text(base, p->pServerName),
        text(base, p->pPrinterName), text(base, p->pShareName));
    put("%s port %s driver %s comment %s", what, text(base, p->pPortName),
        text(base, p->pDriverName), text(base, p->pComment));
    put("%s location %s sep %s processor %s", what, text(base, p->pLocation),
        text(base, p->pSepFile), text(base, p->pPrintProcessor));
    put("%s datatype %s parameters %s security %p", what, text(base, p->pDatatype),
        text(base, p->pParameters), p->pSecurityDescriptor);
    put("%s attributes %08lX priority %lu default %lu start %lu until %lu status %08lX jobs "
        "%lu ppm %lu",
        what, p->Attributes, p->Priority, p->DefaultPriority, p->StartTime, p->UntilTime,
        p->Status, p->cJobs, p->AveragePPM);
    devmode(what, base, p->pDevMode);
}

/* What EnumPrinters and GetPrinter give at levels 1 and 5. */
static void short_infos(HANDLE h)
{
    static const DWORD levels[] = {1, 5};
    DWORD i, need, count = 1;
    int from;
    for (i = 0; i < 2; i++)
        for (from = 0; from < 2; from++) {
            char **p = (char **)big;
            DWORD *d = (DWORD *)big;
            BOOL r;
            memset(big, 0, sizeof big);
            r = from ? EnumPrintersA(PRINTER_ENUM_LOCAL, 0, levels[i], big, sizeof big, &need, &count)
                     : get(h, levels[i], big, sizeof big, &need);
            if (!r)
                put("  level %lu fails", levels[i]);
            else if (i)
                put("  %s level 5: needed %lu name %s port %s attributes %08lX timeouts %lu %lu",
                    from ? "EnumPrinters" : "GetPrinter", need, text(big, p[0]), text(big, p[1]),
                    d[2], d[3], d[4]);
            else
                put("  %s level 1: needed %lu flags %08lX description %s name %s comment %s",
                    from ? "EnumPrinters" : "GetPrinter", need, d[0], text(big, p[1]),
                    text(big, p[2]), text(big, p[3]));
        }
}

static void state(const char *what, char *name)
{
    HANDLE h = 0;
    DWORD need = 0, count = 0;
    LONG r;
    HDC dc;
    memset(other, 0, sizeof other);
    if (OpenPrinterA(name, &h, 0)) {
        if (get(h, 2, other, sizeof other, &need))
            devmode("  now GetPrinter", other, ((PRINTER_INFO_2A *)other)->pDevMode);
        else
            put("  now GetPrinter fails, error %lu", GetLastError());
        r = DocumentPropertiesA(0, h, name, (DEVMODEA *)other, 0, DM_OUT_BUFFER);
        if (r == IDOK)
            devmode("  now DocumentProperties", 0, (DEVMODEA *)other);
        else
            put("  now DocumentProperties %ld", r);
        ClosePrinter(h);
    } else
        put("  OpenPrinter fails, error %lu", GetLastError());
    if (EnumPrintersA(PRINTER_ENUM_LOCAL, 0, 2, other, sizeof other, &need, &count) && count)
        devmode("  now EnumPrinters", other, ((PRINTER_INFO_2A *)other)->pDevMode);
    dc = CreateDCA(0, name, 0, 0);
    put("  %s: a new DC %d by %d, %d by %d dots an inch", what, GetDeviceCaps(dc, HORZRES),
        GetDeviceCaps(dc, VERTRES), GetDeviceCaps(dc, LOGPIXELSX), GetDeviceCaps(dc, LOGPIXELSY));
    DeleteDC(dc);
}

/* The values of the printer's key: their names, types and sizes, and
 * where in the DEVMODE the orientation is. */
static void key(char *name)
{
    char path[200], v[100];
    HKEY k;
    DWORD i;
    LONG r;
    sprintf(path, "System\\CurrentControlSet\\Control\\Print\\Printers\\%s", name);
    r = RegOpenKeyA(HKEY_LOCAL_MACHINE, path, &k);
    put("  its key: %ld", r);
    if (r)
        return;
    for (i = 0;; i++) {
        DWORD n = sizeof v, m = sizeof other, type = 0;
        memset(other, 0, sizeof other);
        r = RegEnumValueA(k, i, v, &n, 0, &type, other, &m);
        if (r)
            break;
        if (type == REG_SZ)
            put("    \"%s\"=\"%.100s\"", v, other);
        else if (m == 4)
            put("    \"%s\" type %lu: %08lX", v, type, *(DWORD *)other);
        else {
            put("    \"%s\" type %lu, %lu bytes", v, type, m);
            if (m >= 148)
                devmode("     ", 0, (DEVMODEA *)other);
        }
    }
    RegCloseKey(k);
}

static BOOL get2(HANDLE h, BYTE *b)
{
    DWORD need;
    memset(b, 0, sizeof big);
    return get(h, 2, b, sizeof big, &need);
}

static void set(const char *what, HANDLE h, DWORD level, void *info, DWORD command, char *name)
{
    BOOL r;
    DWORD e;
    msgs[0] = 0;
    r = put_info(h, level, info, command);
    e = GetLastError();
    put("SetPrinter %s: %d error %lu", what, r, e);
    pump();
    put("  messages%s", msgs[0] ? msgs : " none");
    state("after", name);
}

#ifdef MORE
static void size(const char *what, HDC dc)
{
    put("    %s: %d by %d", what, GetDeviceCaps(dc, HORZRES), GetDeviceCaps(dc, VERTRES));
}

/* Presses OK in the Print dialog. */
static void CALLBACK ok(HWND w, UINT m, UINT_PTR id, DWORD t)
{
    HWND dialog = GetActiveWindow();
    (void)w, (void)m, (void)t;
    if (dialog) {
        KillTimer(0, id);
        PostMessageA(dialog, WM_COMMAND, IDOK, 0);
    }
}

/* What the calls that take a DEVMODE do with one whose dmFields lacks the
 * orientation, while the printer's own is landscape or portrait. */
static void unnamed(HANDLE h, char *name, int printers)
{
    static BYTE in[4096];
    DEVMODEA *d = (void *)in;
    PRINTER_INFO_2A *p = (void *)big;
    int o, set_too;
    get2(h, big);
    p->pDevMode->dmFields |= DM_ORIENTATION;
    p->pDevMode->dmOrientation = printers;
    put("the printer is %s: %d", printers == 2 ? "landscape" : "portrait", put_info(h, 2, big, 0));
    for (set_too = 0; set_too < 2; set_too++)
        for (o = 1; o <= 2; o++) {
            PRINTDLGA pd;
            HDC dc;
            LONG r;
            DocumentPropertiesA(0, h, name, d, 0, DM_OUT_BUFFER);
            d->dmOrientation = o;
            if (!set_too)
                d->dmFields &= ~DM_ORIENTATION;
            put("  a DEVMODE with orientation %d, fields %08lX", o, d->dmFields);
            dc = CreateDCA(0, name, 0, d);
            size("CreateDC", dc);
            DeleteDC(dc);
            dc = CreateDCA(0, name, 0, 0);
            ResetDCA(dc, d);
            size("ResetDC", dc);
            DeleteDC(dc);
            memset(other, 0, sizeof other);
            r = DocumentPropertiesA(0, h, name, (DEVMODEA *)other, d, DM_IN_BUFFER | DM_OUT_BUFFER);
            put("    DocumentProperties: %ld", r);
            devmode("   ", 0, (DEVMODEA *)other);
            memset(&pd, 0, sizeof pd);
            pd.lStructSize = sizeof pd;
            pd.Flags = PD_RETURNDC;
            pd.hDevMode = GlobalAlloc(GHND, d->dmSize + d->dmDriverExtra);
            memcpy(GlobalLock(pd.hDevMode), d, d->dmSize + d->dmDriverExtra);
            GlobalUnlock(pd.hDevMode);
            SetTimer(0, 0, 500, ok);
            r = PrintDlgA(&pd);
            put("    PrintDlg: %ld error %lX", r, CommDlgExtendedError());
            if (r) {
                size("its DC", pd.hDC);
                devmode("   ", 0, GlobalLock(pd.hDevMode));
                DeleteDC(pd.hDC);
            }
        }
}

/* Sends a command of level 0 and logs the status. */
static void command(HANDLE h, const char *what, DWORD info, DWORD code)
{
    PRINTER_INFO_2A *p = (void *)big;
    BOOL r = put_info(h, 0, (void *)info, code);
    DWORD e = GetLastError();
    get2(h, big);
    put("%s: %d error %lu, status %08lX", what, r, e, p->Status);
}

/* DEVMODEs without an orientation or of a short size, a null comment and
 * location, and the status. */
static void rest(HANDLE h, char *name)
{
    static char good[1024];
    static const WORD sizes[] = {0, 40, 46, 66, 148};
    PRINTER_INFO_2A *p = (void *)big;
    BOOL r;
    DWORD e, i;
    get2(h, big);
    p->pDevMode->dmFields &= ~DM_ORIENTATION;
    p->pDevMode->dmOrientation = 2;
    set("level 2, landscape without its field", h, 2, big, 0, name);
    get2(h, big);
    p->pDevMode->dmFields |= DM_ORIENTATION | DM_COPIES;
    p->pDevMode->dmOrientation = 1;
    p->pDevMode->dmCopies = 3;
    set("level 2, portrait and 3 copies", h, 2, big, 0, name);
    get2(h, big);
    put("  copies %d fields %08lX", p->pDevMode->dmCopies, p->pDevMode->dmFields);
    /* Each short one while the printer's own is landscape with 3 copies. */
    memcpy(good, p->pDevMode, p->pDevMode->dmSize + p->pDevMode->dmDriverExtra);
    ((DEVMODEA *)good)->dmOrientation = 2;
    for (i = 0; i < 5; i++) {
        get2(h, big);
        p->pDevMode = (void *)good;
        put("full, landscape, 3 copies: %d", put_info(h, 2, big, 0));
        state("so", name);
        get2(h, big);
        p->pDevMode->dmFields = DM_ORIENTATION;
        p->pDevMode->dmOrientation = 1;
        p->pDevMode->dmSize = sizes[i];
        p->pDevMode->dmDriverExtra = 0;
        put("dmSize %d, portrait", sizes[i]);
        set("level 2", h, 2, big, 0, name);
    }
    get2(h, big);
    p->pComment = "A comment";
    p->pLocation = "A place";
    put_info(h, 2, big, 0);
    get2(h, big);
    put("comment %s location %s", text(big, p->pComment), text(big, p->pLocation));
    p->pComment = p->pLocation = 0;
    r = put_info(h, 2, big, 0);
    get2(h, big);
    put("set to null %d: comment %s location %s", r, text(big, p->pComment),
        text(big, p->pLocation));
    r = put_info(h, 5, 0, 0);
    e = GetLastError();
    put("SetPrinter level 5, null: %d error %lu", r, e);
    msgs[0] = 0;
    put("pause %d", put_info(h, 0, 0, PRINTER_CONTROL_PAUSE));
    pump();
    put("  messages%s", msgs[0] ? msgs : " none");
    get2(h, big);
    put("  status %08lX", p->Status);
    key(name);
    command(h, "purge", 0, PRINTER_CONTROL_PURGE);
    command(h, "set status 00020000", PRINTER_STATUS_TONER_LOW, PRINTER_CONTROL_SET_STATUS);
    key(name);
    command(h, "purge", 0, PRINTER_CONTROL_PURGE);
    command(h, "set status 12345678", 0x12345678, PRINTER_CONTROL_SET_STATUS);
    command(h, "set status 0", 0, PRINTER_CONTROL_SET_STATUS);
    command(h, "set status 00020000", PRINTER_STATUS_TONER_LOW, PRINTER_CONTROL_SET_STATUS);
    command(h, "resume", 0, PRINTER_CONTROL_RESUME);
    command(h, "purge, not paused", 0, PRINTER_CONTROL_PURGE);
    command(h, "set status 00020000", PRINTER_STATUS_TONER_LOW, PRINTER_CONTROL_SET_STATUS);
    command(h, "purge, not paused", 0, PRINTER_CONTROL_PURGE);
    command(h, "pause", 0, PRINTER_CONTROL_PAUSE);
    command(h, "resume", 0, PRINTER_CONTROL_RESUME);
    command(h, "set status 1, not paused", 1, PRINTER_CONTROL_SET_STATUS);
    command(h, "set status 0", 0, PRINTER_CONTROL_SET_STATUS);
    command(h, "resume", 0, PRINTER_CONTROL_RESUME);
}
#endif

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static char *name = "Probe printer";
    static const DWORD sizes[] = {0, 1, 4, 20, 84};
    DRIVER_INFO_3A drv;
    PRINTER_INFO_2A pi, *p = (void *)big;
    WNDCLASSA wc;
    HANDLE h, h2, added;
    DWORD need, count, level, e, i;
    DEVMODEA *d;
    BOOL r;
    char line[128];
    (void)prev, (void)cmd, (void)show;
    SetUnhandledExceptionFilter(fault);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PRNPROBE";
    RegisterClassA(&wc);
    CreateWindowA("PRNPROBE", "probe", WS_POPUP, 0, 0, 10, 10, 0, 0, inst, 0);

    memset(&drv, 0, sizeof drv);
    drv.pName = "HP LaserJet Series II";
    drv.pDriverPath = drv.pDataFile = drv.pConfigFile = "HPPCL.DRV";
    drv.pHelpFile = "UNIDRV.HLP";
    drv.pDependentFiles = "UNIDRV.DLL\0ICONLIB.DLL\0FINSTALL.DLL\0FINSTALL.HLP\0";
    drv.pDefaultDataType = "RAW";
    r = AddPrinterDriverA(0, 3, (BYTE *)&drv);
    put("AddPrinterDriver %d error %lu", r, r ? 0 : GetLastError());
    memset(&pi, 0, sizeof pi);
    pi.pPrinterName = name;
    pi.pPortName = "LPT1:";
    pi.pDriverName = "HP LaserJet Series II";
    pi.pPrintProcessor = "WINPRINT";
    pi.pDatatype = "RAW";
    added = AddPrinterA(0, 2, (BYTE *)&pi);
    put("AddPrinter %d error %lu", added != 0, added ? 0 : GetLastError());
    if (added)
        ClosePrinter(added);
    GetProfileStringA("windows", "device", "none", line, sizeof line);
    put("WIN.INI device: %s", line);
    pump();
    r = OpenPrinterA(name, &h, 0);
    put("OpenPrinter %d", r);
    state("at first", name);
    short_infos(h);
    key(name);
#ifdef MORE
    unnamed(h, name, 2);
    unnamed(h, name, 1);
    rest(h, name);
    put("done");
    return 0;
#endif

    /* Sizes and errors. */
    for (level = 0; level <= 9; level++) {
        need = 0x7777;
        r = get(h, level, 0, 0, &need);
        e = GetLastError();
        put("GetPrinter level %lu, no buffer: %d error %lu needed %lu", level, r, e, need);
        memset(big, 0xCC, sizeof big);
        need = 0x7777;
        r = get(h, level, big, sizeof big, &need);
        e = GetLastError();
        put("GetPrinter level %lu, big buffer: %d error %lu needed %lu first %08lX %08lX %08lX "
            "%08lX %08lX",
            level, r, e, need, ((DWORD *)big)[0], ((DWORD *)big)[1], ((DWORD *)big)[2],
            ((DWORD *)big)[3], ((DWORD *)big)[4]);
        if (r && level == 1)
            put("  flags %08lX description %s name %s comment %s", *(DWORD *)big,
                text(big, ((char **)big)[1]), text(big, ((char **)big)[2]),
                text(big, ((char **)big)[3]));
        if (r && level == 2)
            info2("  info", big);
        if (r && level == 5)
            put("  name %s port %s attributes %08lX timeouts %lu %lu", text(big, ((char **)big)[0]),
                text(big, ((char **)big)[1]), ((DWORD *)big)[2], ((DWORD *)big)[3],
                ((DWORD *)big)[4]);
    }
    get(h, 2, 0, 0, &need);
    for (i = 0; i < 5; i++) {
        DWORD n = 0x7777;
        memset(big, 0xCC, sizeof big);
        r = get(h, 2, big, sizes[i], &n);
        e = GetLastError();
        put("GetPrinter level 2, %lu bytes: %d error %lu needed %lu first %08lX", sizes[i], r, e, n,
            *(DWORD *)big);
    }
    for (i = 0; i < 2; i++) {
        DWORD n = 0x7777;
        memset(big, 0xCC, sizeof big);
        r = get(h, 2, big, need - 1 + i, &n);
        e = GetLastError();
        put("GetPrinter level 2, needed%s: %d error %lu needed %lu first %s", i ? "" : " less one", r,
            e, n, *(DWORD *)big == 0xCCCCCCCC ? "untouched" : "written");
    }
    need = 0x7777;
    r = get(h, 2, 0, sizeof big, &need);
    e = GetLastError();
    put("GetPrinter level 2, null buffer with a size: %d error %lu needed %lu", r, e, need);
    r = get(h, 2, big, sizeof big, 0);
    e = GetLastError();
    put("GetPrinter level 2, null needed: %d error %lu", r, e);
    for (i = 0; i < 3; i++) {
        static const DWORD bad[] = {0, 0x1234, 0xFFFFFFFF};
        need = 0x7777;
        r = get((HANDLE)bad[i], 2, big, sizeof big, &need);
        e = GetLastError();
        put("GetPrinter of handle %lX: %d error %lu needed %lu", bad[i], r, e, need);
        r = get((HANDLE)bad[i], 7, big, sizeof big, &need);
        e = GetLastError();
        put("GetPrinter of handle %lX, level 7: %d error %lu", bad[i], r, e);
    }
    need = 0;
    r = EnumPrintersA(PRINTER_ENUM_LOCAL, 0, 2, big, sizeof big, &need, &count);
    put("EnumPrinters level 2: %d needed %lu count %lu", r, need, count);
    if (r && count)
        info2("  enum", big);

    /* The change Deer Hunter 2 makes: landscape, the lowest quality and a
     * dither type, dmFields left as they are. */
    put("get %d", get2(h, big));
    d = p->pDevMode;
    d->dmOrientation = 2;
    d->dmPrintQuality = -2;
    d->dmDitherType = 2;
    set("level 2, landscape", h, 2, big, 0, name);
    key(name);
    OpenPrinterA(name, &h2, 0);
    r = get2(h2, big);
    devmode("another handle", big, r ? p->pDevMode : 0);
    ClosePrinter(h2);

    /* dmFields without the changed field. */
    get2(h, big);
    d = p->pDevMode;
    d->dmFields &= ~DM_ORIENTATION;
    d->dmOrientation = 1;
    set("level 2, portrait without its field", h, 2, big, 0, name);
    get2(h, big);
    d = p->pDevMode;
    d->dmFields |= DM_ORIENTATION;
    d->dmOrientation = 1;
    set("level 2, portrait", h, 2, big, 0, name);
    get2(h, big);
    p->pDevMode = 0;
    set("level 2, null devmode", h, 2, big, 0, name);
    get2(h, big);
    p->pDevMode->dmOrientation = 2;
    p->pDevMode->dmDriverExtra = 0;
    set("level 2, landscape without the driver's part", h, 2, big, 0, name);
    get2(h, big);
    p->pComment = "A comment";
    p->pLocation = "A place";
    set("level 2, comment and location", h, 2, big, 0, name);
    if (get2(h, big))
        info2("  info", big);
    short_infos(h);
    key(name);
    ClosePrinter(h);
    OpenPrinterA(name, &h, 0);
    if (get2(h, big))
        info2("  reopened", big);

    /* The other levels, and what fails. */
    for (level = 0; level <= 9; level++) {
        if (level == 2)
            continue;
        need = 0;
        memset(big, 0, sizeof big);
        r = get(h, level, big, sizeof big, &need);
        r = put_info(h, level, r ? big : 0, 0);
        e = GetLastError();
        put("SetPrinter level %lu with what GetPrinter gave: %d error %lu", level, r, e);
    }
    for (i = 1; i <= 5; i++) {
        r = put_info(h, 0, 0, i);
        e = GetLastError();
        put("SetPrinter level 0, command %lu: %d error %lu", i, r, e);
        r = get2(h, big);
        put("  status %08lX", r ? p->Status : 0xFFFFFFFF);
        put_info(h, 0, 0, PRINTER_CONTROL_RESUME);
    }
    r = put_info(h, 2, 0, 0);
    e = GetLastError();
    put("SetPrinter level 2, null: %d error %lu", r, e);
    get2(h, big);
    for (i = 0; i < 2; i++) {
        r = put_info((HANDLE)(i ? 0x1234 : 0), 2, big, 0);
        e = GetLastError();
        put("SetPrinter of handle %s: %d error %lu", i ? "1234" : "0", r, e);
    }
    get2(h, big);
    p->Attributes &= ~PRINTER_ATTRIBUTE_DEFAULT;
    set("level 2, not the default printer", h, 2, big, 0, name);
    GetProfileStringA("windows", "device", "none", line, sizeof line);
    put("WIN.INI device: %s", line);
    if (get2(h, big))
        info2("  info", big);
    ClosePrinter(h);
    put("done");
    return 0;
}
