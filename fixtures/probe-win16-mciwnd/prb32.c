/* Observe 32-bit MSVFW32.DLL MCIWnd and USER32 GetClassInfoA/ExA/GetClassLongA
 * CS_GLOBALCLASS behaviour on Windows 98 SE. Appends to C:\PRB\PRB.TXT and
 * writes the closing "done" marker.
 */
#include <windows.h>
#include <string.h>

#define MCIWNDM_GETDEVICEID  (WM_USER + 100)
#define MCIWNDM_GETPOSITIONA (WM_USER + 102)
#define MCIWNDM_GETSTART     (WM_USER + 103)
#define MCIWNDM_GETLENGTH    (WM_USER + 104)
#define MCIWNDM_GETEND       (WM_USER + 105)
#define MCIWNDM_GETMODEA     (WM_USER + 106)
#define MCIWNDM_SETZOOM      (WM_USER + 108)
#define MCIWNDM_GETZOOM      (WM_USER + 109)
#define MCIWNDM_OPENA        (WM_USER + 153)

#define MCI_OPEN             0x0803
#define MCI_CLOSE            0x0804
#define MCIWNDF_NOPLAYBAR    0x0002
#define MCIWNDF_NOERRORDLG   0x4000

typedef BOOL (__cdecl *REG32)(void);
typedef HWND (__cdecl *CREATE32)(HWND, HINSTANCE, DWORD, LPCSTR);

static char line[256];

static void put(LPCSTR s)
{
    HANDLE h = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (h != INVALID_HANDLE_VALUE) {
        DWORD n;
        SetFilePointer(h, 0, NULL, FILE_END);
        WriteFile(h, s, lstrlenA(s), &n, NULL);
        CloseHandle(h);
    }
}

static LRESULT CALLBACK host_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static void log_cls32(LPCSTR tag, HINSTANCE inst, LPCSTR name, HWND hwnd)
{
    WNDCLASSA wc;
    WNDCLASSEXA wce;
    BOOL ok1, ok2;
    DWORD gcl = hwnd ? GetClassLongA(hwnd, GCL_STYLE) : 0;
    memset(&wc, 0, sizeof(wc));
    memset(&wce, 0, sizeof(wce));
    wce.cbSize = sizeof(wce);
    ok1 = GetClassInfoA(inst, name, &wc);
    ok2 = GetClassInfoExA(inst, name, &wce);
    wsprintfA(line, "%s info=%u/%08lX ex=%u/%08lX gcl=%08lX wndextra=%d bg=%u\r\n",
              tag, ok1 != 0, (DWORD)wc.style, ok2 != 0, (DWORD)wce.style,
              gcl, wc.cbWndExtra, (UINT)(DWORD)wc.hbrBackground);
    put(line);
}

static void log_style32(LPCSTR tag, HWND w)
{
    DWORD st = w ? (DWORD)GetWindowLongA(w, GWL_STYLE) : 0;
    wsprintfA(line, "%s=%u style=%08lX\r\n", tag, w != NULL, st);
    put(line);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE lib;
    REG32 reg;
    CREATE32 create;
    WNDCLASSA wc;
    HWND parent, w_loc, w_glb, w_btn, w1, w2, w3, w4, w5;
    char text[64];
    LRESULT r;

    (void)prev;
    (void)cmd;
    (void)show;

    /* 1. USER32 GetClassInfoA/ExA/GetClassLongA CS_GLOBALCLASS rules. */
    memset(&wc, 0, sizeof(wc));
    wc.style = CS_DBLCLKS;
    wc.lpfnWndProc = host_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PrbLocal32";
    RegisterClassA(&wc);
    w_loc = CreateWindowA("PrbLocal32", "", WS_OVERLAPPEDWINDOW,
                          0, 0, 50, 50, NULL, NULL, inst, NULL);
    log_cls32("cls32_local_init", inst, "PrbLocal32", w_loc);
    SetClassLongA(w_loc, GCL_STYLE, CS_GLOBALCLASS | CS_DBLCLKS);
    log_cls32("cls32_local_setg", inst, "PrbLocal32", w_loc);

    memset(&wc, 0, sizeof(wc));
    wc.style = CS_GLOBALCLASS | CS_DBLCLKS;
    wc.lpfnWndProc = host_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "PrbGlobal32";
    RegisterClassA(&wc);
    w_glb = CreateWindowA("PrbGlobal32", "", WS_OVERLAPPEDWINDOW,
                          0, 0, 50, 50, NULL, NULL, inst, NULL);
    log_cls32("cls32_global_init", inst, "PrbGlobal32", w_glb);
    SetClassLongA(w_glb, GCL_STYLE, CS_DBLCLKS);
    log_cls32("cls32_global_clrg", inst, "PrbGlobal32", w_glb);

    w_btn = CreateWindowA("Button", "B", WS_CHILD, 0, 0, 20, 20, w_loc, NULL, inst, NULL);
    log_cls32("cls32_button", NULL, "Button", w_btn);

    parent = w_loc;

    /* 2. MSVFW32.DLL MCIWnd checks. */
    lib = LoadLibraryA("MSVFW32.DLL");
    wsprintfA(line, "w32_load=%u\r\n", lib != NULL);
    put(line);
    if (lib) {
        reg = (REG32)GetProcAddress(lib, "MCIWndRegisterClass");
        create = (CREATE32)GetProcAddress(lib, "MCIWndCreateA");
        wsprintfA(line, "w32_reg=%u\r\n", reg ? reg() : 0);
        put(line);

        w1 = CreateWindowA("MCIWndClass", "", WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                           0, 0, 100, 100, parent, NULL, inst, NULL);
        log_cls32("w32_mciwnd_cls", NULL, "MCIWndClass", w1);
        memset(&wc, 0, sizeof(wc));
        if (GetClassInfoA(NULL, "MCIWndClass", &wc)) {
            HCURSOR arrow = LoadCursorA(NULL, IDC_ARROW);
            wsprintfA(line, "w32_mciwnd_extra clsextra=%d icon=%u cur_arrow=%u menu=%u\r\n",
                      wc.cbClsExtra, wc.hIcon != NULL, wc.hCursor == arrow,
                      wc.lpszMenuName != NULL);
            put(line);
        }
        log_style32("w32_direct", w1);
        if (w1) {
            memset(text, 'X', sizeof(text));
            text[sizeof(text) - 1] = 0;
            r = SendMessageA(w1, MCIWNDM_GETMODEA, sizeof(text), (LPARAM)text);
            wsprintfA(line, "w32_empty mode=%ld text=%s mode_null=%ld devid=%ld zoom=%ld\r\n",
                      (long)r, text,
                      (long)SendMessageA(w1, MCIWNDM_GETMODEA, 0, 0),
                      (long)SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0),
                      (long)SendMessageA(w1, MCIWNDM_GETZOOM, 0, 0));
            put(line);

            r = SendMessageA(w1, MCIWNDM_SETZOOM, 0, 200);
            wsprintfA(line, "w32_empty setzoom200=%ld zoom=%ld\r\n",
                      (long)r, (long)SendMessageA(w1, MCIWNDM_GETZOOM, 0, 0));
            put(line);

            memset(text, 'X', sizeof(text));
            text[sizeof(text) - 1] = 0;
            r = SendMessageA(w1, MCIWNDM_GETPOSITIONA, sizeof(text), (LPARAM)text);
            wsprintfA(line, "w32_empty pos=%ld text=%s start=%ld len=%ld end=%ld close=%ld\r\n",
                      (long)r, text,
                      (long)SendMessageA(w1, MCIWNDM_GETSTART, 0, 0),
                      (long)SendMessageA(w1, MCIWNDM_GETLENGTH, 0, 0),
                      (long)SendMessageA(w1, MCIWNDM_GETEND, 0, 0),
                      (long)SendMessageA(w1, MCI_CLOSE, 0, 0));
            put(line);

            r = SendMessageA(w1, MCI_OPEN, 0, (LPARAM)"C:\\PRB\\TEST.WAV");
            wsprintfA(line, "w32_mci_open=%ld devid=%ld\r\n",
                      (long)r, (long)SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0));
            put(line);

            r = SendMessageA(w1, MCIWNDM_OPENA, 0, 0);
            wsprintfA(line, "w32_opena_null=%ld devid=%ld\r\n",
                      (long)r, (long)SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0));
            put(line);

            r = SendMessageA(w1, MCIWNDM_OPENA, 0, (LPARAM)"C:\\PRB\\TEST.WAV");
            wsprintfA(line, "w32_opena=%ld devid_nz=%u\r\n",
                      (long)r, SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
            put(line);

            r = SendMessageA(w1, MCI_OPEN, 0, (LPARAM)"C:\\PRB\\NOFILE.WAV");
            wsprintfA(line, "w32_mci_open_while_open=%ld devid_nz=%u\r\n",
                      (long)r, SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
            put(line);

            r = SendMessageA(w1, MCIWNDM_OPENA, 0, 0);
            wsprintfA(line, "w32_opena_null_while_open=%ld devid_nz=%u\r\n",
                      (long)r, SendMessageA(w1, MCIWNDM_GETDEVICEID, 0, 0) != 0);
            put(line);

            DestroyWindow(w1);
        }

        if (create) {
            w2 = create(NULL, inst, 0, NULL);
            log_style32("w32_create_top", w2);
            if (w2) DestroyWindow(w2);

            w3 = create(parent, inst, 0, NULL);
            log_style32("w32_create_child", w3);
            if (w3) DestroyWindow(w3);

            w4 = create(NULL, inst, MCIWNDF_NOPLAYBAR, NULL);
            log_style32("w32_create_low", w4);
            if (w4) DestroyWindow(w4);

            w5 = create(parent, inst, WS_CHILD | MCIWNDF_NOPLAYBAR | MCIWNDF_NOERRORDLG,
                        "C:\\PRB\\TEST.WAV");
            log_style32("w32_create_wav", w5);
            if (w5) DestroyWindow(w5);
        }
        FreeLibrary(lib);
    }

    if (w_btn) DestroyWindow(w_btn);
    if (w_glb) DestroyWindow(w_glb);
    if (w_loc) DestroyWindow(w_loc);
    put("done\r\n");
    return 0;
}
