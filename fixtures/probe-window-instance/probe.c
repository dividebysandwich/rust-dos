#include <windows.h>

static HANDLE file;
static HINSTANCE exe;
static const char *test;

static int instance(HWND w) {
    HINSTANCE h = (HINSTANCE)GetWindowLongA(w, GWL_HINSTANCE);
    return h == exe ? 1 : h ? 2 : 0;
}

static void check(HWND parent, HWND child) {
    char line[120];
    DWORD wrote;
    HBITMAP image = (HBITMAP)SendMessageA(child, STM_GETIMAGE, IMAGE_BITMAP, 0);
    BITMAP bm;
    int width = GetObjectA(image, sizeof bm, &bm) ? bm.bmWidth : 0;
    int n = wsprintfA(line, "%s parent=%d child=%d width=%d\r\n", test,
                      instance(parent), instance(child), width);
    WriteFile(file, line, n, &wrote, NULL);
}

static INT_PTR CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_INITDIALOG) {
        check(w, GetDlgItem(w, 200));
        if (lp) EndDialog(w, 1);
        return TRUE;
    }
    return FALSE;
}

static LRESULT CALLBACK observe(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_NCCREATE || msg == WM_CREATE) {
        CREATESTRUCTA *cs = (CREATESTRUCTA *)lp;
        char line[120];
        DWORD wrote;
        int n = wsprintfA(line, "%s %s stored=%d struct=%d\r\n", test,
                          msg == WM_NCCREATE ? "nc" : "create", instance(w),
                          cs->hInstance == exe ? 1 : cs->hInstance ? 2 : 0);
        WriteFile(file, line, n, &wrote, NULL);
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static WNDCLASSA wc;
void entry(void) {
    DWORD wrote;
    HWND w, c;
    int i;
    const char *name = MAKEINTRESOURCEA(110);
    const DLGTEMPLATE *tmpl;
    exe = GetModuleHandleA(NULL);
    tmpl = LockResource(LoadResource(exe, FindResourceA(exe, name, RT_DIALOG)));
    file = CreateFileA("C:\\DTEST\\OUT.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    wc.lpfnWndProc = observe;
    wc.hInstance = exe;
    wc.lpszClassName = "Observe";
    RegisterClassA(&wc);
    for (i = 0; i < 2; i++) {
        HINSTANCE h = i ? exe : NULL;
        test = i ? "popup exe" : "popup null";
        w = CreateWindowExA(0, "Observe", "", WS_POPUP, 0, 0, 30, 30,
                            NULL, NULL, h, NULL);
        test = i ? "custom child exe" : "custom child null";
        c = CreateWindowExA(0, "Observe", "", WS_CHILD, 0, 0, 20, 20,
                            w, NULL, h, NULL);
        DestroyWindow(w);
        test = i ? "modal exe" : "modal null";
        DialogBoxParamA(h, name, NULL, dialog, 1);
        test = i ? "modal indirect exe" : "modal indirect null";
        DialogBoxIndirectParamA(h, tmpl, NULL, dialog, 1);
        test = i ? "modeless exe" : "modeless null";
        w = CreateDialogParamA(h, name, NULL, dialog, 0);
        DestroyWindow(w);
        test = i ? "modeless indirect exe" : "modeless indirect null";
        w = CreateDialogIndirectParamA(h, tmpl, NULL, dialog, 0);
        DestroyWindow(w);
        test = i ? "child exe" : "child null";
        w = CreateWindowA("Static", "", WS_POPUP, 0, 0, 30, 30,
                          NULL, NULL, exe, NULL);
        c = CreateWindowA("Static", "#101", WS_CHILD | SS_BITMAP,
                          0, 0, 20, 20, w, NULL, h, NULL);
        check(w, c);
        DestroyWindow(w);
    }
    WriteFile(file, "done\r\n", 6, &wrote, NULL);
    CloseHandle(file);
    ExitProcess(0);
}
