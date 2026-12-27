#include <windows.h>

static HMODULE mfc;
static HANDLE log_file;
static DWORD app[256], methods[41];
static char *empty;
static char text[1026];

static void line(char *format, ...) {
    char out[256];
    DWORD n;
    va_list args;
    va_start(args, format);
    wvsprintfA(out, format, args);
    va_end(args);
    lstrcatA(out, "\r\n");
    WriteFile(log_file, out, lstrlenA(out), &n, NULL);
    FlushFileBuffers(log_file);
}

static FARPROC fn(WORD ord) {
    return GetProcAddress(mfc, MAKEINTRESOURCEA(ord));
}

static DWORD member(WORD ord, void *obj, DWORD arg) {
    FARPROC f = fn(ord);
    DWORD stack, result;
    __asm {
        mov stack, esp
        push arg
        mov ecx, obj
        call f
        mov result, eax
        mov esp, stack
    }
    return result;
}

static void show(char *tag, char *s, char *old, int result) {
    LONG *h = (LONG *)s;
    line("%s ret=%d nil=%d same=%d refs=%d len=%d cap=%d nul=%d",
         tag, result, s == empty, s == old, h[-3], h[-2], h[-1],
         s[h[-2]] == 0);
}

static void assign(char *tag, char **s, char *value) {
    char *old = *s;
    DWORD r = member(860, s, (DWORD)value);
    show(tag, *s, old, r == (DWORD)s);
    if (lstrcmpA(*s, value)) line("text mismatch");
}

static void load(char *tag, char **s, DWORD id) {
    char *old = *s;
    DWORD r = member(4160, s, id);
    show(tag, *s, old, r);
    line("text=[%s]", *s);
}

static void allocators(void) {
    HMODULE crt = GetModuleHandleA("MSVCRT.DLL");
    void *(__cdecl *alloc)(UINT) = (void *)fn(823);
    void (__cdecl *drop)(void *) = (void *)fn(825);
    void *(__cdecl *malloc_fn)(UINT) = (void *)GetProcAddress(crt, "malloc");
    void (__cdecl *free_fn)(void *) = (void *)GetProcAddress(crt, "free");
    UINT (__cdecl *size_fn)(void *) = (void *)GetProcAddress(crt, "_msize");
    char *p = alloc(37);
    p[0] = 4;
    p[36] = 8;
    line("new valid=%d aligned8=%d", p[0]+p[36]==12, !((DWORD)p & 7));
    drop(p);
    drop(NULL);
    p = alloc(0);
    line("new zero nonnull=%d", p != NULL);
    drop(p);
    p = alloc(37);
    line("new msize=%u", size_fn(p));
    free_fn(p);
    p = malloc_fn(37);
    drop(p);
    p = alloc(37);
    line("after cross-free msize=%u", size_fn(p));
    drop(p);
}

static DWORD __fastcall instance(void *self) {
    char *s, *other;
    DWORD r, i;
    static UINT sizes[] = {1, 63, 64, 65, 127, 128, 129, 255, 256,
                           257, 511, 512, 513, 1024, 1025};
    member(540, &empty, 0);
    r = member(540, &s, 0);
    show("ctor", s, empty, r == (DWORD)&s);
    assign("empty", &s, "");
    load("missing", &s, 404);
    assign("first", &s, "probe");
    assign("equal", &s, "words");
    assign("short", &s, "ab");
    assign("grow", &s, "longer than five");
    assign("clear", &s, "");
    load("hit", &s, 101);
    load("miss", &s, 404);
    load("hit", &s, 101);
    load("blank", &s, 102);
    // Model an inline CString copy by taking a second live reference.
    assign("owned", &s, "original");
    other = s;
    InterlockedIncrement((LONG *)other - 3);
    member(800, &other, 0);
    show("after-dtor", s, s, 0);
    other = s;
    InterlockedIncrement((LONG *)other - 3);
    assign("detach", &s, "replacement");
    show("survivor", other, s, 0);
    line("original intact=%d", !lstrcmpA(other, "original"));
    member(800, &other, 0);
    other = s;
    InterlockedIncrement((LONG *)other - 3);
    assign("shared-clear", &s, "");
    show("after-clear", other, s, 0);
    member(800, &other, 0);
    member(800, &s, 0);

    for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        UINT j;
        for (j = 0; j < sizes[i]; j++) text[j] = 'a';
        text[j] = 0;
        member(540, &other, 0);
        assign("fresh", &other, text);
        member(800, &other, 0);
    }
    member(800, &empty, 0);
    allocators();
    return FALSE;
}

void start(void) {
    DWORD i;
    int (WINAPI *main_fn)(HMODULE, HMODULE, char *, int);
    log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                           CREATE_ALWAYS, 0, NULL);
    mfc = LoadLibraryA("MFC42.DLL");
    if (!mfc) ExitProcess(1);
    member(561, app, 0);
    for (i = 0; i < 41; i++) methods[i] = ((DWORD *)app[0])[i];
    methods[22] = (DWORD)instance;
    app[0] = (DWORD)methods;
    main_fn = (void *)fn(1576);
    main_fn(GetModuleHandleA(NULL), NULL, "", SW_SHOW);
    member(815, app, 0);
    line("done");
    CloseHandle(log_file);
    ExitProcess(0);
}
