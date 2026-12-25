/* What USER32 makes of window handles that aren't a window's, as the
 * owner or parent of new windows and in other calls. See README.md. */
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>

static HWND ours, child;
static HANDLE inst;

static void put(const char *form, ...)
{
    char line[600];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA("C:\\PRB\\OWNER.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &n, 0);
    CloseHandle(f);
}

static const char *name(HWND w)
{
    static char other[4][20];
    static int k;
    if (!w)
        return "none";
    if (w == ours)
        return "ours";
    if (w == child)
        return "child";
    if (w == GetDesktopWindow())
        return "desktop";
    k = (k + 1) & 3;
    sprintf(other[k], "%08lX", (DWORD)w);
    return other[k];
}

/* Finds the box, notes its owner and closes it. */
static DWORD WINAPI finder(void *title)
{
    int i;
    for (i = 0; i < 40; i++) {
        HWND b = FindWindowA("#32770", title);
        if (b) {
            Sleep(200);
            put("  box: visible %d owner %s parent %s ours enabled %d",
                IsWindowVisible(b), name(GetWindow(b, GW_OWNER)),
                name(GetParent(b)), IsWindowEnabled(ours));
            PostMessageA(b, WM_CLOSE, 0, 0);
            return 0;
        }
        Sleep(50);
    }
    put("  no box");
    return 0;
}

static void box(const char *what, HWND owner)
{
    DWORD id;
    int r;
    DWORD e;
    HANDLE t;
    put("MessageBoxA, %s:", what);
    t = CreateThread(0, 0, finder, "Owner probe", 0, &id);
    SetLastError(4242);
    r = MessageBoxA(owner, "Text", "Owner probe", MB_ICONEXCLAMATION);
    e = GetLastError();
    WaitForSingleObject(t, INFINITE);
    CloseHandle(t);
    put("  result %d error %lu", r, e);
}

static void make(const char *what, HWND owner)
{
    static const DWORD styles[] = {WS_POPUP, WS_OVERLAPPED, WS_CHILD};
    static const char *const names[] = {"popup", "overlapped", "child"};
    int i;
    for (i = 0; i < 3; i++) {
        HWND w;
        DWORD e;
        SetLastError(4242);
        w = CreateWindowExA(0, "Static", "x", styles[i], 0, 0, 10, 10, owner, 0,
                            inst, 0);
        e = GetLastError();
        put("CreateWindowExA %s, %s: %s error %lu owner %s parent %s", names[i],
            what, w ? "made" : "0", e, name(w ? GetWindow(w, GW_OWNER) : 0),
            name(w ? GetParent(w) : 0));
        if (w)
            DestroyWindow(w);
    }
}

static BOOL CALLBACK dialog(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_INITDIALOG) {
        put("  dialog: owner %s", name(GetWindow(w, GW_OWNER)));
        EndDialog(w, 7);
    }
    return FALSE;
}

static void others(const char *what, HWND w)
{
    static DWORD tmpl[8];
    RECT r = {-1, -1, -1, -1};
    char text[40] = "none";
    DWORD e;
    int k;
    SetLastError(4242);
    k = IsWindow(w);
    e = GetLastError();
    put("%s: IsWindow %d error %lu", what, k, e);
    SetLastError(4242);
    k = GetWindowRect(w, &r);
    e = GetLastError();
    put("  GetWindowRect %d %ld,%ld,%ld,%ld error %lu", k, r.left, r.top, r.right,
        r.bottom, e);
    SetLastError(4242);
    k = GetWindowTextA(w, text, 40);
    e = GetLastError();
    put("  GetWindowTextA %d [%s] error %lu", k, text, e);
    SetLastError(4242);
    k = SendMessageA(w, WM_GETTEXTLENGTH, 0, 0);
    e = GetLastError();
    put("  SendMessageA %d error %lu", k, e);
    SetLastError(4242);
    k = PostMessageA(w, WM_NULL, 0, 0);
    e = GetLastError();
    put("  PostMessageA %d error %lu", k, e);
    SetLastError(4242);
    k = GetWindowLongA(w, GWL_STYLE);
    e = GetLastError();
    put("  GetWindowLongA %08X error %lu", k, e);
    SetLastError(4242);
    put("  GetParent %s", name(GetParent(w)));
    tmpl[0] = WS_POPUP;
    SetLastError(4242);
    k = DialogBoxIndirectParamA(inst, (DLGTEMPLATE *)tmpl, w, dialog, 0);
    e = GetLastError();
    put("  DialogBoxIndirectParamA %d error %lu", k, e);
}

static void all(const char *what, HWND w)
{
    put("== %s", what);
    others(what, w);
    make(what, w);
    box(what, w);
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int show)
{
    HWND gone;
    inst = i;
    DeleteFileA("C:\\PRB\\OWNER.TXT");
    ours = CreateWindowExA(0, "Static", "Ours", WS_POPUP | WS_VISIBLE, 5, 6, 300,
                           200, 0, 0, i, 0);
    child = CreateWindowExA(0, "Static", "Child", WS_CHILD | WS_VISIBLE, 7, 8, 50,
                            50, ours, 0, i, 0);
    gone = CreateWindowExA(0, "Static", "Gone", WS_POPUP, 0, 0, 50, 50, 0, 0, i, 0);
    DestroyWindow(gone);
    put("instance %08lX, ours has high word %04X", (DWORD)i, HIWORD(ours));
    all("0", 0);
    all("ours", ours);
    all("child", child);
    all("the instance", (HWND)i);
    all("a high word alone", (HWND)0x12340000);
    all("ours with a high word", (HWND)((DWORD)ours | 0x12340000));
    all("a window that is gone", gone);
    all("a low word alone", (HWND)0x3);
    all("-1", (HWND)-1);
    put("done");
    return 0;
}
