#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ole2.h>

typedef HOLEMENU (WINAPI *CreateDescriptor)(HMENU, LPOLEMENUGROUPWIDTHS);
typedef HRESULT (WINAPI *DestroyDescriptor)(HOLEMENU);
typedef HRESULT (WINAPI *SetDescriptor)(HOLEMENU, HWND, HWND, LPVOID, LPVOID);

#define WRITE(literal) do { \
    DWORD written; \
    WriteFile(log, literal, sizeof(literal) - 1, &written, NULL); \
} while (0)

static void value(HANDLE log, DWORD number)
{
    char text[10];
    static const char digits[] = "0123456789ABCDEF";
    DWORD written;
    unsigned i;

    for (i = 0; i < 8; ++i) {
        text[i] = digits[number >> 28];
        number <<= 4;
    }
    text[8] = '\r';
    text[9] = '\n';
    WriteFile(log, text, sizeof(text), &written, NULL);
}

void WINAPI probe(void)
{
    HANDLE log = CreateFileA("C:\\MENUPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                             NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    HMODULE ole = LoadLibraryA("OLE32.DLL");
    CreateDescriptor create = (CreateDescriptor)GetProcAddress(ole, "OleCreateMenuDescriptor");
    DestroyDescriptor destroy = (DestroyDescriptor)GetProcAddress(ole, "OleDestroyMenuDescriptor");
    SetDescriptor set = (SetDescriptor)GetProcAddress(ole, "OleSetMenuDescriptor");
    OLEMENUGROUPWIDTHS widths = {{1, 0, 0, 0, 0, 0}};
    HGLOBAL unrelated;
    unsigned size_index;
    static const SIZE_T global_sizes[] = {0, 8, 52, 64};
    HMENU menu;
    HOLEMENU descriptor;
    HWND frame;
    HWND active;

    WRITE("version ");
    value(log, GetVersion());
    WRITE("create by name and ordinal ");
    value(log, create != NULL &&
               (FARPROC)create == GetProcAddress(ole, MAKEINTRESOURCEA(181)));
    WRITE("destroy by name and ordinal ");
    value(log, destroy != NULL &&
               (FARPROC)destroy == GetProcAddress(ole, MAKEINTRESOURCEA(183)));
    WRITE("set by name and ordinal ");
    value(log, set != NULL &&
               (FARPROC)set == GetProcAddress(ole, MAKEINTRESOURCEA(213)));
    if (create && destroy && set) {
        menu = CreateMenu();
        AppendMenuA(menu, MF_STRING, 101, "File");
        descriptor = create(menu, &widths);
        WRITE("create with menu ");
        value(log, descriptor != NULL);
        if (descriptor != NULL) {
            WRITE("global handle valid ");
            value(log, GlobalFlags(descriptor) != GMEM_INVALID_HANDLE);
            WRITE("global size ");
            value(log, (DWORD)GlobalSize(descriptor));
            frame = CreateWindowExA(0, "STATIC", "", WS_OVERLAPPEDWINDOW,
                                    0, 0, 100, 100, NULL, NULL, NULL, NULL);
            active = CreateWindowExA(0, "STATIC", "", WS_CHILD,
                                     0, 0, 100, 100, frame, NULL, NULL, NULL);
            WRITE("set with valid windows ");
            value(log, set(descriptor, frame, active, NULL, NULL));
            WRITE("remove from frame ");
            value(log, set(NULL, frame, NULL, NULL, NULL));
            DestroyWindow(frame);
            WRITE("destroy ");
            value(log, destroy(descriptor));
            WRITE("global handle freed ");
            value(log, GlobalFlags(descriptor) == GMEM_INVALID_HANDLE);
        }
        descriptor = create(NULL, &widths);
        WRITE("create with null menu ");
        value(log, descriptor != NULL);
        if (descriptor != NULL) {
            WRITE("null menu global size ");
            value(log, (DWORD)GlobalSize(descriptor));
            destroy(descriptor);
        }
        WRITE("destroy null ");
        value(log, destroy(NULL));
        WRITE("create with invalid menu ");
        descriptor = create((HMENU)(ULONG_PTR)1, &widths);
        value(log, descriptor != NULL);
        if (descriptor != NULL) {
            destroy(descriptor);
        }
        for (size_index = 0; size_index < ARRAYSIZE(global_sizes); ++size_index) {
            WRITE("unrelated global size ");
            value(log, (DWORD)global_sizes[size_index]);
            unrelated = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT,
                                    global_sizes[size_index]);
            WRITE("unrelated global allocated ");
            value(log, unrelated != NULL);
            WRITE("destroy unrelated global ");
            value(log, destroy(unrelated));
            WRITE("unrelated global still valid ");
            value(log, GlobalFlags(unrelated) != GMEM_INVALID_HANDLE);
            if (GlobalFlags(unrelated) != GMEM_INVALID_HANDLE) {
                GlobalFree(unrelated);
            }
        }
        unrelated = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 8);
        WRITE("fixed global size before ");
        value(log, (DWORD)GlobalSize(unrelated));
        WRITE("destroy fixed global ");
        value(log, destroy(unrelated));
        WRITE("fixed global still valid ");
        value(log, GlobalSize(unrelated) != 0);
        if (GlobalSize(unrelated) != 0) {
            GlobalFree(unrelated);
        }
        WRITE("destroy invalid nonnull handle ");
        value(log, destroy((HOLEMENU)(ULONG_PTR)1));
        DestroyMenu(menu);
    }
    WRITE("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
