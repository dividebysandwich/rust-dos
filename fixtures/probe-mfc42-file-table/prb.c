/* PRB.EXE: CFile's virtual table, a file that a child process inherits,
   FindOneOf in a double-byte code page, strings of an extension library,
   and the owner of a message box without a main window. Writes
   C:\PRB.TXT. */
#include <windows.h>

static HMODULE mfc;
static HANDLE log_file;
static DWORD app[256], methods[64];

static void line(char *format, ...)
{
    char out[1100];
    DWORD n;
    va_list args;
    va_start(args, format);
    wvsprintfA(out, format, args);
    va_end(args);
    lstrcatA(out, "\r\n");
    WriteFile(log_file, out, lstrlenA(out), &n, NULL);
    FlushFileBuffers(log_file);
}

static DWORD fn(WORD ord)
{
    return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}

/* Calls target with ECX and argc words, and checks that it removed them. */
static DWORD invoke(DWORD target, void *self, int argc, DWORD *argv)
{
    DWORD before, after, result;
    if (!target) {
        line("missing function");
        return 0;
    }
    __asm {
        push esi
        push edi
        mov before, esp
        mov edx, argc
        mov esi, argv
    next:
        test edx, edx
        jz go
        dec edx
        push dword ptr [esi + edx * 4]
        jmp next
    go:
        mov ecx, self
        call target
        mov result, eax
        mov after, esp
        mov esp, before
        pop edi
        pop esi
    }
    if (before != after)
        line("  stack off by %d", after - before);
    return result;
}

static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c, DWORD d)
{
    DWORD argv[4];
    argv[0] = a;
    argv[1] = b;
    argv[2] = c;
    argv[3] = d;
    return invoke(fn(ord), self, argc, argv);
}
#define P(x) ((DWORD)(x))
#define call0(o, s) call(o, s, 0, 0, 0, 0, 0)
#define call1(o, s, a) call(o, s, 1, P(a), 0, 0, 0)
#define call2(o, s, a, b) call(o, s, 2, P(a), P(b), 0, 0)
#define call3(o, s, a, b, c) call(o, s, 3, P(a), P(b), P(c), 0)

/* ---- CFile's table ---- */

static WORD ords[] = {3614, 5186, 1979, 5442, 6385, 5773, 3507, 3318, 6010, 958,  2803,
                      2601, 4177, 6312, 2917, 3176, 3180, 3183, 5978, 3789, 3790, 665};

static void table(void)
{
    DWORD file[4], *slots;
    int i, s;
    char out[600];
    line("CFile's virtual table: ordinal@slot");
    call0(354, file);
    slots = (DWORD *)file[0];
    out[0] = 0;
    for (s = 0; s < 24; s++)
        for (i = 0; i < 22; i++)
            if (fn(ords[i]) && slots[s] == fn(ords[i]))
                wsprintfA(out + lstrlenA(out), " %d@%d", ords[i], s);
    line("%s", out);
    call0(665, file);
}

static void deleted(void)
{
    DWORD *file = ((DWORD * (__cdecl *)(UINT)) fn(823))(16), one = 1, handle;
    line("deleted through slot 1");
    call0(354, file);
    line(" opened=%d", call3(5186, file, "C:\\ORD.BIN", 0x1001, 0));
    handle = file[1];
    line(" returned the file=%d", invoke(((DWORD *)file[0])[1], file, 1, &one) == P(file));
    line(" handle still open=%d", GetFileSize((HANDLE)handle, 0) != 0xFFFFFFFF);
}

/* ---- a child process and mode 80h ---- */

static void inherited(UINT mode)
{
    DWORD file[4], code = 9;
    char command[100];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    BYTE *p = (BYTE *)&si;
    int i;
    for (i = 0; i < sizeof si; i++)
        p[i] = 0;
    si.cb = sizeof si;
    call0(354, file);
    call3(5186, file, "C:\\ORD.BIN", mode, 0);
    wsprintfA(command, "C:\\PRB.EXE child %u", file[1]);
    if (!CreateProcessA(0, command, 0, 0, TRUE, 0, 0, 0, &si, &pi)) {
        line(" no process, error %d", GetLastError());
        return;
    }
    WaitForSingleObject(pi.hProcess, 30000);
    GetExitCodeProcess(pi.hProcess, &code);
    line(" mode %x: the child can use the handle=%d", mode, code);
    call0(665, file);
}

/* In the child: whether the handle is a file of 7 bytes. */
static void child(void)
{
    char *s = GetCommandLineA();
    DWORD handle = 0;
    int i, n = lstrlenA(s);
    for (i = 0; i + 6 < n; i++)
        if (s[i] == 'c' && s[i + 1] == 'h' && s[i + 2] == 'i' && s[i + 3] == 'l' && s[i + 4] == 'd') {
            for (i += 6; i < n && s[i] >= '0'; i++)
                handle = handle * 10 + s[i] - '0';
            ExitProcess(GetFileSize((HANDLE)handle, 0) == 7);
        }
}

/* ---- strings ---- */

static void find_one_of(void)
{
    static char *texts[] = {"\x81\\b\\", "\x81\\b", "ab\x81\\", "\x83\x5c\x81\x5c"};
    static char *sets[] = {"\\", "\x81\\", "b"};
    int(__cdecl * page)(int) =
        (void *)GetProcAddress(GetModuleHandleA("MSVCRT.DLL"), "_setmbcp");
    char *text;
    int i, j;
    line("FindOneOf in code page 932: %d", page(932));
    for (i = 0; i < 4; i++)
        for (j = 0; j < 3; j++) {
            call1(537, &text, texts[i]);
            line(" text %d set %d: %d", i, j, call1(2784, &text, sets[j]));
            call0(800, &text);
        }
    page(0);
}

/* A string that only an extension library has: SHELL32's first one that
   the program lacks, by its length. */
static void library_string(void)
{
    static DWORD extension[8];
    static char text[600];
    DWORD *library = ((DWORD * (__cdecl *)(UINT)) fn(823))(64);
    HMODULE shell = LoadLibraryA("SHELL32.DLL");
    char *s;
    UINT id;
    DWORD got;
    line("strings of an extension library");
    for (id = 1; id < 60000; id++)
        if (LoadStringA(shell, id, text, 600) > 3 && !LoadStringA(GetModuleHandleA(0), id, text, 1)
            && !LoadStringA(mfc, id, text, 600))
            break;
    LoadStringA(shell, id, text, 600);
    call0(540, &s);
    got = call1(4160, &s, id);
    line(" LoadString before=%d empty=%d", got, !*s);
    extension[0] = 1;
    extension[1] = extension[2] = P(shell);
    call2(342, library, extension, 0);
    got = call1(4160, &s, id);
    line(" LoadString after=%d the library's=%d", got, !lstrcmpA(s, text));
    call1(860, &s, "");
    ((void(__cdecl *)(void *, UINT, int))fn(2817))(&s, id, 5);
    line(" Format's text is there=%d", *s != 0);
    got = call1(4160, &s, 101);
    line(" LoadString of the program's own=%d [%s]", got, s);
    call0(800, &s);
    call0(655, library);
}

/* ---- the box's owner without a main window ---- */

static HHOOK hook;
static HWND first, second;

static LRESULT CALLBACK cbt(int code, WPARAM wp, LPARAM lp)
{
    char name[64];
    HWND owner;
    if (code == HCBT_ACTIVATE) {
        GetClassNameA((HWND)wp, name, sizeof name);
        if (!lstrcmpA(name, "#32770")) {
            owner = GetWindow((HWND)wp, GW_OWNER);
            line("  owner none=%d first=%d second=%d, enabled first=%d second=%d", !owner,
                 owner == first, owner == second, IsWindowEnabled(first), IsWindowEnabled(second));
            PostMessageA(GetDlgItem((HWND)wp, IDOK), BM_CLICK, 0, 0);
        }
    }
    return CallNextHookEx(hook, code, wp, lp);
}

static HWND window(char *name, DWORD style, HWND parent)
{
    return CreateWindowExA(0, "STATIC", name, style | WS_VISIBLE, 0, 0, 200, 100, parent, 0,
                           GetModuleHandleA(0), 0);
}

static void box(char *what)
{
    int got;
    line(" %s", what);
    got = call(1200, 0, 3, P("words"), 0, 0, 0);
    line("  returned %d, enabled after it first=%d second=%d", got, IsWindowEnabled(first),
         IsWindowEnabled(second));
}

static void owners(void)
{
    line("AfxMessageBox without a main window");
    hook = SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());
    box("no window");
    first = window("first", WS_POPUP, 0);
    SetActiveWindow(first);
    box("a window, active");
    second = window("second", WS_POPUP, 0);
    SetActiveWindow(first);
    box("two windows, the first active");
    SetActiveWindow(second);
    box("two windows, the second active");
    DestroyWindow(second);
    second = window("second", WS_POPUP, first);
    SetActiveWindow(second);
    box("the second owned by the first and active");
    SetActiveWindow(first);
    box("the second owned by the first, the first active");
    DestroyWindow(second);
    second = window("second", WS_CHILD, first);
    SetFocus(second);
    box("the second a child of the first, with the focus");
    DestroyWindow(first);
    first = second = 0;
    UnhookWindowsHookEx(hook);
}

static DWORD __fastcall instance(void *self)
{
    HANDLE h;
    DWORD n;
    table();
    deleted();
    h = CreateFileA("C:\\ORD.BIN", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(h, "1234567", 7, &n, 0);
    CloseHandle(h);
    line("a child process that inherits handles");
    inherited(0x40);
    inherited(0xC0);
    find_one_of();
    library_string();
    owners();
    line("done");
    ExitProcess(0);
    return FALSE;
}

static void version(void)
{
    HRSRC res = FindResourceA(mfc, MAKEINTRESOURCEA(1), (LPCSTR)RT_VERSION);
    DWORD size, i, *data;
    if (!res)
        return;
    size = SizeofResource(mfc, res);
    data = (DWORD *)LockResource(LoadResource(mfc, res));
    for (i = 0; i + sizeof(VS_FIXEDFILEINFO) / 4 <= size / 4; i++) {
        VS_FIXEDFILEINFO *v = (VS_FIXEDFILEINFO *)&data[i];
        if (v->dwSignature == VS_FFI_SIGNATURE) {
            line("version %u.%u.%u.%u", HIWORD(v->dwFileVersionMS), LOWORD(v->dwFileVersionMS),
                 HIWORD(v->dwFileVersionLS), LOWORD(v->dwFileVersionLS));
            return;
        }
    }
}

void start(void)
{
    DWORD i;
    int(WINAPI * main_fn)(HMODULE, HMODULE, char *, int);
    child();
    log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    mfc = LoadLibraryA("MFC42.DLL");
    if (!mfc)
        ExitProcess(1);
    version();
    call1(561, app, 0);
    for (i = 0; i < 41; i++)
        methods[i] = ((DWORD *)app[0])[i];
    methods[22] = P(instance);
    app[0] = P(methods);
    main_fn = (void *)fn(1576);
    main_fn(GetModuleHandleA(0), 0, "", SW_SHOW);
    call0(815, app);
    line("done");
    CloseHandle(log_file);
    ExitProcess(0);
}
