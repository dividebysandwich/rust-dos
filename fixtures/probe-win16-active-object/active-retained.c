#include <windows.h>
#include <compobj.h>
#include <dispatch.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    IUnknownVtbl FAR *methods;
    ULONG refs;
} Object;

static const CLSID shared_class = {
    0xD2312B19UL, 0xAFE5, 0x43A3, {0x90, 0x40, 1, 2, 3, 4, 5, 6}
};
static const char output[] = "C:\\ACTFIN.TXT";
static Object object;
static BOOL client_teardown;
static void record(const char *, HRESULT, ULONG);

static ULONG STDMETHODCALLTYPE add_ref(IUnknown FAR *unknown)
{
    return ++((Object FAR *)unknown)->refs;
}

static ULONG STDMETHODCALLTYPE __loadds release(IUnknown FAR *unknown)
{
    Object FAR *self = (Object FAR *)unknown;
    ULONG refs = --self->refs;
    if (client_teardown && refs == 1) {
        IUnknown FAR *found = NULL;
        HRESULT hr;
        client_teardown = FALSE;
        hr = GetActiveObject(&shared_class, NULL, &found);
        record("lookup during client Release", hr, found != NULL);
    }
    return refs;
}

static HRESULT STDMETHODCALLTYPE query(IUnknown FAR *unknown, REFIID iid,
                                       void FAR * FAR *out)
{
    if (iid->Data1 != 0 || iid->Data2 != 0 || iid->Data3 != 0) {
        *out = NULL;
        return (HRESULT)0x80004002UL;
    }
    *out = unknown;
    add_ref(unknown);
    return 0;
}

static IUnknownVtbl methods = { query, add_ref, release };

static void record(const char *label, HRESULT hr, ULONG detail)
{
    FILE *out = fopen(output, "a");
    if (out) {
        fprintf(out, "%s hr=%08lX detail=%lu\n", label, hr, detail);
        fclose(out);
    }
}

static LRESULT FAR PASCAL __loadds control(
    HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam)
{
    if (message == WM_USER + 20) {
        record("owner refs after client shutdown", S_OK, object.refs);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProc(hwnd, message, wparam, lparam);
}
static void lookup(const char *label, REFCLSID clsid, ULONG expected)
{
    IUnknown FAR *found = NULL;
    HRESULT result = GetActiveObject(clsid, NULL, &found);
    record(label, result, (ULONG)found == expected);
    if (SUCCEEDED(result) && found)
        found->lpVtbl->Release(found);
}

static int child(LPSTR arguments)
{
    ULONG owner_cookie, owner_address, cookie = 0;
    unsigned hwnd;
    IUnknown FAR *held = NULL, *again = NULL, *identity = NULL;
    FILE *done;
    HRESULT result;
    MSG message;
    if (sscanf(arguments, "child %lx %lx %x", &owner_cookie, &owner_address, &hwnd) != 3)
        return 1;
    result = CoInitialize(NULL);
    record("child initialize", result, 0);
    result = GetActiveObject(&shared_class, NULL, &held);
    record("child nonnull proxy", result, held != NULL);
    result = GetActiveObject(&shared_class, NULL, &again);
    record("child reuses proxy", result, held && again == held);
    if (held) {
        result = held->lpVtbl->QueryInterface(
            held, &IID_IUnknown, (void FAR * FAR *)&identity);
        record("child IUnknown identity", result, identity == held);
    }
    if (again)
        again->lpVtbl->Release(again);
    if (identity)
        identity->lpVtbl->Release(identity);
    result = RevokeActiveObject(owner_cookie, NULL);
    record("child revoke owner", result, 0);
    result = RegisterActiveObject((IUnknown FAR *)&object, &shared_class,
                                  0, &cookie);
    record("child register same class", result, object.refs);
    lookup("child lookup own", &shared_class, (ULONG)(Object FAR *)&object);
    client_teardown = TRUE;
    CoUninitialize();
    record("child after uninitialize", 0, object.refs);
    SendMessage((HWND)hwnd, WM_USER + 20, 0, 0);
    done = fopen(output, "a");
    if (done) {
        fputs("done\n", done);
        fclose(done);
    }
    PostQuitMessage(0);
    GetMessage(&message, NULL, 0, 0);
    return 0;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    ULONG cookie = 0;
    MSG message;
    HRESULT result;
    char command[96];
    WNDCLASS wc;
    HWND hwnd;
    (void)previous;
    (void)show;

    object.methods = &methods;
    object.refs = 1;
    if (strncmp(cmd, "child", 5) == 0)
        return child(cmd);

    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = control;
    wc.lpszClassName = "ActiveProbeControl";
    if (!RegisterClass(&wc))
        return 3;
    hwnd = CreateWindow(wc.lpszClassName, "", WS_POPUP, 0, 0, 0, 0,
                        NULL, NULL, instance, NULL);
    if (!hwnd)
        return 4;
    result = CoInitialize(NULL);
    record("owner initialize", result, 0);
    result = RegisterActiveObject((IUnknown FAR *)&object, &shared_class,
                                  0, &cookie);
    record("owner register", result, object.refs);

    sprintf(command, "D:\\ACTCHILD.EXE child %lx %lx %x", cookie,
            (ULONG)(Object FAR *)&object, hwnd);
    if (WinExec(command, SW_SHOWNORMAL) < 32)
        return 2;
    record("owner ready after launch", 0, object.refs);
    while (GetMessage(&message, NULL, 0, 0)) {
        TranslateMessage(&message);
        DispatchMessage(&message);
    }
    return 0;
}
