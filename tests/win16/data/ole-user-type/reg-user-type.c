#include <windows.h>
#include <shellapi.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *UserType)(REFCLSID, DWORD, LPSTR FAR *);
typedef HRESULT (FAR PASCAL *GetMalloc)(DWORD, LPMALLOC FAR *);
typedef HRESULT (FAR PASCAL *Misc)(REFCLSID, DWORD, DWORD FAR *);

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

static void misc_query(HFILE log, Misc misc, REFCLSID clsid, DWORD aspect,
                       LPCSTR label)
{
    DWORD result = 0x11223344UL;
    report(log, label, (DWORD)misc(clsid, aspect, &result));
    report(log, "  misc status", result);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), com = LoadLibrary("COMPOBJ.DLL");
    HFILE log;
    Init init;
    Uninit uninit;
    UserType type;
    Misc misc;
    static char misc_root[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}\\MiscStatus";
    static char misc_aspect[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}\\MiscStatus\\1";
    static char empty_aspect[] = "CLSID\\{BC003F17-9AE2-41B0-A8C3-000000000001}\\MiscStatus\\4";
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
    misc = (Misc)GetProcAddress(ole, MAKEINTRESOURCE(90));
    if (!init || !uninit || !type || !get_malloc || !misc)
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
    misc_query(log, misc, &named, 1, "misc before COM init");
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
    misc_query(log, misc, &named, 1, "misc with no key");
    misc_query(log, misc, &missing, 1, "misc with no class");
    report(log, "create misc default",
           RegSetValue(HKEY_CLASSES_ROOT, misc_root, REG_SZ, "  +321 tail", 12));
    report(log, "create misc aspect",
           RegSetValue(HKEY_CLASSES_ROOT, misc_aspect, REG_SZ, "17", 3));
    report(log, "create empty misc aspect",
           RegSetValue(HKEY_CLASSES_ROOT, empty_aspect, REG_SZ, "", 1));
    misc_query(log, misc, &named, 1, "misc content aspect");
    misc_query(log, misc, &named, 2, "misc fallback");
    misc_query(log, misc, &named, 4, "misc empty aspect");
    report(log, "replace misc default with negative overflow",
           RegSetValue(HKEY_CLASSES_ROOT, misc_root, REG_SZ, "-2147483649", 12));
    misc_query(log, misc, &named, 2, "misc negative overflow");
    if (malloc)
        malloc->lpVtbl->Release(malloc);
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
