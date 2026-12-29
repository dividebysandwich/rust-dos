#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef DWORD (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef DWORD (FAR PASCAL *MakeMoniker)(LPSTR, LPMONIKER FAR *);
typedef DWORD (FAR PASCAL *MakeContext)(DWORD, LPBC FAR *);
typedef DWORD (FAR PASCAL *GetMalloc)(DWORD, LPMALLOC FAR *);

static char relative[] = "BLOCKS.BRK";
static char alternate[] = ".\\Blocks.Brk";
static char absolute[] = "C:\\BRICKS\\BLOCKS.BRK";
static char empty[] = "";
static char missing[] = "Z:\\BRICKS\\MISSING.BRK";
static char dotted[] = ".\\.\\BLOCKS.BRK";
static char parent[] = "C:\\BRICKS\\SAMPLES\\..\\BLOCKS.BRK";
static char slashes[] = "C:/BRICKS/BLOCKS.BRK";
static char duplicate[] = "C:\\BRICKS\\\\BLOCKS.BRK";
static char trailing[] = "C:\\BRICKS\\";
static char drive_relative[] = "C:BLOCKS.BRK";
static char relative_parent[] = "..\\models\\BLOCKS.BRK";


static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[120];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static LPMONIKER inspect(HFILE log, LPCSTR label, MakeMoniker make,
                        LPSTR path, LPBC bind, LPMALLOC allocator)
{
    DWORD result, kind = 0x11223344UL;
    CLSID clsid;
    LPSTR name = 0;
    DWORD hash = 0x11223344UL;
    ULARGE_INTEGER maximum;

    LPMONIKER object = (LPMONIKER)0x11112222UL;

    result = make(path, &object);
    report(log, label, result);
    report(log, "  output kind (0 unchanged, 1 null, 2 object)",
           object == (LPMONIKER)0x11112222UL ? 0 : (object == 0 ? 1 : 2));
    if (result != 0 || !object)
        return 0;
    report(log, "  IsSystemMoniker", (DWORD)object->lpVtbl->IsSystemMoniker(object, &kind));
    report(log, "  kind", kind);
    memset(&clsid, 0, sizeof(clsid));
    report(log, "  GetClassID", (DWORD)object->lpVtbl->GetClassID(object, &clsid));
    report(log, "  class first field", clsid.Data1);
    result = (DWORD)object->lpVtbl->GetDisplayName(object, bind, 0, &name);
    report(log, "  GetDisplayName", result);
    if (result == 0 && name) {
        char line[120];
        int length = wsprintf(line, "  name <%s>\r\n", name);
        _lwrite(log, line, length);
        if (allocator)
            allocator->lpVtbl->Free(allocator, name);
    }
    name = 0;
    result = (DWORD)object->lpVtbl->GetDisplayName(object, 0, 0, &name);
    report(log, "  GetDisplayName with no bind context", result);
    if (result == 0 && name && allocator)
        allocator->lpVtbl->Free(allocator, name);
    report(log, "  IsDirty", (DWORD)object->lpVtbl->IsDirty(object));
    report(log, "  Hash", (DWORD)object->lpVtbl->Hash(object, &hash));
    report(log, "  hash value", hash);
    memset(&maximum, 0x11, sizeof(maximum));
    report(log, "  GetSizeMax", (DWORD)object->lpVtbl->GetSizeMax(object, &maximum));
    report(log, "  maximum low word", *(DWORD FAR *)&maximum);
    return object;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), com = LoadLibrary("COMPOBJ.DLL");
    LPMONIKER one, two, object;
    LPBC bind = 0;
    LPMALLOC allocator = 0;
    HFILE log;
    Init init;
    Uninit uninit;
    MakeMoniker make;
    MakeContext context;
    GetMalloc get_malloc;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32 || com < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    make = (MakeMoniker)GetProcAddress(ole, MAKEINTRESOURCE(28));
    context = (MakeContext)GetProcAddress(ole, MAKEINTRESOURCE(26));
    get_malloc = (GetMalloc)GetProcAddress(com, MAKEINTRESOURCE(4));
    if (!init || !uninit || !make || !context || !get_malloc)
        return 2;
    log = _lcreat("C:\\FILEMK.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    object = (LPMONIKER)0x11112222UL;
    report(log, "CreateFileMoniker before OLE init", make(relative, &object));
    if (object && object != (LPMONIKER)0x11112222UL)
        object->lpVtbl->Release(object);
    report(log, "OleInitialize", init(0));
    report(log, "CreateBindCtx", context(0, &bind));
    report(log, "CoGetMalloc", get_malloc(1, &allocator));

    one = inspect(log, "relative", make, relative, bind, allocator);
    two = inspect(log, "dotted alternate", make, alternate, bind, allocator);
    if (one && two)
        report(log, "relative equals dotted alternate", (DWORD)one->lpVtbl->IsEqual(one, two));
    if (one)
        one->lpVtbl->Release(one);
    if (two)
        two->lpVtbl->Release(two);
    object = inspect(log, "absolute", make, absolute, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "missing drive", make, missing, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "empty", make, empty, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "dotted twice", make, dotted, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "parent directory", make, parent, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "forward slashes", make, slashes, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "duplicate slash", make, duplicate, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "trailing slash", make, trailing, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "relative to a drive", make, drive_relative, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    object = inspect(log, "relative parent", make, relative_parent, bind, allocator);
    if (object)
        object->lpVtbl->Release(object);
    if (allocator)
        allocator->lpVtbl->Release(allocator);
    if (bind)
        bind->lpVtbl->Release(bind);
    uninit();
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    FreeLibrary(com);
    FreeLibrary(ole);
    return 0;
}
