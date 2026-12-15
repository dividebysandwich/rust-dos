/* Observe Win16 MSVIDEO._MCIWndRegisterClass and _MCIWndCreate on
 * Windows 98 SE, then launch PRB32.EXE to observe 32-bit MSVFW32.DLL
 * and USER32 GetClassInfoA/GetClassInfoExA/GetClassLongA on the same
 * system. Writes a tiny silent WAV file; no game files are used.
 */
#include <windows.h>
#include <string.h>

#define MCIWNDM_GETDEVICEID  (WM_USER + 100)
#define MCIWNDM_GETPOSITION  (WM_USER + 102)
#define MCIWNDM_GETSTART     (WM_USER + 103)
#define MCIWNDM_GETLENGTH    (WM_USER + 104)
#define MCIWNDM_GETEND       (WM_USER + 105)
#define MCIWNDM_GETMODE      (WM_USER + 106)
#define MCIWNDM_SETZOOM      (WM_USER + 108)
#define MCIWNDM_GETZOOM      (WM_USER + 109)
#define MCIWNDM_OPENA        (WM_USER + 153)

#define MCI_OPEN             0x0803
#define MCI_CLOSE            0x0804
#define MCI_PLAY             0x0806
#define MCI_SEEK             0x0807
#define MCI_STOP             0x0808
#define MCI_PAUSE            0x0809
#define MCI_RESUME           0x0855
#define MCIWND_START         ((LPARAM)-1L)
#define MCIWND_END           ((LPARAM)-2L)
#define MCIWNDF_NOPLAYBAR    0x0002
#define MCIWNDF_NOERRORDLG   0x4000

typedef BOOL (FAR __cdecl *REG0)(void);
typedef BOOL (FAR __cdecl *REG1)(HINSTANCE);
typedef HWND (FAR __cdecl *CREATE)(HWND, HINSTANCE, DWORD, LPCSTR);

static char line[256];
static WNDPROC orig_proc;
static unsigned sub_calls;

static void put(LPCSTR s)
{
    OFSTRUCT of;
    HFILE f = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_WRITE);
    if (f == HFILE_ERROR)
        f = OpenFile("C:\\PRB\\PRB.TXT", &of, OF_CREATE | OF_WRITE);
    _llseek(f, 0, 2);
    _lwrite(f, s, lstrlen(s));
    _lclose(f);
}

static void write_wav(LPCSTR path)
{
    static BYTE wav[44 + 4410];
    OFSTRUCT of;
    HFILE f;
    DWORD data_len = 4410;
    DWORD riff_len = 36 + data_len;
    memset(wav, 0x80, sizeof(wav));
    memcpy(wav + 0, "RIFF", 4);
    *(DWORD *)(wav + 4) = riff_len;
    memcpy(wav + 8, "WAVEfmt ", 8);
    *(DWORD *)(wav + 16) = 16;
    *(WORD *)(wav + 20) = 1;
    *(WORD *)(wav + 22) = 1;
    *(DWORD *)(wav + 24) = 11025;
    *(DWORD *)(wav + 28) = 11025;
    *(WORD *)(wav + 32) = 1;
    *(WORD *)(wav + 34) = 8;
    memcpy(wav + 36, "data", 4);
    *(DWORD *)(wav + 40) = data_len;
    f = OpenFile(path, &of, OF_CREATE | OF_WRITE);
    if (f != HFILE_ERROR) {
        _lwrite(f, wav, sizeof(wav));
        _lclose(f);
    }
}

LRESULT FAR PASCAL _export sub_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == MCIWNDM_GETMODE || msg == MCIWNDM_OPENA || msg == MCI_OPEN || msg == MCIWNDM_GETPOSITION)
        ++sub_calls;
    return CallWindowProc((FARPROC)orig_proc, hwnd, msg, wp, lp);
}

LRESULT FAR PASCAL _export host_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void log_style(LPCSTR tag, HWND w)
{
    DWORD st = w ? (DWORD)GetWindowLong(w, GWL_STYLE) : 0;
    wsprintf(line, "%s=%u style_hi=%04X style_lo=%04X\r\n",
             tag, w != 0, (UINT)(st >> 16), (UINT)(st & 0xFFFF));
    put(line);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HINSTANCE lib;
    REG0 reg_ord, reg_name;
    CREATE create_ord, create_name;
    WNDCLASS wc, wc2;
    BOOL ok, before, after_null, after_inst, after_lib;
    HWND parent, w1, w2, w3, w4, w5, w6, w7, w8;
    HCURSOR arrow;
    char text[64];
    LONG r, r2;

    (void)prev;
    (void)cmd;
    (void)show;

    write_wav("C:\\PRB\\TEST.WAV");

    lib = LoadLibrary("MSVIDEO.DLL");
    wsprintf(line, "load=%u\r\n", lib >= HINSTANCE_ERROR ? 1 : 0);
    put(line);
    if (lib < HINSTANCE_ERROR) {
        put("done\r\n");
        return 0;
    }

    reg_ord = (REG0)GetProcAddress(lib, MAKEINTRESOURCE(251));
    reg_name = (REG0)GetProcAddress(lib, "_MCIWndRegisterClass");
    create_ord = (CREATE)GetProcAddress(lib, MAKEINTRESOURCE(250));
    create_name = (CREATE)GetProcAddress(lib, "_MCIWndCreate");
    wsprintf(line, "proc reg_ord=%u reg_same=%u create_ord=%u create_same=%u\r\n",
             reg_ord != 0, reg_ord == reg_name,
             create_ord != 0, create_ord == create_name);
    put(line);

    before = GetClassInfo(0, "MCIWndClass", &wc);
    wsprintf(line, "before_reg=%u\r\n", before != 0);
    put(line);

    ok = reg_ord();
    wsprintf(line, "reg1=%u\r\n", ok);
    put(line);
    ok = reg_ord();
    wsprintf(line, "reg2=%u\r\n", ok);
    put(line);

    arrow = LoadCursor(0, IDC_ARROW);
    memset(&wc, 0, sizeof(wc));
    after_null = GetClassInfo(0, "MCIWndClass", &wc);
    wsprintf(line, "cls_null=%u style=%04X clsextra=%d wndextra=%d bg=%u icon=%u cur_arrow=%u menu=%u hinst_lib=%u\r\n",
             after_null != 0, wc.style, wc.cbClsExtra, wc.cbWndExtra,
             (UINT)wc.hbrBackground, wc.hIcon != 0, wc.hCursor == arrow,
             wc.lpszMenuName != 0, wc.hInstance == lib);
    put(line);

    memset(&wc2, 0, sizeof(wc2));
    after_inst = GetClassInfo(inst, "MCIWndClass", &wc2);
    wsprintf(line, "cls_inst=%u style=%04X\r\n", after_inst != 0, wc2.style);
    put(line);
    memset(&wc2, 0, sizeof(wc2));
    after_lib = GetClassInfo(lib, "MCIWndClass", &wc2);
    wsprintf(line, "cls_lib=%u style=%04X\r\n", after_lib != 0, wc2.style);
    put(line);

    /* Compare GetClassInfo style on local, app-global, and Button classes. */
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = host_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PrbHost";
    RegisterClass(&wc);
    memset(&wc2, 0, sizeof(wc2));
    GetClassInfo(inst, "PrbHost", &wc2);
    wsprintf(line, "cls16_local style=%04X\r\n", wc2.style);
    put(line);

    memset(&wc, 0, sizeof(wc));
    wc.style = CS_GLOBALCLASS | CS_DBLCLKS;
    wc.lpfnWndProc = host_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PrbGlobal16";
    RegisterClass(&wc);
    memset(&wc2, 0, sizeof(wc2));
    GetClassInfo(inst, "PrbGlobal16", &wc2);
    wsprintf(line, "cls16_global style=%04X\r\n", wc2.style);
    put(line);

    memset(&wc2, 0, sizeof(wc2));
    GetClassInfo(0, "Button", &wc2);
    wsprintf(line, "cls16_button style=%04X\r\n", wc2.style);
    put(line);

    parent = CreateWindow("PrbHost", "Host", WS_OVERLAPPEDWINDOW,
                          0, 0, 200, 200, NULL, NULL, inst, NULL);

    /* 1. Direct CreateWindow("MCIWndClass", ...), as Air Commanders does. */
    w1 = CreateWindow("MCIWndClass", "", WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                      0, 0, 100, 100, parent, NULL, inst, NULL);
    log_style("direct_create", w1);
    if (w1) {
        wsprintf(line, "empty devid=%ld zoom=%ld\r\n",
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0),
                 SendMessage(w1, MCIWNDM_GETZOOM, 0, 0));
        put(line);

        r = SendMessage(w1, MCIWNDM_SETZOOM, 0, 200);
        wsprintf(line, "empty setzoom200_ret=%ld zoom=%ld\r\n",
                 r, SendMessage(w1, MCIWNDM_GETZOOM, 0, 0));
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETMODE, sizeof(text), (LPARAM)(LPSTR)text);
        r2 = SendMessage(w1, MCIWNDM_GETMODE, 0, 0);
        wsprintf(line, "empty mode=%ld text=%s mode_null=%ld\r\n", r, (LPSTR)text, r2);
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETPOSITION, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "empty pos=%ld text=%s start=%ld len=%ld end=%ld close=%ld\r\n",
                 r, (LPSTR)text,
                 SendMessage(w1, MCIWNDM_GETSTART, 0, 0),
                 SendMessage(w1, MCIWNDM_GETLENGTH, 0, 0),
                 SendMessage(w1, MCIWNDM_GETEND, 0, 0),
                 SendMessage(w1, MCI_CLOSE, 0, 0));
        put(line);

        r = SendMessage(w1, MCIWNDM_OPENA, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        wsprintf(line, "empty open_153=%ld devid=%ld\r\n", r,
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0));
        put(line);

        r = SendMessage(w1, MCI_OPEN, 0, 0);
        wsprintf(line, "mci_open_null=%ld devid=%ld\r\n", r,
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0));
        put(line);

        r = SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\NOFILE.WAV");
        wsprintf(line, "mci_open_missing=%u\r\n", r != 0);
        put(line);

        /* Subclass with a 16-bit WndProc before opening, like PLAYER07.EXE. */
        orig_proc = (WNDPROC)SetWindowLong(w1, GWL_WNDPROC, (LONG)sub_proc);
        sub_calls = 0;
        r = SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        wsprintf(line, "mci_open_wav=%ld sub=%u devid_nz=%u\r\n",
                 r, sub_calls, SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
        put(line);

        /* Re-opening over an open device closes the old one and succeeds. */
        r = SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        wsprintf(line, "mci_reopen_wav=%ld devid_nz=%u\r\n",
                 r, SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
        put(line);

        /* WM_USER+153 while open still returns 0 and leaves device open. */
        r = SendMessage(w1, MCIWNDM_OPENA, 0, (LPARAM)(LPCSTR)"C:\\PRB\\NOFILE.WAV");
        wsprintf(line, "open_153_while_open=%ld devid_nz=%u\r\n",
                 r, SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
        put(line);

        /* MCI_OPEN(0, 0) while a device is already open. */
        r = SendMessage(w1, MCI_OPEN, 0, 0);
        wsprintf(line, "mci_open_null_while_open=%ld devid_nz=%u\r\n",
                 r, SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
        put(line);
        if (SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0) == 0) {
            SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        }

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETMODE, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "wav mode=%ld text=%s sub=%u\r\n", r, (LPSTR)text, sub_calls);
        put(line);

        memset(text, 'X', sizeof(text));
        text[4] = 0;
        r = SendMessage(w1, MCIWNDM_GETMODE, 4, (LPARAM)(LPSTR)text);
        r2 = SendMessage(w1, MCIWNDM_GETMODE, 0, 0);
        wsprintf(line, "wav mode_small=%ld text=%s mode_null=%ld\r\n", r, (LPSTR)text, r2);
        put(line);

        wsprintf(line, "wav start=%ld len_pos=%u end_pos=%u\r\n",
                 SendMessage(w1, MCIWNDM_GETSTART, 0, 0),
                 SendMessage(w1, MCIWNDM_GETLENGTH, 0, 0) > 0,
                 SendMessage(w1, MCIWNDM_GETEND, 0, 0) > 0);
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETPOSITION, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "wav pos=%ld text=%s sub=%u\r\n", r, (LPSTR)text, sub_calls);
        put(line);

        wsprintf(line, "wav play=%ld pause=%ld resume=%ld stop=%ld\r\n",
                 SendMessage(w1, MCI_PLAY, 0, 0),
                 SendMessage(w1, MCI_PAUSE, 0, 0),
                 SendMessage(w1, MCI_RESUME, 0, 0),
                 SendMessage(w1, MCI_STOP, 0, 0));
        put(line);

        r = SendMessage(w1, MCI_SEEK, 0, MCIWND_END);
        wsprintf(line, "seek_end=%ld pos_pos=%u\r\n",
                 r, SendMessage(w1, MCIWNDM_GETPOSITION, 0, 0) > 0);
        put(line);

        r = SendMessage(w1, MCI_SEEK, 0, MCIWND_START);
        wsprintf(line, "seek_start=%ld pos=%ld\r\n",
                 r, SendMessage(w1, MCIWNDM_GETPOSITION, 0, 0));
        put(line);

        r = SendMessage(w1, MCI_CLOSE, 0, 0);
        wsprintf(line, "close=%ld devid=%ld\r\n", r,
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0));
        put(line);

        SetWindowLong(w1, GWL_WNDPROC, (LONG)orig_proc);
        DestroyWindow(w1);
    }

    /* 2..8. _MCIWndCreate style, hInstance, and file variations. */
    w2 = create_ord(NULL, inst, 0, NULL);
    log_style("create_top", w2);
    if (w2) DestroyWindow(w2);

    w3 = create_ord(parent, inst, 0, NULL);
    log_style("create_child", w3);
    if (w3) DestroyWindow(w3);

    w4 = create_ord(parent, inst, WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                    "C:\\PRB\\TEST.WAV");
    log_style("create_wav", w4);
    wsprintf(line, "create_wav_dev=%u len_pos=%u\r\n",
             w4 ? (SendMessage(w4, MCIWNDM_GETDEVICEID, 0, 0) != 0) : 0,
             w4 ? (SendMessage(w4, MCIWNDM_GETLENGTH, 0, 0) > 0) : 0);
    put(line);
    if (w4) DestroyWindow(w4);

    w5 = create_ord(NULL, inst, MCIWNDF_NOPLAYBAR, NULL);
    log_style("create_low_only", w5);
    if (w5) DestroyWindow(w5);

    w6 = create_ord(parent, 0, 0, NULL);
    log_style("create_null_inst", w6);
    if (w6) DestroyWindow(w6);

    w7 = create_ord(parent, inst, WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                    "C:\\PRB\\NOFILE.WAV");
    wsprintf(line, "create_missing=%u devid=%ld\r\n",
             w7 != 0, w7 ? SendMessage(w7, MCIWNDM_GETDEVICEID, 0, 0) : -1L);
    put(line);
    if (w7) DestroyWindow(w7);

    w8 = create_ord(parent, inst, WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG, "");
    wsprintf(line, "create_empty_str=%u devid=%ld\r\n",
             w8 != 0, w8 ? SendMessage(w8, MCIWNDM_GETDEVICEID, 0, 0) : -1L);
    put(line);
    if (w8) DestroyWindow(w8);

    if (parent) DestroyWindow(parent);
    FreeLibrary(lib);

    put("---win32---\r\n");
    if (WinExec("C:\\PRB\\PRB32.EXE", SW_SHOWNORMAL) < 32) {
        put("prb32_exec_failed\r\n");
        put("done\r\n");
    }
    return 0;
}
