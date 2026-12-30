#include <windows.h>
#include <string.h>
#define NONAMELESSUNION
#include <ole2.h>

typedef HRESULT (FAR PASCAL *Init)(void FAR *);
typedef void (FAR PASCAL *Uninit)(void);
typedef HRESULT (FAR PASCAL *FileMoniker)(LPSTR, LPMONIKER FAR *);
typedef HRESULT (FAR PASCAL *ItemMoniker)(LPSTR, LPSTR, LPMONIKER FAR *);
typedef HRESULT (FAR PASCAL *Composite)(LPMONIKER, LPMONIKER, LPMONIKER FAR *);
typedef HRESULT (FAR PASCAL *CreateStream)(HGLOBAL, BOOL, LPSTREAM FAR *);
typedef HRESULT (FAR PASCAL *SaveToStream)(LPPERSISTSTREAM, LPSTREAM);
typedef HRESULT (FAR PASCAL *MakeBind)(DWORD, LPBC FAR *);
typedef HRESULT (FAR PASCAL *GetMalloc)(DWORD, LPMALLOC FAR *);

static void report(HFILE log, LPCSTR name, DWORD status)
{
    char line[116];
    int length = wsprintf(line, "%s %08lX\r\n", name, status);
    _lwrite(log, line, length);
}

static void record(HFILE log, LPCSTR name, LPMONIKER object,
                   CreateStream create, SaveToStream save, LPBC bind, LPMALLOC malloc)
{
    static const char digits[] = "0123456789ABCDEF";
    LPSTREAM stream = 0;
    LARGE_INTEGER start;
    CLSID class;
    ULARGE_INTEGER maximum;
    LPSTR title = 0;
    HRESULT result;
    DWORD size = 0, index;
    BYTE bytes[256];
    char line[3 * sizeof(bytes) + 2], *out = line;
    report(log, name, object != 0);
    if (!object)
        return;
    memset(&class, 0, sizeof(class));
    report(log, "GetClassID", (DWORD)object->lpVtbl->GetClassID(object, &class));
    report(log, "class first field", class.Data1);
    report(log, "GetSizeMax", (DWORD)object->lpVtbl->GetSizeMax(object, &maximum));
    report(log, "size maximum", maximum.LowPart);
    report(log, "GetDisplayName with no context",
           (DWORD)object->lpVtbl->GetDisplayName(object, 0, 0, &title));
    if (title && malloc) {
        malloc->lpVtbl->Free(malloc, title);
        title = 0;
    }
    report(log, "GetDisplayName with context",
           (DWORD)object->lpVtbl->GetDisplayName(object, bind, 0, &title));
    if (title) {
        int n = wsprintf(line, "name <%s>\r\n", title);
        _lwrite(log, line, n);
        if (malloc)
            malloc->lpVtbl->Free(malloc, title);
    }
    report(log, "create backing stream", (DWORD)create(0, TRUE, &stream));
    if (!stream)
        return;
    result = save((LPPERSISTSTREAM)object, stream);
    report(log, "OleSaveToStream", (DWORD)result);
    if (result == 0) {
        start.LowPart = 0;
        start.HighPart = 0;
        stream->lpVtbl->Seek(stream, start, STREAM_SEEK_SET, 0);
        result = stream->lpVtbl->Read(stream, bytes, sizeof(bytes), &size);
        report(log, "read serialized bytes", (DWORD)result);
        report(log, "byte count", size);
        for (index = 0; index < size && index < sizeof(bytes); ++index) {
            *out++ = digits[bytes[index] >> 4];
            *out++ = digits[bytes[index] & 15];
            *out++ = ' ';
        }
        *out++ = '\r';
        *out++ = '\n';
        _lwrite(log, line, out - line);
    }
    stream->lpVtbl->Release(stream);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("OLE2.DLL"), com = LoadLibrary("COMPOBJ.DLL");
    HFILE log;
    Init init;
    Uninit uninit;
    FileMoniker file;
    ItemMoniker item;
    Composite compose;
    CreateStream create;
    SaveToStream save;
    MakeBind context;
    GetMalloc get_malloc;
    LPBC bind = 0, extra = 0;
    LPMALLOC malloc = 0;
    LPMONIKER one = 0, relative = 0, parent = 0, accented = 0, two = 0, three = 0;
    static char absolute_name[] = "C:\\BRICKS\\BLOCKS.BRK";
    static char relative_name[] = "BLOCKS.BRK";
    static char parent_name[] = "..\\BLOCKS.BRK";
    static char accent_name[] = "C:\\BRICKS\\CAF\xC9.BRK";
    static char separator[] = "\\";
    static char empty_separator[] = "";
    static char item_name[] = "Brick 1";
    LPMONIKER empty_item = 0, left_only = 0;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    if (ole < 32 || com < 32)
        return 1;
    init = (Init)GetProcAddress(ole, MAKEINTRESOURCE(2));
    uninit = (Uninit)GetProcAddress(ole, MAKEINTRESOURCE(3));
    file = (FileMoniker)GetProcAddress(ole, MAKEINTRESOURCE(28));
    item = (ItemMoniker)GetProcAddress(ole, MAKEINTRESOURCE(27));
    compose = (Composite)GetProcAddress(ole, MAKEINTRESOURCE(29));
    create = (CreateStream)GetProcAddress(ole, MAKEINTRESOURCE(84));
    save = (SaveToStream)GetProcAddress(ole, MAKEINTRESOURCE(24));
    context = (MakeBind)GetProcAddress(ole, MAKEINTRESOURCE(26));
    get_malloc = (GetMalloc)GetProcAddress(com, MAKEINTRESOURCE(4));
    if (!init || !uninit || !file || !item || !compose || !create || !save || !context || !get_malloc)
        return 2;
    log = _lcreat("C:\\LINKMON.TXT", 0);
    if (log == HFILE_ERROR)
        return 3;
    report(log, "bind before OleInitialize", (DWORD)context(0, &extra));
    if (extra)
        extra->lpVtbl->Release(extra);
    extra = 0;
    report(log, "OleInitialize", (DWORD)init(0));
    report(log, "get task allocator", (DWORD)get_malloc(1, &malloc));
    report(log, "create normal bind context", (DWORD)context(0, &bind));
    report(log, "create context with reserved 1", (DWORD)context(1, &extra));
    if (extra)
        extra->lpVtbl->Release(extra);
    report(log, "create absolute file", (DWORD)file(absolute_name, &one));
    report(log, "create relative file", (DWORD)file(relative_name, &relative));
    report(log, "create parent-relative file", (DWORD)file(parent_name, &parent));
    report(log, "create accented file", (DWORD)file(accent_name, &accented));
    report(log, "create backslash item", (DWORD)item(separator, item_name, &two));
    report(log, "create empty-delimiter item", (DWORD)item(empty_separator, item_name, &empty_item));
    report(log, "create file/item composite", (DWORD)compose(one, two, &three));
    report(log, "create file-only composite", (DWORD)compose(one, 0, &left_only));
    report(log, "file-only returns original", left_only == one);
    record(log, "absolute file", one, create, save, bind, malloc);
    record(log, "relative file", relative, create, save, bind, malloc);
    record(log, "parent-relative file", parent, create, save, bind, malloc);
    record(log, "accented file", accented, create, save, bind, malloc);
    record(log, "backslash item", two, create, save, bind, malloc);
    record(log, "empty-delimiter item", empty_item, create, save, bind, malloc);
    record(log, "file/item composite", three, create, save, bind, malloc);
    if (left_only) left_only->lpVtbl->Release(left_only);
    if (three) three->lpVtbl->Release(three);
    if (empty_item) empty_item->lpVtbl->Release(empty_item);
    if (two) two->lpVtbl->Release(two);
    if (accented) accented->lpVtbl->Release(accented);
    if (parent) parent->lpVtbl->Release(parent);
    if (relative) relative->lpVtbl->Release(relative);
    if (one) one->lpVtbl->Release(one);
    if (bind)
        bind->lpVtbl->Release(bind);
    if (malloc)
        malloc->lpVtbl->Release(malloc);
    report(log, "done", 0);
    _lclose(log);
    uninit();
    return 0;
}
