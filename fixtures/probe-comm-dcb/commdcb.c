/* COMMDCB.EXE: what Windows 98 SE does for BuildCommDCBA,
   BuildCommDCBAndTimeoutsA, GetDefaultCommConfigA, SetDefaultCommConfigA
   and CommConfigDialogA (#1136). Writes C:\PRB\PRB.TXT, ending with a
   line "done". Each section runs in a thread of its own, given up after a
   time limit. The dialog is answered by a thread of the probe, which
   lists its controls. Build with Open Watcom (build.cmd). */
#include <windows.h>
#include <stdarg.h>

static HANDLE logf;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(line, fmt, ap);
    va_end(ap);
    lstrcatA(line, "\r\n");
    WriteFile(logf, line, lstrlenA(line), &n, NULL);
    FlushFileBuffers(logf);
}

static void hex(char *line, const void *at, int n)
{
    const BYTE *b = at;
    int i;
    for (i = 0; i < n; i++) {
        if (i % 4 == 0) lstrcatA(line, " ");
        wsprintfA(line + lstrlenA(line), "%02X", b[i]);
    }
}

/* ---- 1 to 3: BuildCommDCB ---- */

/* One text on a DCB filled with AB, and where `both` is set on one of
   zeros and one of ones, which shows the single bits it writes. */
static void build(const char *text, int both)
{
    static const BYTE fills[] = {0xAB, 0x00, 0xFF};
    char line[300];
    DCB d;
    DWORD e;
    int i, r;
    for (i = 0; i < (both ? 3 : 1); i++) {
        memset(&d, fills[i], sizeof d);
        SetLastError(12345);
        r = BuildCommDCBA(text, &d);
        e = GetLastError();
        wsprintfA(line, "'%s' on %02X: ret %d error %lu", text, fills[i], r, e);
        hex(line, &d, sizeof d);
        put("%s", line);
    }
}

static void t1(void)
{
    static const char *const old[] = {
        "9600,n,8,1", "COM1:9600,n,8,1", "COM1: 9600,n,8,1", "com2:1200,e,7,2",
        "COM1 9600,n,8,1", "COM3:9600,n,8,1", "COM9:9600,n,8,1",
        "COM0:9600,n,8,1", "LPT1:9600,n,8,1", "COM1:", "COM1", "", " ",
        "9600", "9600,", "9600,e", "9600,e,7", "9600,,,", "9600,,8", ",n,8,1",
        "11,n,8,1", "15,n,8,1", "30,n,8,1", "60,n,8,1", "12,n,8,1", "24,n,8,1",
        "48,n,8,1", "96,n,8,1", "19,n,8,1", "110,n,8,1", "110", "19200,n,8,1",
        "115200,n,8,1", "115,n,8,1", "230400,n,8,1", "12345,n,8,1", "0,n,8,1",
        "4294967296,n,8,1", "9600,N,8,1", "9600,o,8,1", "9600,m,8,1",
        "9600,s,8,1", "9600,x,8,1", "9600,n,4,1", "9600,n,5,1", "9600,n,5,1.5",
        "9600,n,6,1", "9600,n,8,1.5", "9600,n,8,2", "9600,n,8,3", "9600,n,9,1",
        "9600,n,3,1", "9600,n,8,1,x", "9600,n,8,1,p", "9600,n,8,1,b",
        "9600,n,8,1,r", "9600,n,8,1,e", "9600,n,8,1,n", "9600,n,8,1,",
        "9600,n,8,1,q", "9600, n, 8, 1", "9600 n 8 1", "9600,n,8,1 ",
        "abc", "9600,n,8,1,x,1", "COM1:9600,n,8,1,x"};
    int i;
    for (i = 0; i < sizeof old / sizeof *old; i++) build(old[i], i == 0 || i == 4);
    build("9600,n,8,1,x", 1);
    build("9600,n,8,1,p", 1);
}

static void t2(void)
{
    static const char *const both[] = {
        "baud=9600 parity=n data=8 stop=1", "xon=on", "xon=off", "odsr=on",
        "odsr=off", "octs=on", "octs=off", "dtr=on", "dtr=off", "dtr=hs",
        "rts=on", "rts=off", "rts=hs", "rts=tg", "idsr=on", "idsr=off",
        "to=on", "to=off", "baud=1200", "parity=e", "data=7", "stop=2"};
    static const char *const once[] = {
        "COM1: baud=9600", "COM1 baud=9600", "com1:baud=9600 parity=o",
        "BAUD=2400 PARITY=E DATA=7 STOP=2", "baud = 2400", "baud= 2400",
        "baud=2400,parity=e", "baud=2400, parity=e", "baud=2400;parity=e",
        "  baud=2400  ", "baud=2400\tparity=e", "baud=", "baud", "baud=abc",
        "baud=12", "baud=24", "baud=96", "baud=19", "baud=11", "baud=12345",
        "baud=115200", "parity=x", "parity=", "parity=none", "parity=even",
        "data=4", "data=5", "data=9", "data=x", "stop=1.5", "stop=3", "stop=x",
        "xon=x", "xon=", "dtr=tg", "dtr=x", "rts=x", "octs=x", "odsr=hs",
        "idsr=x", "to=x", "foo=1", "baud=2400 foo=1", "foo=1 baud=2400",
        "baud=2400 baud=1200", "baud=2400 9600", "baud=110", "parity=m data=7",
        "9600,n,8,1 dtr=on", "9600 dtr=on", "stop=1.5 data=5", "data=5 stop=2",
        "baud=1200 parity=n data=8 stop=1 to=off xon=on odsr=on octs=on "
        "dtr=hs rts=hs idsr=on"};
    int i;
    for (i = 0; i < sizeof both / sizeof *both; i++) build(both[i], 1);
    for (i = 0; i < sizeof once / sizeof *once; i++) build(once[i], 0);
}

static void timeouts(const char *text)
{
    char line[300];
    DCB d;
    COMMTIMEOUTS t;
    DWORD e;
    int r;
    memset(&d, 0xAB, sizeof d);
    memset(&t, 0xAB, sizeof t);
    SetLastError(12345);
    r = BuildCommDCBAndTimeoutsA(text, &d, &t);
    e = GetLastError();
    wsprintfA(line, "3 '%s': ret %d error %lu rate %lu timeouts", text, r, e,
              d.BaudRate);
    hex(line, &t, sizeof t);
    put("%s", line);
}

static void t3(void)
{
    static const char *const texts[] = {
        "9600,n,8,1", "9600,n,8,1,p", "9600,n,8,1,x", "baud=9600", "to=on",
        "to=off", "to=x", "baud=9600 to=on", "baud=9600 to=off", "COM1: to=on",
        "foo", ""};
    int i;
    for (i = 0; i < sizeof texts / sizeof *texts; i++) timeouts(texts[i]);
}

/* ---- 4 and 5: the default configuration ---- */
static union { BYTE b[256]; COMMCONFIG c; } cc;

static int get_default(const char *name, const char *port, void *at, DWORD *size)
{
    char line[1000];
    DWORD e;
    int r, i, last = 0;
    memset(&cc, 0xAB, sizeof cc);
    SetLastError(12345);
    r = GetDefaultCommConfigA(port, at, size);
    e = GetLastError();
    for (i = 0; i < sizeof cc; i++)
        if (cc.b[i] != 0xAB) last = i + 1;
    wsprintfA(line, "%s: ret %d error %lu size %lu, bytes", name, r, e,
              size ? *size : 0);
    hex(line, &cc, last);
    put("%s", line);
    return r;
}

static void set_default(const char *name, const char *port, void *at, DWORD size)
{
    DWORD e;
    int r;
    SetLastError(12345);
    r = SetDefaultCommConfigA(port, at, size);
    e = GetLastError();
    put("%s: ret %d error %lu", name, r, e);
}

static void t4(void)
{
    static const DWORD sizes[] = {0, 1, 48, 51, 52, 53, 128, 256};
    static const char *const names[] = {
        "COM1", "com1", "COM1:", "COM2", "COM3", "COM4", "COM9", "LPT1", "NUL",
        "", "\\\\.\\COM1", "COM", "Modem"};
    char name[80];
    DWORD n;
    int i;
    for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        n = sizes[i];
        wsprintfA(name, "4a COM1, size %lu", n);
        get_default(name, "COM1", &cc, &n);
    }
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        n = sizeof cc;
        wsprintfA(name, "4b '%s'", names[i]);
        get_default(name, names[i], &cc, &n);
    }
}

/* The values under the keys where the defaults may be kept. */
static void dump(const char *name, HKEY root, const char *path, int deep)
{
    char v[128], line[900], sub[300];
    BYTE d[256];
    DWORD i, vn, dn, type;
    HKEY k;
    if (RegOpenKeyExA(root, path, 0, KEY_READ, &k)) return;
    for (i = 0;; i++) {
        vn = sizeof v; dn = sizeof d;
        if (RegEnumValueA(k, i, v, &vn, NULL, &type, d, &dn)) break;
        if (type == REG_BINARY) {
            wsprintfA(line, "%s %s: value %s type %lu size %lu", name, path, v,
                      type, dn);
            hex(line, d, dn > 80 ? 80 : dn);
            put("%s", line);
        }
    }
    for (i = 0; deep; i++) {
        if (RegEnumKeyA(k, i, v, sizeof v)) break;
        wsprintfA(sub, "%s\\%s", path, v);
        dump(name, root, sub, deep - 1);
    }
    RegCloseKey(k);
}

static void kept(const char *name)
{
    char v[200];
    dump(name, HKEY_LOCAL_MACHINE,
         "System\\CurrentControlSet\\Services\\Class\\Ports", 1);
    GetProfileStringA("ports", "COM1:", "(none)", v, sizeof v);
    put("%s WIN.INI [ports] COM1: = %s", name, v);
}

static void t5(void)
{
    static COMMCONFIG keep;
    COMMCONFIG c;
    DWORD n = sizeof cc;
    HANDLE h;
    DCB d;
    kept("5a before");
    if (!get_default("5a", "COM1", &cc, &n)) return;
    keep = c = cc.c;
    c.dcb.BaudRate = 2400;
    c.dcb.ByteSize = 7;
    c.dcb.Parity = EVENPARITY;
    c.dcb.StopBits = TWOSTOPBITS;
    c.dcb.EvtChar = 'q';
    set_default("5b COM1, 2400,e,7,2", "COM1", &c, sizeof c);
    n = sizeof cc;
    get_default("5b then", "COM1", &cc, &n);
    kept("5b then");
    h = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0, NULL,
                    OPEN_EXISTING, 0, NULL);
    ZeroMemory(&d, sizeof d);
    GetCommState(h, &d);
    put("5b a port opened then: rate %lu size %d parity %d stop %d EvtChar %02X",
        d.BaudRate, d.ByteSize, d.Parity, d.StopBits, (BYTE)d.EvtChar);
    CloseHandle(h);
    c.dcb.BaudRate = 1200;
    set_default("5c size 0", "COM1", &c, 0);
    set_default("5c size 51", "COM1", &c, 51);
    set_default("5c size 128", "COM1", &c, 128);
    n = sizeof cc;
    get_default("5c then", "COM1", &cc, &n);
    c.dcb.BaudRate = 300;
    c.dwSize = 0;
    set_default("5d dwSize 0", "COM1", &c, sizeof c);
    c.dwSize = sizeof c;
    c.dcb.ByteSize = 3;
    set_default("5d 3 data bits", "COM1", &c, sizeof c);
    n = sizeof cc;
    get_default("5d then", "COM1", &cc, &n);
    set_default("5e COM9", "COM9", &keep, sizeof keep);
    set_default("5e LPT1", "LPT1", &keep, sizeof keep);
    set_default("5e COM1:", "COM1:", &keep, sizeof keep);
    set_default("5f COM1 as before", "COM1", &keep, sizeof keep);
    n = sizeof cc;
    get_default("5f then", "COM1", &cc, &n);
    kept("5f then");
}

/* ---- 6: the dialog ---- */
static int answer;
static HWND owner;
static DWORD probe_process;

static BOOL CALLBACK child(HWND w, LPARAM quiet)
{
    char cls[64], text[100];
    RECT r;
    int i, n;
    GetClassNameA(w, cls, sizeof cls);
    text[0] = 0;
    GetWindowTextA(w, text, sizeof text);
    GetWindowRect(w, &r);
    put("  id %d class %s style %08lX at %ld,%ld to %ld,%ld", GetDlgCtrlID(w),
        cls, GetWindowLongA(w, GWL_STYLE), r.left, r.top, r.right, r.bottom);
    if (!lstrcmpiA(cls, "ComboBox")) {
        n = SendMessageA(w, CB_GETCOUNT, 0, 0);
        put("   %d items, number %d chosen", n,
            (int)SendMessageA(w, CB_GETCURSEL, 0, 0));
        for (i = 0; i < n; i++) {
            text[0] = 0;
            SendMessageA(w, CB_GETLBTEXT, i, (LPARAM)text);
            /* Only the numbers: Windows' words stay out of the log. */
            put("   item %d %s data %08lX", i,
                text[0] >= '0' && text[0] <= '9' ? text : "(a word)",
                (DWORD)SendMessageA(w, CB_GETITEMDATA, i, 0));
        }
    }
    return TRUE;
}

static BOOL CALLBACK top(HWND w, LPARAM found)
{
    char cls[64];
    DWORD p = 0;
    GetWindowThreadProcessId(w, &p);
    GetClassNameA(w, cls, sizeof cls);
    if (p == probe_process && !lstrcmpA(cls, "#32770") && IsWindowVisible(w)) {
        *(HWND *)found = w;
        return FALSE;
    }
    return TRUE;
}

static void wait_for_dialog(HWND *w)
{
    int i;
    *w = NULL;
    for (i = 0; i < 100 && !*w; i++) {
        Sleep(100);
        EnumWindows(top, (LPARAM)w);
    }
}

/* Choose item `number` of each list, or its last one. */
static BOOL CALLBACK choose(HWND w, LPARAM number)
{
    char cls[32];
    int n, id = GetDlgCtrlID(w);
    HWND page = GetParent(w);
    GetClassNameA(w, cls, sizeof cls);
    if (lstrcmpiA(cls, "ComboBox")) return TRUE;
    n = SendMessageA(w, CB_GETCOUNT, 0, 0);
    n = SendMessageA(w, CB_SETCURSEL, number < n ? number : n - 1, 0);
    SendMessageA(page, WM_COMMAND, MAKEWPARAM(id, CBN_SELCHANGE), (LPARAM)w);
    SendMessageA(page, WM_COMMAND, MAKEWPARAM(id, CBN_SELENDOK), (LPARAM)w);
    put("  list %d: item %d chosen", id, n);
    return TRUE;
}

/* 1 OK, 2 Cancel, 4 as 1 and lists the controls, 5 WM_CLOSE, 10 and up
   item 0 and up of each list, and OK. */
static DWORD WINAPI answers(void *unused)
{
    HWND w;
    RECT r;
    wait_for_dialog(&w);
    if (!w) {
        put("  no dialog came");
        return 0;
    }
    Sleep(500);
    if (answer == 4) {
        GetWindowRect(w, &r);
        put("  the dialog: style %08lX ex %08lX size %ld by %ld owner %s",
            GetWindowLongA(w, GWL_STYLE), GetWindowLongA(w, GWL_EXSTYLE),
            r.right - r.left, r.bottom - r.top,
            GetWindow(w, GW_OWNER) == owner ? "ours" : "another");
        put("  our window is %s", IsWindowEnabled(owner) ? "enabled" : "disabled");
        EnumChildWindows(w, child, 0);
    }
    if (answer >= 10) EnumChildWindows(w, choose, answer - 10);
    if (answer == 5) PostMessageA(w, WM_CLOSE, 0, 0);
    else PostMessageA(w, WM_COMMAND, answer == 2 ? IDCANCEL : IDOK, 0);
    return 0;
}

static void dialog(const char *name, const char *port, HWND parent, int how)
{
    char line[600];
    DWORD id, e;
    HANDLE t;
    int r;
    answer = how;
    put("%s:", name);
    t = CreateThread(NULL, 0, answers, NULL, 0, &id);
    SetLastError(12345);
    r = CommConfigDialogA(port, parent, &cc.c);
    e = GetLastError();
    wsprintfA(line, "%s: ret %d error %lu, bytes", name, r, e);
    hex(line, &cc, 52);
    put("%s", line);
    WaitForSingleObject(t, 15000);
    CloseHandle(t);
}

static void fresh(void)
{
    DWORD n = sizeof cc;
    memset(&cc, 0, sizeof cc);
    GetDefaultCommConfigA("COM1", &cc.c, &n);
}

static void t6(void)
{
    DWORD n;
    probe_process = GetCurrentProcessId();
    owner = CreateWindowExA(0, "STATIC", "probe", WS_OVERLAPPED | WS_VISIBLE,
                            0, 0, 200, 60, NULL, NULL, GetModuleHandle(NULL), NULL);
    fresh(); dialog("6a OK, with a window", "COM1", owner, 4);
    fresh(); dialog("6b Cancel", "COM1", owner, 2);
    fresh(); dialog("6c each list's item 0, OK", "COM1", owner, 10);
    fresh(); dialog("6c each list's item 2, OK", "COM1", owner, 12);
    fresh(); dialog("6c each list's item 4, OK", "COM1", owner, 14);
    fresh(); dialog("6c each list's item 1, OK", "COM1", owner, 11);
    fresh(); cc.c.dcb.fOutX = cc.c.dcb.fInX = 0;
    dialog("6c no flow control before, OK", "COM1", owner, 4);
    fresh(); cc.c.dcb.fOutX = cc.c.dcb.fInX = 0;
    cc.c.dcb.fOutxCtsFlow = 1; cc.c.dcb.fRtsControl = RTS_CONTROL_HANDSHAKE;
    dialog("6c RTS and CTS before, OK", "COM1", owner, 4);
    n = sizeof cc;
    {
        static union { BYTE b[256]; COMMCONFIG c; } save;
        save.c = cc.c;
        get_default("6c the default then", "COM1", &cc, &n);
        cc.c = save.c;
    }
    fresh(); dialog("6d no window", "COM1", NULL, 1);
    fresh(); dialog("6e closed", "COM1", owner, 5);
    fresh(); cc.c.dcb.BaudRate = 12345; cc.c.dcb.ByteSize = 3;
    dialog("6f a rate and a size that aren't listed, OK", "COM1", owner, 1);
    fresh(); cc.c.dwSize = 0;
    dialog("6g dwSize 0, OK", "COM1", owner, 1);
    fresh(); dialog("6h COM9", "COM9", owner, 1);
    fresh(); dialog("6i LPT1", "LPT1", owner, 1);
    fresh(); dialog("6j COM3", "COM3", owner, 1);
    DestroyWindow(owner);
}

/* ---- 7: how a port's name opens it (#1135) ---- */
static void t7(void)
{
    static const char *const names[] = {
        "COM1", "COM1:", "com1", "\\\\.\\COM1", "\\\\.\\COM1:", "\\\\.\\COM9",
        "COM9", "AUX", "AUX:", "\\\\.\\AUX", "C:\\COM1", "C:\\PRB\\COM1",
        "COM1.TXT", "C:\\PRB\\AUX", "\\\\.\\LPT1"};
    int i, r;
    DWORD e;
    DCB d;
    HANDLE h, other;
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        SetLastError(12345);
        h = CreateFileA(names[i], GENERIC_READ | GENERIC_WRITE, 0, NULL,
                        OPEN_EXISTING, 0, NULL);
        e = GetLastError();
        if (h == INVALID_HANDLE_VALUE) {
            put("7 '%s': failed, error %lu", names[i], e);
            continue;
        }
        ZeroMemory(&d, sizeof d);
        SetLastError(12345);
        r = GetCommState(h, &d);
        put("7 '%s': opened, error %lu, type %lu, GetCommState ret %d error %lu",
            names[i], e, GetFileType(h), r, GetLastError());
        SetLastError(12345);
        other = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0, NULL,
                            OPEN_EXISTING, 0, NULL);
        put("7 '%s': COM1 beside it %s, error %lu", names[i],
            other == INVALID_HANDLE_VALUE ? "failed" : "opened", GetLastError());
        if (other != INVALID_HANDLE_VALUE) CloseHandle(other);
        CloseHandle(h);
    }
}

typedef void (*SECTION)(void);
static SECTION sections[] = {t1, t2, t3, t4, t7, t5, t6};
static const char *const numbers[] = {"1", "2", "3", "4", "7", "5", "6"};

static DWORD WINAPI run(void *p)
{
    ((SECTION)p)();
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    DWORD id;
    HANDLE t;
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    put("version %08lX", GetVersion());
    for (i = 0; i < sizeof sections / sizeof *sections; i++) {
        t = CreateThread(NULL, 0, run, sections[i], 0, &id);
        if (WaitForSingleObject(t, 150000) != WAIT_OBJECT_0)
            put("section %s given up", numbers[i]);
    }
    put("done");
    CloseHandle(logf);
    return 0;
}
