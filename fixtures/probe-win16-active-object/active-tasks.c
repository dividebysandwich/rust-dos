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
static const char output[] = "C:\\PRB\\ACTTASK.TXT";
static Object object;

static ULONG STDMETHODCALLTYPE add_ref(IUnknown FAR *unknown)
{
    return ++((Object FAR *)unknown)->refs;
}

static ULONG STDMETHODCALLTYPE release(IUnknown FAR *unknown)
{
    return --((Object FAR *)unknown)->refs;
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
    FILE *done;
    HRESULT result;
    MSG message;
    if (sscanf(arguments, "child %lx %lx", &owner_cookie, &owner_address) != 2)
        return 1;
    result = CoInitialize(NULL);
    record("child initialize", result, 0);
    lookup("child lookup owner", &shared_class, owner_address);
    result = RevokeActiveObject(owner_cookie, NULL);
    record("child revoke owner", result, 0);
    result = RegisterActiveObject((IUnknown FAR *)&object, &shared_class,
                                  0, &cookie);
    record("child register same class", result, object.refs);
    lookup("child lookup own", &shared_class, (ULONG)(Object FAR *)&object);
    CoUninitialize();
    record("child after uninitialize", 0, object.refs);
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

    object.methods = &methods;
    object.refs = 1;
    if (strncmp(cmd, "child", 5) == 0)
        return child(cmd);

    result = CoInitialize(NULL);
    record("owner initialize", result, 0);
    result = RegisterActiveObject((IUnknown FAR *)&object, &shared_class,
                                  0, &cookie);
    record("owner register", result, object.refs);

    sprintf(command, "C:\\PRB\\ACTCHILD.EXE child %lx %lx", cookie,
            (ULONG)(Object FAR *)&object);
    if (WinExec(command, SW_SHOWNORMAL) < 32)
        return 2;
    record("owner ready after launch", 0, object.refs);
    while (GetMessage(&message, NULL, 0, 0)) {
        TranslateMessage(&message);
        DispatchMessage(&message);
    }
    return 0;
}
