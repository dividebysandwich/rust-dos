#include <windows.h>
#include <stdio.h>
#include <i86.h>

typedef ATOM (FAR PASCAL *OWNER_REGISTER)(WORD);

static FILE *log_file;
static WORD create_name;
static HINSTANCE app;

static LPCSTR number(WORD n)
{
    return (LPCSTR)MAKELONG(n, 0);
}

/* Distinguish the caller's spelling from the normalized class name. */
static WORD name_kind(LPCSTR name)
{
    if (!HIWORD((DWORD)name))
        return LOWORD((DWORD)name);
    if (!lstrcmp(name, "#000500"))
        return 1;
    if (!lstrcmp(name, "#500"))
        return 2;
    return 3;
}

LRESULT FAR PASCAL _export Watch(HWND hwnd, UINT msg, WPARAM w, LPARAM l)
{
    if (msg == WM_NCCREATE) {
        CREATESTRUCT FAR *create = (CREATESTRUCT FAR *)l;
        create_name = name_kind(create->lpszClass);
    }
    return DefWindowProc(hwnd, msg, w, l);
}

static ATOM register_class(HINSTANCE owner, LPCSTR name)
{
    static WNDCLASS wc;
    wc.hInstance = owner;
    wc.lpfnWndProc = Watch;
    wc.lpszClassName = name;
    return RegisterClass(&wc);
}

static void inspect(const char *label, HINSTANCE owner, LPCSTR name)
{
    static WNDCLASS wc;
    HWND hwnd;
    BOOL info = GetClassInfo(owner, name, &wc);
    create_name = 0;
    hwnd = CreateWindowEx(0, name, "Scope probe", WS_OVERLAPPED,
                          0, 0, 100, 100, NULL, NULL, owner, NULL);
    fprintf(log_file, "%s info=%d name=%u create=%d create_name=%u\n",
            label, !!info, info ? name_kind(wc.lpszClassName) : 0,
            hwnd != NULL, create_name);
    if (hwnd) {
        fprintf(log_file, "unregister with window=%d\n",
                !!UnregisterClass(name, owner));
        DestroyWindow(hwnd);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE owner;
    OWNER_REGISTER other;
    WNDCLASS info;

    (void)previous;
    (void)cmd;
    (void)show;
    app = instance;
    log_file = fopen("C:\\PRB\\CLSSCOPE.TXT", "w");
    if (!log_file)
        return 1;

    fprintf(log_file, "register integer 500=%04X\n",
            register_class(app, number(500)));
    inspect("integer 500", app, number(500));
    inspect("padded text", app, "#000500");
    owner = LoadLibrary("C:\\PRB\\OWNER.DLL");
    fprintf(log_file, "library loaded=%d\n", owner >= 32);
    if (owner >= 32) {
        other = (OWNER_REGISTER)GetProcAddress(owner, "OWNERREGISTER");
        inspect("foreign owner of 500", owner, number(500));
        if (other) {
            ATOM atom = register_class(FP_SEG(other), number(507));
            fprintf(log_file, "foreign code segment registration=%04X\n",
                    atom);
            if (atom)
                UnregisterClass(number(507), FP_SEG(other));
            fprintf(log_file, "library registers 503=%04X\n", other(503));
        }
        FreeLibrary(owner);
        owner = LoadLibrary("C:\\PRB\\OWNER.DLL");
        if (owner >= 32) {
            other = (OWNER_REGISTER)GetProcAddress(owner, "OWNERREGISTER");
            fprintf(log_file, "library reload registers 503=%04X\n",
                    other ? other(503) : 0);
            FreeLibrary(owner);
        }
    }

    fprintf(log_file, "system integer info=%d\n",
            !!GetClassInfo(0, number(32769), &info));
    fprintf(log_file, "system padded info=%d\n",
            !!GetClassInfo(0, "#00032769", &info));
    fprintf(log_file, "unregister system=%d\n",
            !!UnregisterClass("#00032769", app));
    fprintf(log_file, "system retained=%d\n",
            !!GetClassInfo(0, number(32769), &info));

    UnregisterClass(number(500), app);
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
