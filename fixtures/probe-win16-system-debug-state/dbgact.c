#define STRICT
#include <windows.h>

typedef LONG (WINAPI *DebugStateProc)(void);

static DebugStateProc debug_state;
static HWND sibling, dialog;

static void put(LPCSTR line) {
    HFILE out = _lopen("C:\\PRB\\DBGACT.TXT", OF_WRITE);
    if (out != HFILE_ERROR) {
        _llseek(out, 0, 2);
        _lwrite(out, line, lstrlen(line));
        _lclose(out);
    }
}

static void record(LPCSTR phase) {
    char text[144];
    HWND active = GetActiveWindow();
    wsprintf(text, "%s dialog-live=%u dialog-visible=%u active-dialog=%u active-sibling=%u state=%02X\r\n",
             phase, (unsigned)IsWindow(dialog),
             (unsigned)IsWindowVisible(dialog),
             (unsigned)(active && active == dialog),
             (unsigned)(active && active == sibling),
             (unsigned)((DWORD)debug_state() & 0x001f));
    put(text);
}

BOOL CALLBACK _export dialog_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    (void)wp;
    (void)lp;
    if (msg == WM_INITDIALOG) {
        dialog = hwnd;
        record("init");
        return TRUE;
    }
    if (msg == WM_DESTROY) record("destroy");
    return FALSE;
}

#pragma pack(push, 1)
static const struct {
    DWORD style;
    BYTE items;
    short x, y, width, height;
    BYTE menu, class_name;
    char title[13];
} template = {
    WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
    0, 10, 10, 100, 40, 0, 0, "Owned dialog"
};
#pragma pack(pop)

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    HMODULE user = GetModuleHandle("USER");
    HFILE out;
    DLGPROC proc;
    (void)previous;
    (void)cmd;
    (void)show;
    debug_state = (DebugStateProc)GetProcAddress(user, MAKEINTRESOURCE(231));
    if (!debug_state) return 1;
    out = _lcreat("C:\\PRB\\DBGACT.TXT", 0);
    if (out == HFILE_ERROR) return 2;
    _lclose(out);

    sibling = CreateWindow("STATIC", "Owned ordinary window",
                           WS_OVERLAPPEDWINDOW, 250, 10, 220, 160,
                           NULL, NULL, instance, NULL);
    if (!sibling) return 3;
    ShowWindow(sibling, SW_SHOW);
    SetActiveWindow(sibling);

    proc = (DLGPROC)MakeProcInstance((FARPROC)dialog_proc, instance);
    dialog = CreateDialogIndirect(instance, &template, sibling, proc);
    if (!dialog) return 4;
    SetActiveWindow(dialog);
    record("dialog-active");
    SetActiveWindow(sibling);
    record("sibling-active");
    SetActiveWindow(dialog);
    record("dialog-reactive");
    DestroyWindow(dialog);
    FreeProcInstance((FARPROC)proc);
    DestroyWindow(sibling);
    put("done\r\n");
    return 0;
}
