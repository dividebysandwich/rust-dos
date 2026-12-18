/* Win98 SE Program Manager client. Only KERNEL32 and USER32 imports.
 * Check the caller's module list and whether Explorer needs a pump. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddeml.h>
#include <commctrl.h>

static HANDLE file;
static HWND list;
static HCONV conversation;

static HDDEDATA CALLBACK callback(UINT type, UINT format, HCONV conv,
    HSZ a, HSZ b, HDDEDATA data, ULONG_PTR one, ULONG_PTR two)
{
    return 0;
}

static BOOL CALLBACK child(HWND h, LPARAM unused)
{
    char cls[64];
    GetClassNameA(h, cls, sizeof cls);
    if (!lstrcmpiA(cls, "SysListView32")) list = h;
    return TRUE;
}

static void sample(const char *tag, int ok)
{
    char line[256];
    DWORD n;
    int loaded = !!GetModuleHandleA("COMCTL32.DLL");
    HWND folder = FindWindowA("CabinetWClass", "Demo Group");
    list = 0;
    if (folder) EnumChildWindows(folder, child, 0);
    wsprintfA(line, "%s ok=%d loaded=%d folder=%d list=%d count=%d\r\n",
        tag, ok, loaded, !!folder, list && IsWindowVisible(list),
        list ? (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) : -1);
    WriteFile(file, line, lstrlenA(line), &n, 0);
    FlushFileBuffers(file);
}

static void command(const char *cmd)
{
    HDDEDATA ok = DdeClientTransaction((LPBYTE)cmd, lstrlenA(cmd) + 1,
        conversation, 0, 0, XTYP_EXECUTE, 5000, 0);
    sample(cmd, !!ok);
    Sleep(5200);
    sample("after Sleep", !!ok);
}

void start(void)
{
    DWORD id = 0, n;
    HMODULE controls;
    HSZ service;
    file = CreateFileA("C:\\GROUP\\THIN.TXT", GENERIC_WRITE, FILE_SHARE_READ,
        0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    sample("start", 1);
    controls = LoadLibraryA("COMCTL32.DLL");
    sample("LoadLibrary", !!controls);
    sample("FreeLibrary", controls && FreeLibrary(controls));
    Sleep(5200);
    DdeInitializeA(&id, callback, APPCMD_CLIENTONLY, 0);
    service = DdeCreateStringHandleA(id, "PROGMAN", CP_WINANSI);
    conversation = DdeConnect(id, service, service, 0);
    sample("connected", !!conversation);
    command("[CreateGroup(Demo Group)]");
    command("[AddItem(C:\\GROUP\\THIN.EXE,First)]");
    controls = LoadLibraryA("COMCTL32.DLL");
    sample("LoadLibrary", !!controls);
    sample("FreeLibrary", controls && FreeLibrary(controls));
    if (list) PostMessageA(FindWindowA("CabinetWClass", "Demo Group"), WM_CLOSE, 0, 0);
    Sleep(5200);
    sample("closed", 1);
    command("[ShowGroup(Demo Group,1)]");
    command("[DeleteGroup(Demo Group)]");
    DdeDisconnect(conversation);
    DdeFreeStringHandle(id, service);
    DdeUninitialize(id);
    sample("disconnected", 1);
    WriteFile(file, "done\r\n", 6, &n, 0);
    CloseHandle(file);
    ExitProcess(0);
}
