/* Observe Win16 MSVIDEO._MCIWndRegisterClass and _MCIWndCreate on
 * Windows 98 SE. Writes a tiny silent WAV file to test opening and
 * querying an MCIWnd window directly and through a 16-bit subclass.
 */
#include <windows.h>
#include <string.h>

#define MCIWNDM_GETDEVICEID  (WM_USER + 100)
#define MCIWNDM_SENDSTRING   (WM_USER + 101)
#define MCIWNDM_GETPOSITION  (WM_USER + 102)
#define MCIWNDM_GETSTART     (WM_USER + 103)
#define MCIWNDM_GETLENGTH    (WM_USER + 104)
#define MCIWNDM_GETEND       (WM_USER + 105)
#define MCIWNDM_GETMODE      (WM_USER + 106)
#define MCIWNDM_SETZOOM      (WM_USER + 108)
#define MCIWNDM_GETZOOM      (WM_USER + 109)
#define MCIWNDM_OPEN         (WM_USER + 153)

#define MCI_OPEN             0x0803
#define MCI_CLOSE            0x0804
#define MCI_PLAY             0x0806
#define MCI_SEEK             0x0807
#define MCI_STOP             0x0808
#define MCIWND_START         ((LPARAM)-1L)
#define MCIWND_END           ((LPARAM)-2L)
#define MCIWNDF_NOPLAYBAR    0x0002
#define MCIWNDF_NOERRORDLG   0x4000

typedef BOOL (FAR __cdecl *REG0)(void);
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
    *(WORD *)(wav + 20) = 1;      /* PCM */
    *(WORD *)(wav + 22) = 1;      /* mono */
    *(DWORD *)(wav + 24) = 11025; /* sample rate */
    *(DWORD *)(wav + 28) = 11025; /* byte rate */
    *(WORD *)(wav + 32) = 1;      /* block align */
    *(WORD *)(wav + 34) = 8;      /* bits per sample */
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
    if (msg == MCIWNDM_GETMODE || msg == MCIWNDM_OPEN || msg == MCI_OPEN || msg == MCIWNDM_GETPOSITION)
        ++sub_calls;
    return CallWindowProc((FARPROC)orig_proc, hwnd, msg, wp, lp);
}

LRESULT FAR PASCAL _export host_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(hwnd, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HINSTANCE lib;
    REG0 reg_ord, reg_name;
    CREATE create_ord, create_name;
    WNDCLASS wc;
    BOOL ok, before, after_null, after_inst, after_lib;
    HWND parent, w1, w2, w3, w4;
    char text[64];
    LONG r;
    DWORD st;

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

    memset(&wc, 0, sizeof(wc));
    after_null = GetClassInfo(0, "MCIWndClass", &wc);
    wsprintf(line, "cls_null=%u style=%04X clsextra=%d wndextra=%d bg=%u\r\n",
             after_null != 0, wc.style, wc.cbClsExtra, wc.cbWndExtra,
             (UINT)wc.hbrBackground);
    put(line);

    after_inst = GetClassInfo(inst, "MCIWndClass", &wc);
    after_lib = GetClassInfo(lib, "MCIWndClass", &wc);
    wsprintf(line, "cls_inst=%u cls_lib=%u\r\n", after_inst != 0, after_lib != 0);
    put(line);

    /* Parent window for child MCIWnd checks. */
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = host_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PrbHost";
    RegisterClass(&wc);
    parent = CreateWindow("PrbHost", "Host", WS_OVERLAPPEDWINDOW,
                          0, 0, 200, 200, NULL, NULL, inst, NULL);

    /* 1. Direct CreateWindow("MCIWndClass", ...), as Air Commanders does. */
    w1 = CreateWindow("MCIWndClass", "", WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                      0, 0, 100, 100, parent, NULL, inst, NULL);
    wsprintf(line, "direct_create=%u\r\n", w1 != 0);
    put(line);
    if (w1) {
        r = SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0);
        wsprintf(line, "empty devid=%ld\r\n", r);
        put(line);

        r = SendMessage(w1, MCIWNDM_GETZOOM, 0, 0);
        wsprintf(line, "empty zoom=%ld\r\n", r);
        put(line);

        SendMessage(w1, MCIWNDM_SETZOOM, 0, 200);
        r = SendMessage(w1, MCIWNDM_GETZOOM, 0, 0);
        wsprintf(line, "setzoom200=%ld\r\n", r);
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETMODE, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "empty mode=%ld text=%s\r\n", r, (LPSTR)text);
        put(line);

        r = SendMessage(w1, MCIWNDM_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        wsprintf(line, "open_153=%ld devid=%ld\r\n", r,
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0));
        put(line);

        r = SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\NOFILE.WAV");
        wsprintf(line, "mci_open_missing=%u\r\n", r != 0);
        put(line);

        /* Subclass with a 16-bit WndProc before opening, like PLAYER07.EXE. */
        orig_proc = (WNDPROC)SetWindowLong(w1, GWL_WNDPROC, (LONG)sub_proc);
        sub_calls = 0;
        r = SendMessage(w1, MCI_OPEN, 0, (LPARAM)(LPCSTR)"C:\\PRB\\TEST.WAV");
        wsprintf(line, "mci_open_wav=%ld sub=%u\r\n", r, sub_calls);
        put(line);

        r = SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0);
        wsprintf(line, "wav devid_nz=%u\r\n", r != 0);
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETMODE, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "wav mode=%ld text=%s sub=%u\r\n", r, (LPSTR)text, sub_calls);
        put(line);

        r = SendMessage(w1, MCIWNDM_GETSTART, 0, 0);
        wsprintf(line, "wav start=%ld\r\n", r);
        put(line);
        r = SendMessage(w1, MCIWNDM_GETLENGTH, 0, 0);
        wsprintf(line, "wav length_pos=%u\r\n", r > 0);
        put(line);
        r = SendMessage(w1, MCIWNDM_GETEND, 0, 0);
        wsprintf(line, "wav end_pos=%u\r\n", r > 0);
        put(line);

        memset(text, 'X', sizeof(text));
        text[sizeof(text) - 1] = 0;
        r = SendMessage(w1, MCIWNDM_GETPOSITION, sizeof(text), (LPARAM)(LPSTR)text);
        wsprintf(line, "wav pos=%ld text=%s sub=%u\r\n", r, (LPSTR)text, sub_calls);
        put(line);

        r = SendMessage(w1, MCI_SEEK, 0, MCIWND_END);
        wsprintf(line, "seek_end=%ld\r\n", r);
        put(line);
        r = SendMessage(w1, MCIWNDM_GETPOSITION, 0, 0);
        wsprintf(line, "pos_after_end_pos=%u\r\n", r > 0);
        put(line);

        r = SendMessage(w1, MCI_SEEK, 0, MCIWND_START);
        wsprintf(line, "seek_start=%ld\r\n", r);
        put(line);
        r = SendMessage(w1, MCIWNDM_GETPOSITION, 0, 0);
        wsprintf(line, "pos_after_start=%ld\r\n", r);
        put(line);

        r = SendMessage(w1, MCI_CLOSE, 0, 0);
        wsprintf(line, "close=%ld devid=%ld\r\n", r,
                 SendMessage(w1, MCIWNDM_GETDEVICEID, 0, 0));
        put(line);

        SetWindowLong(w1, GWL_WNDPROC, (LONG)orig_proc);
        DestroyWindow(w1);
    }

    /* 2. _MCIWndCreate with style=0, no parent, no file. */
    w2 = create_ord(NULL, inst, 0, NULL);
    st = w2 ? (DWORD)GetWindowLong(w2, GWL_STYLE) : 0;
    wsprintf(line, "create_top=%u style_hi=%04X style_lo=%04X\r\n",
             w2 != 0, (UINT)(st >> 16), (UINT)(st & 0xFFFF));
    put(line);
    if (w2) DestroyWindow(w2);

    /* 3. _MCIWndCreate with style=0, child of parent, no file. */
    w3 = create_ord(parent, inst, 0, NULL);
    st = w3 ? (DWORD)GetWindowLong(w3, GWL_STYLE) : 0;
    wsprintf(line, "create_child=%u style_hi=%04X style_lo=%04X\r\n",
             w3 != 0, (UINT)(st >> 16), (UINT)(st & 0xFFFF));
    put(line);
    if (w3) DestroyWindow(w3);

    /* 4. _MCIWndCreate with file. */
    w4 = create_ord(parent, inst, WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                    "C:\\PRB\\TEST.WAV");
    wsprintf(line, "create_wav=%u devid_nz=%u len_pos=%u\r\n",
             w4 != 0,
             w4 ? (SendMessage(w4, MCIWNDM_GETDEVICEID, 0, 0) != 0) : 0,
             w4 ? (SendMessage(w4, MCIWNDM_GETLENGTH, 0, 0) > 0) : 0);
    put(line);
    if (w4) DestroyWindow(w4);

    if (parent) DestroyWindow(parent);
    FreeLibrary(lib);
    put("done\r\n");
    return 0;
}
