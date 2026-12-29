#include <windows.h>
#include <shellapi.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *UserType)(REFCLSID, DWORD, LPSTR FAR *);
typedef HRESULT (FAR PASCAL *GetMalloc)(DWORD, LPMALLOC FAR *);

static const CLSID named = {0xbc003f17, 0x9ae2, 0x41b0, {0xa8, 0xc3, 0, 0, 0, 0, 0, 1}};
static const CLSID unnamed = {0xbc003f17, 0x9ae2, 0x41b0, {0xa8, 0xc3, 0, 0, 0, 0, 0, 2}};
static const CLSID missing = {0xbc003f17, 0x9ae2, 0x41b0, {0xa8, 0xc3, 0, 0, 0, 0, 0, 3}};
static char named_root[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}";
static char named_short[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}\\AuxUserType\\2";
static char named_app[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}\\AuxUserType\\3";
static char unnamed_short[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000002}\\AuxUserType\\2";
static char unnamed_app[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000002}\\AuxUserType\\3";

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[116];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static void query(HFILE log, UserType type, LPMALLOC malloc, REFCLSID clsid, DWORD form,
                  LPCSTR label)
{
    LPSTR text = (LPSTR)0x11112222UL;
    HRESULT result = type(clsid, form, &text);
    report(log, label, (DWORD)result);
    report(log, "  output kind (0 unchanged, 1 null, 2 object)",
           text == (LPSTR)0x11112222UL ? 0 : (text ? 2 : 1));
    if (result == 0 && text && text != (LPSTR)0x11112222UL) {
        char line[120];
        int length = wsprintf(line, "  name <%s>\r\n", text);
        _lwrite(log, line, length);
        if (malloc)
            malloc->lpVtbl->Free(malloc, text);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), com = LoadLibrary("COMPOBJ.DLL");
    HFILE log;
    Init init;
    Uninit uninit;
    UserType type;
    GetMalloc get_malloc;
    LPMALLOC malloc = 0;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32 || com < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    type = (UserType)GetProcAddress(ole, MAKEINTRESOURCE(89));
    get_malloc = (GetMalloc)GetProcAddress(com, MAKEINTRESOURCE(4));
    if (!init || !uninit || !type || !get_malloc)
        return 2;
    log = _lcreat("C:\\REGTYPE.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    report(log, "create named root", RegSetValue(HKEY_CLASSES_ROOT, named_root, REG_SZ,
                                                "Full Thing", sizeof("Full Thing")));
    report(log, "create short name", RegSetValue(HKEY_CLASSES_ROOT, named_short, REG_SZ,
                                                 "Short Thing", sizeof("Short Thing")));
    report(log, "create app name", RegSetValue(HKEY_CLASSES_ROOT, named_app, REG_SZ,
                                               "Probe App", sizeof("Probe App")));
    report(log, "create only auxiliary short name",
           RegSetValue(HKEY_CLASSES_ROOT, unnamed_short, REG_SZ,
                       "Only Short", sizeof("Only Short")));
    report(log, "create empty auxiliary app name",
           RegSetValue(HKEY_CLASSES_ROOT, unnamed_app, REG_SZ, "", sizeof("")));
    query(log, type, 0, &named, 1, "full name before COM init");
    report(log, "OleInitialize", (DWORD)init(0));
    report(log, "get task allocator", (DWORD)get_malloc(1, &malloc));
    query(log, type, malloc, &named, 0, "named form 0");
    query(log, type, malloc, &named, 1, "named full");
    query(log, type, malloc, &named, 2, "named short");
    query(log, type, malloc, &named, 3, "named application");
    query(log, type, malloc, &named, 4, "named form 4");
    query(log, type, malloc, &unnamed, 1, "unnamed full");
    query(log, type, malloc, &unnamed, 2, "unnamed short");
    query(log, type, malloc, &unnamed, 3, "unnamed application");
    query(log, type, malloc, &missing, 1, "missing class");
    if (malloc)
        malloc->lpVtbl->Release(malloc);
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
