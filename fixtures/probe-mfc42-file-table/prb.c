/* PRB.EXE: CFile's virtual table, a file that a child process inherits,
   FindOneOf in a double-byte code page, strings of an extension library,
   the owner of a message box, ReportError, objects that are in use, and
   what a program without AfxWinMain gets. Writes C:\PRB.TXT. */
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

static void one_case(int number);

/* In the child: whether the handle is a file of 7 bytes. */
static void child(void)
{
    char *s = GetCommandLineA();
    DWORD handle = 0;
    int i, n = lstrlenA(s);
    for (i = 0; i + 5 < n; i++)
        if (s[i] == 'c' && s[i + 1] == 'a' && s[i + 2] == 's' && s[i + 3] == 'e')
            one_case(s[i + 5] - '0');
        else if (s[i] == 'c' && s[i + 1] == 'h' && s[i + 2] == 'i' && s[i + 3] == 'l' && s[i + 4] == 'd') {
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
static HWND first, second, third;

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
            if (third)
                line("  owner third=%d, enabled third=%d", owner == third, IsWindowEnabled(third));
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

/* ---- strings of two libraries that share blocks of 16 strings ---- */

/* The program has string 101, EXTA.DLL 102, 300 and 304 (700 letters),
   and EXTB.DLL 301 and 305. EXTB is registered last. */
static void shared_blocks(void)
{
    static DWORD extension[2][8];
    static UINT ids[] = {101, 102, 300, 301, 304, 404, 0xFFFFFFFF, 0x10065, 0x1012C, 0xFFF0};
    char *s, name[20];
    int i;
    DWORD got;
    line("strings in blocks that the program or another library has too");
    for (i = 0; i < 2; i++) {
        HMODULE library;
        wsprintfA(name, "C:\\EXT%c.DLL", 'A' + i);
        library = LoadLibraryA(name);
        line(" library %d loaded=%d", i, library != 0);
        extension[i][0] = 1;
        extension[i][1] = extension[i][2] = P(library);
        call2(342, ((DWORD * (__cdecl *)(UINT)) fn(823))(64), extension[i], 0);
    }
    call0(540, &s);
    for (i = 0; i < 10; i++) {
        call1(860, &s, "kept");
        got = call1(4160, &s, ids[i]);
        line(" LoadString %x=%d length %d [%.20s]", ids[i], got, lstrlenA(s), s);
        call1(860, &s, "kept");
        ((void(__cdecl *)(void *, UINT, int))fn(2817))(&s, ids[i], 5);
        line(" Format %x length %d [%.20s]", ids[i], lstrlenA(s), s);
    }
    call0(800, &s);
}

/* ---- ReportError through the program's own DoMessageBox ---- */

static DWORD __stdcall own_box(char *text, UINT type, UINT help)
{
    int i, held = 0;
    for (i = 0; text[i]; i++)
        if (!text[i + 1] || text[i] == 'S')
            if (text[i + 1] == 'A' && text[i + 2] == 'V' && text[i + 3] == 'E')
                held = 1;
    if (lstrcmpA(text, "alpha") && lstrcmpA(text, "beta") && text[0] != 'x')
        line("  DoMessageBox: a text of MFC's=%d, holds the name=%d, type=%x help=%x", !!*text, held,
             type, help);
    else
        line("  DoMessageBox: length %d [%.20s] type=%x help=%x", lstrlenA(text), text, type, help);
    return 42;
}

static void report(char *what, DWORD *e, UINT type, UINT id)
{
    DWORD argv[2];
    argv[0] = type;
    argv[1] = id;
    line(" %s, ReportError(%x, %d)", what, type, id);
    line("  returned %d", invoke(fn(5651), e, 2, argv));
}

static void reports(void)
{
    static UINT ids[] = {0, 101, 102, 304, 404, 0xFFFFFFFF};
    static DWORD table[8];
    DWORD e[5];
    int i;
    line("ReportError with the program's own DoMessageBox");
    methods[37] = P(own_box);
    for (i = 0; i < 6; i++) {
        call0(350, e);
        report("a plain exception", e, 0x41, ids[i]);
    }
    call0(350, e);
    for (i = 0; i < 7; i++)
        table[i] = ((DWORD *)e[0])[i];
    table[5] = fn(3127);
    e[0] = P(table);
    e[2] = 2;
    e[3] = 2;
    call1(537, &e[4], "SAVE.DAT");
    report("a file exception", e, 0, 0);
    report("a file exception", e, 0, 101);
    e[2] = 99;
    report("a file exception without a message", e, 0, 0);
    report("a file exception without a message", e, 0, 101);
    call0(800, &e[4]);
    methods[37] = fn(2512);
}

/* ---- the box's owner with a main window that has an owner ---- */

static void owned_main(void)
{
    static DWORD wnd[32];
    line("a main window with an owner, first, and a popup, third");
    hook = SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());
    first = window("first", WS_POPUP, 0);
    second = window("second", WS_POPUP, first);
    third = window("third", WS_POPUP, second);
    call0(567, wnd);
    call1(1651, wnd, second);
    app[8] = P(wnd);
    SetActiveWindow(first);
    box("the owner active");
    SetActiveWindow(second);
    box("the main window active");
    SetActiveWindow(third);
    box("its popup active");
    call0(2463, wnd);
    line(" the main CWnd's window=%d", wnd[8]);
    SetActiveWindow(first);
    box("a main CWnd without a window, the owner active");
    DestroyWindow(first);
    third = 0;
    first = window("first", WS_POPUP, 0);
    second = window("second", WS_CHILD, first);
    call0(567, wnd);
    call1(1651, wnd, second);
    SetActiveWindow(first);
    box("a main window that is a child of the first");
    call0(2463, wnd);
    app[8] = 0;
    DestroyWindow(first);
    first = second = third = 0;
    UnhookWindowsHookEx(hook);
}

/* ---- objects that are in use ---- */

static DWORD *font_object(DWORD *f)
{
    static DWORD slots[8];
    f[0] = P(slots);
    f[1] = 0;
    return f;
}

static void in_use(void)
{
    DWORD font[2], file[4], old, got;
    static UINT modes[] = {0x2000, 0x2001, 0x50, 0x60, 0x70};
    HANDLE other;
    int i;
    line("CreatePointFont (2243) and Attach (1641) on a CFont with a font");
    call3(2243, font_object(font), 100, "Arial", 0);
    old = font[1];
    got = call3(2243, font, 200, "Arial", 0);
    line(" CreatePointFont=%d, another font=%d, the first one exists=%d", got, font[1] != old,
         GetObjectType((HGDIOBJ)old) == OBJ_FONT);
    line(" the first one's object=%d, the second one's=%d",
         call(2860, 0, 1, old, 0, 0, 0) == P(font), call(2860, 0, 1, font[1], 0, 0, 0) == P(font));
    old = font[1];
    other = CreateSolidBrush(0);
    got = call1(1641, font, other);
    line(" Attach=%d, the new handle=%d, the old one exists=%d", got, font[1] == P(other),
         GetObjectType((HGDIOBJ)old) == OBJ_FONT);
    got = call1(1641, font, 0);
    line(" Attach of 0=%d, handle kept=%d", got, font[1] != 0);
    {
        DWORD dc[4], first_dc = P(CreateCompatibleDC(0)), next_dc = P(CreateCompatibleDC(0));
        line("Attach (1640) on a CDC with a device context");
        call0(323, dc);
        call1(1640, dc, first_dc);
        got = call1(1640, dc, next_dc);
        line(" Attach=%d, the new handle=%d, the attribute one=%d, the old one exists=%d", got,
             dc[1] == next_dc, dc[2] == next_dc, GetObjectType((HGDIOBJ)first_dc) == OBJ_MEMDC);
        line(" the first one's object=%d, the second one's=%d",
             call(2859, 0, 1, first_dc, 0, 0, 0) == P(dc),
             call(2859, 0, 1, next_dc, 0, 0, 0) == P(dc));
        got = call1(1640, dc, 0);
        line(" Attach of 0=%d, handle kept=%d", got, dc[1] != 0);
    }
    line("Open (5186) on a CFile that is open");
    call0(354, file);
    call3(5186, file, "C:\\ORD.BIN", 0x40, 0);
    old = file[1];
    got = call3(5186, file, "C:\\ORD.BIN", 0x40, 0);
    other = (HANDLE)file[1];
    line(" Open=%d, another handle=%d, the first one is open=%d", got, file[1] != old,
         GetFileSize((HANDLE)old, 0) == 7);
    got = call3(5186, file, "C:\\ABSENT.BIN", 0, 0);
    line(" absent: Open=%d, handle none=%d", got, file[1] == 0xFFFFFFFF);
    call0(665, file);
    CloseHandle((HANDLE)old);
    CloseHandle(other);
    line("more modes");
    for (i = 0; i < 5; i++) {
        HANDLE h;
        call0(354, file);
        got = call3(5186, file, "C:\\ORD.BIN", modes[i], 0);
        line(" mode %x: %d size=%d", modes[i], got, GetFileSize((HANDLE)file[1], 0));
        for (old = 0; old < 2; old++) {
            h = CreateFileA("C:\\ORD.BIN", old ? GENERIC_WRITE : GENERIC_READ,
                            FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0);
            line("  others %s=%d", old ? "write" : "read", h != INVALID_HANDLE_VALUE);
            CloseHandle(h);
        }
        call0(665, file);
    }
}

static void high_errors(void)
{
    int i, now, last = 99;
    line("OsErrorToException (5208) from 2000 to 20000");
    for (i = 2000; i < 20000; i++) {
        now = call(5208, 0, 1, i, 0, 0, 0);
        if (now != last)
            line(" from %d: %d", i, now);
        last = now;
    }
}

/* ---- cases in a process of their own ---- */

static LRESULT CALLBACK title(int code, WPARAM wp, LPARAM lp)
{
    char name[64];
    if (code == HCBT_ACTIVATE) {
        GetClassNameA((HWND)wp, name, sizeof name);
        if (!lstrcmpA(name, "#32770")) {
            GetWindowTextA((HWND)wp, name, sizeof name);
            line("  box [%s]", name);
            ExitProcess(0);
        }
    }
    return CallNextHookEx(hook, code, wp, lp);
}

static LONG WINAPI unhandled(EXCEPTION_POINTERS *ep)
{
    EXCEPTION_RECORD *r = ep->ExceptionRecord;
    int i, full = 0;
    line("  unhandled %x, %u values", r->ExceptionCode, r->NumberParameters);
    if (r->ExceptionCode == 0xE06D7363 && r->NumberParameters == 3) {
        DWORD *e = *(DWORD **)r->ExceptionInformation[1];
        DWORD *c = (DWORD *)invoke(((DWORD *)e[0])[0], e, 0, 0);
        for (i = 0; i < 7; i++)
            full += ((DWORD *)e[0])[i] != 0;
        line("  class [%s], %d of 7 table slots, slot 5 is 3127=%d, slot 6 is 5651=%d", c[0], full,
             ((DWORD *)e[0])[5] == fn(3127), ((DWORD *)e[0])[6] == fn(5651));
        if (!lstrcmpA((char *)c[0], "CFileException"))
            line("  cause=%d error=%d name [%s]", e[2], e[3], e[4]);
    }
    ExitProcess(0);
    return EXCEPTION_EXECUTE_HANDLER;
}

static DWORD __fastcall named_instance(void *self)
{
    line("  returned %d", call(1200, 0, 3, P("words"), 0, 0, 0));
    ExitProcess(0);
    return FALSE;
}

static void one_case(int number)
{
    char *s, *r;
    DWORD file[4], i;
    HANDLE h;
    log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    SetFilePointer(log_file, 0, 0, FILE_END);
    mfc = LoadLibraryA("MFC42.DLL");
    SetUnhandledExceptionFilter(unhandled);
    hook = SetWindowsHookExA(WH_CBT, title, 0, GetCurrentThreadId());
    switch (number) {
    case 0:
        line(" no CWinApp");
        line("  returned %d", call(1200, 0, 3, P("words"), 0, 0, 0));
        break;
    case 1:
        line(" CWinApp(0) before AfxWinMain");
        call1(561, app, 0);
        line("  returned %d", call(1200, 0, 3, P("words"), 0, 0, 0));
        break;
    case 2:
    case 3:
        line(number == 2 ? " CWinApp(\"Named\") before AfxWinMain" : " CWinApp(\"Named\") in AfxWinMain");
        call1(561, app, "Named");
        if (number == 2) {
            line("  returned %d", call(1200, 0, 3, P("words"), 0, 0, 0));
            break;
        }
        for (i = 0; i < 41; i++)
            methods[i] = ((DWORD *)app[0])[i];
        methods[22] = P(named_instance);
        app[0] = P(methods);
        ((int(WINAPI *)(HMODULE, HMODULE, char *, int))fn(1576))(GetModuleHandleA(0), 0, "", SW_SHOW);
        break;
    case 4:
    case 5:
        call1(537, &s, "abcdef");
        i = number == 4 ? 0x7FFFFFFF : 0x7FFFFFFE;
        line(" Mid(1, %x)", i);
        call3(4278, &s, &r, 1, i);
        line("  [%s]", r);
        break;
    case 6:
        line(" CFile(353) of a file in use");
        h = CreateFileA("C:\\ORD.BIN", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
        call2(353, file, "C:\\ORD.BIN", 0);
        line("  not thrown");
        break;
    case 7:
        line(" CFile(353) of a read-only file, to write");
        SetFileAttributesA("C:\\ORD.BIN", FILE_ATTRIBUTE_READONLY);
        call2(353, file, "C:\\ORD.BIN", 1);
        line("  not thrown");
        break;
    }
    ExitProcess(0);
}

static void cases(void)
{
    int i, k;
    char command[40];
    line("cases in a process of their own");
    for (i = 0; i < 8; i++) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        BYTE *p = (BYTE *)&si;
        for (k = 0; k < sizeof si; k++)
            p[k] = 0;
        si.cb = sizeof si;
        CloseHandle(log_file);
        wsprintfA(command, "C:\\PRB.EXE case %d", i);
        k = CreateProcessA(0, command, 0, 0, FALSE, 0, 0, 0, &si, &pi);
        if (k && WaitForSingleObject(pi.hProcess, 10000)) {
            TerminateProcess(pi.hProcess, 1);
            WaitForSingleObject(pi.hProcess, 5000);
            k = 2;
        }
        log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
        SetFilePointer(log_file, 0, 0, FILE_END);
        if (k != 1)
            line("  no answer: %d", k);
    }
    SetFileAttributesA("C:\\ORD.BIN", FILE_ATTRIBUTE_NORMAL);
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
    shared_blocks();
    reports();
    owned_main();
    in_use();
    high_errors();
    cases();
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
