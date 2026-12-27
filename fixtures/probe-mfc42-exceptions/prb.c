/* PRB.EXE: MFC42's string slices, FindOneOf and Format from a resource,
   CUIntArray::SetAtGrow, AfxIsValidAddress, CException and
   CFileException, CFile::Open, CFont::CreatePointFont and the message
   boxes that exceptions report with. Writes C:\PRB.TXT. */
#include <windows.h>

static HMODULE mfc;
static HANDLE log_file;
static DWORD app[256], methods[64];
static char *empty;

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

/* ---- strings ---- */

static void show(char *tag, char *s)
{
    LONG *h = (LONG *)s;
    line("  %s nil=%d refs=%d len=%d cap=%d nul=%d [%s]", tag, s == empty, h[-3], h[-2], h[-1],
         !s[h[-2]], s);
}

static void slices(void)
{
    static int one[] = {-2, 0, 1, 5, 6, 7, 1000};
    static int two[][2] = {{0, 6}, {0, 3}, {2, 3}, {2, 100}, {6, 1}, {7, 1}, {-1, 2}, {-3, 6},
                           {-3, 9}, {3, 0}, {3, -1}, {0, 7}, {0, 0}, {1, 0x70000000},
                           {0, 0x7FFFFFFF}, {1, 5}};
    char *s, *r;
    DWORD ret;
    int i;
    call1(537, &s, "abcdef");
    line("Right (5710)");
    for (i = 0; i < 7; i++) {
        ret = call2(5710, &s, &r, one[i]);
        line(" %d ret=%d same=%d source refs=%d", one[i], ret == P(&r), r == s, ((LONG *)s)[-3]);
        show("result", r);
        call0(800, &r);
    }
    line("Mid (4278)");
    for (i = 0; i < 16; i++) {
        ret = call3(4278, &s, &r, two[i][0], two[i][1]);
        line(" %d,%d ret=%d same=%d source refs=%d", two[i][0], two[i][1], ret == P(&r), r == s,
             ((LONG *)s)[-3]);
        show("result", r);
        call0(800, &r);
    }
    /* A NUL inside the text. */
    s[2] = 0;
    call2(5710, &s, &r, 4);
    line(" embedded NUL: right len=%d first=%d", ((LONG *)r)[-2], r[0]);
    call0(800, &r);
    call3(4278, &s, &r, 1, 4);
    line(" embedded NUL: mid len=%d bytes=%d,%d,%d,%d", ((LONG *)r)[-2], r[0], r[1], r[2], r[3]);
    call0(800, &r);
    call0(800, &s);
    call0(540, &s);
    call2(5710, &s, &r, 3);
    show("right of empty", r);
    call0(800, &r);
    call3(4278, &s, &r, 0, 3);
    show("mid of empty", r);
    call0(800, &r);
    call0(800, &s);
}

static void find_one_of(void)
{
    static char *sets[] = {"z", "f", "fa", "dc", "", "abc", "\xE9", "F"};
    char *s;
    int i;
    line("FindOneOf (2784)");
    call1(537, &s, "xxabcdef\xE9");
    for (i = 0; i < 8; i++)
        line(" set %d: %d", i, call1(2784, &s, sets[i]));
    s[1] = 0;
    line(" after an embedded NUL: %d", call1(2784, &s, "a"));
    call0(800, &s);
    call0(540, &s);
    line(" empty string: %d, empty set: %d", call1(2784, &s, "a"), call1(2784, &s, ""));
    call0(800, &s);
}

static void format(void)
{
    void(__cdecl * f)(void *, UINT, ...) = (void *)fn(2817);
    static char wide[700];
    char *s;
    int i;
    line("Format (2817)");
    if (!f) {
        line("missing function");
        return;
    }
    call0(540, &s);
    f(&s, 110, -7, "text", 'q');
    show("id 110", s);
    f(&s, 101);
    show("id 101", s);
    f(&s, 404, 1);
    show("absent id", s);
    call1(860, &s, "kept");
    f(&s, 404, 1);
    show("absent id over text", s);
    call1(860, &s, "kept");
    f(&s, 111);
    show("empty resource", s);
    ((void(__cdecl *)(void *, char *, ...))fn(2818))(&s, "");
    show("empty text", s);
    call0(800, &s);
    call0(540, &s);
    ((void(__cdecl *)(void *, char *, ...))fn(2818))(&s, "");
    show("empty text to a new string", s);
    for (i = 0; i < 600; i++)
        wide[i] = 'w';
    f(&s, 112, wide);
    line("  600 bytes: len=%d cap=%d last=%c", ((LONG *)s)[-2], ((LONG *)s)[-1], s[599]);
    call0(800, &s);
}

/* ---- arrays and addresses ---- */

static void array(void)
{
    static DWORD steps[][2] = {{0, 11}, {3, 22}, {3, 33}, {1, 0xFFFFFFFF}, {4, 44}, {9, 55}, {40, 66}};
    DWORD a[5];
    UINT i, j;
    line("CUIntArray::SetAtGrow (5862)");
    call0(559, a);
    for (i = 0; i < 7; i++) {
        call2(5862, a, steps[i][0], steps[i][1]);
        line(" [%u]=%x size=%u max=%u grow=%u", steps[i][0], steps[i][1], a[2], a[3], a[4]);
        for (j = 0; j < a[2] && j < 10; j++)
            line("   %u: %x", j, ((DWORD *)a[1])[j]);
    }
    call2(6144, a, 0, 16);
    call2(5862, a, 2, 7);
    line(" step 16: size=%u max=%u grow=%u", a[2], a[3], a[4]);
    call0(812, a);
}

/* The constructor's throw, seen as the C++ exception goes unhandled. */
static LONG WINAPI thrown(EXCEPTION_POINTERS *ep)
{
    EXCEPTION_RECORD *r = ep->ExceptionRecord;
    line("unhandled %x, %u values", r->ExceptionCode, r->NumberParameters);
    if (r->ExceptionCode == 0xE06D7363 && r->NumberParameters == 3) {
        DWORD *e = *(DWORD **)r->ExceptionInformation[1];
        line(" cause=%d error=%d name [%s]", e[2], e[3], e[4]);
    }
    line("done");
    CloseHandle(log_file);
    ExitProcess(0);
    return EXCEPTION_EXECUTE_HANDLER;
}

static const DWORD constant = 5;

static void addresses(void)
{
    BYTE *p = VirtualAlloc(0, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    DWORD old;
    VirtualAlloc(p, 0x1000, MEM_COMMIT, PAGE_READWRITE);
#define valid(a, n, w) call(1187, 0, 3, P(a), n, w, 0)
    line("AfxIsValidAddress (1187)");
    line(" null: 0 bytes %d, 1 byte %d, writable %d", valid(0, 0, 0), valid(0, 1, 0), valid(0, 1, 1));
    line(" page: %d %d, one more: %d %d, last byte: %d", valid(p, 0x1000, 0), valid(p, 0x1000, 1),
         valid(p, 0x1001, 0), valid(p, 0x1001, 1), valid(p + 0xFFF, 1, 1));
    line(" reserved: %d %d, 0 bytes %d %d", valid(p + 0x1000, 1, 0), valid(p + 0x1000, 1, 1),
         valid(p + 0x1000, 0, 0), valid(p + 0x1000, 0, 1));
    VirtualProtect(p, 0x1000, PAGE_READONLY, &old);
    line(" read only: %d %d, 0 bytes %d, writable 2 %d", valid(p, 4, 0), valid(p, 4, 1),
         valid(p, 0, 1), valid(p, 4, 2));
    line(" constant: %d", valid(&constant, 4, 0));
    VirtualFree(p, 0, MEM_RELEASE);
}

/* ---- message boxes ---- */

static HHOOK hook;
static HWND main_window;
static int answer;
static char *known;

static DWORD sum(char *s)
{
    DWORD n = 0;
    while (*s)
        n = n * 31 + (BYTE)*s++;
    return n;
}

/* Logs a text of ours as it is, and of one of MFC's own only that there
   is one, since such texts aren't ours to copy. */
static void own_text(char *tag, char *s)
{
    int i, found = 0;
    if (known && lstrlenA(s) >= lstrlenA(known))
        for (i = 0; i <= lstrlenA(s) - lstrlenA(known); i++) {
            char part[300];
            lstrcpynA(part, s + i, lstrlenA(known) + 1);
            if (!lstrcmpiA(part, known))
                found = 1;
        }
    if (known && !lstrcmpA(s, known))
        line("  %s [%s]", tag, s);
    else
        line("  %s: a text of MFC's=%d, holds the name=%d", tag, *s != 0, found);
}

static BOOL CALLBACK child(HWND h, LPARAM lp)
{
    char name[64], text[600];
    HICON icon;
    GetClassNameA(h, name, sizeof name);
    GetWindowTextA(h, text, sizeof text);
    if (!lstrcmpiA(name, "Button")) {
        line("  button id=%d default=%d", GetDlgCtrlID(h),
             (GetWindowLongA(h, GWL_STYLE) & 15) == BS_DEFPUSHBUTTON);
    } else if ((GetWindowLongA(h, GWL_STYLE) & 31) == SS_ICON) {
        icon = (HICON)SendMessageA(h, STM_GETICON, 0, 0);
        line("  icon hand=%d question=%d exclamation=%d asterisk=%d", icon == LoadIconA(0, IDI_HAND),
             icon == LoadIconA(0, IDI_QUESTION), icon == LoadIconA(0, IDI_EXCLAMATION),
             icon == LoadIconA(0, IDI_ASTERISK));
    } else {
        own_text("text", text);
    }
    return TRUE;
}

static LRESULT CALLBACK cbt(int code, WPARAM wp, LPARAM lp)
{
    char name[64];
    if (code == HCBT_ACTIVATE) {
        GetClassNameA((HWND)wp, name, sizeof name);
        if (!lstrcmpA(name, "#32770")) {
            GetWindowTextA((HWND)wp, name, sizeof name);
            line("  box [%s] owner=%d", name, GetWindow((HWND)wp, GW_OWNER) != 0);
            if (main_window)
                line("  the main window owns it=%d and is enabled=%d",
                     GetWindow((HWND)wp, GW_OWNER) == main_window, IsWindowEnabled(main_window));
            EnumChildWindows((HWND)wp, child, 0);
            PostMessageA(GetDlgItem((HWND)wp, answer), BM_CLICK, 0, 0);
        }
    }
    return CallNextHookEx(hook, code, wp, lp);
}

static DWORD __stdcall own_box(char *text, UINT type, UINT help)
{
    line("  DoMessageBox override: [%s] type=%x help=%x", text, type, help);
    return 42;
}

static void boxes(void)
{
    static UINT types[] = {0, 1, 2, 3, 4, 5, 0x10, 0x20, 0x30, 0x41, 0x24, 0x101};
    static int answers[] = {1, 2, 4, 7, 6, 2, 1, 1, 1, 2, 7, 1};
    static DWORD wnd[32];
    HWND popup;
    int i;
    line("DoMessageBox (2512), a method of CWinApp's table: slot %d", 0);
    for (i = 0; i < 64; i++)
        if (methods[i] && methods[i] == fn(2512))
            line(" slot %d", i);
    for (i = 0; i < 12; i++) {
        answer = answers[i];
        line(" type %x", types[i]);
        known = "words";
        line("  returned %d", call3(2512, app, "words", types[i], 0));
    }
    line("AfxMessageBox (1200)");
    answer = 1;
    known = "words";
    line("  returned %d", call(1200, 0, 3, P("words"), 1, 0, 0));
    line("a main window, shown, disabled and as the parent of the active one");
    call0(567, wnd);
    main_window = CreateWindowExA(0, "STATIC", "main", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100, 0, 0,
                                  GetModuleHandleA(0), 0);
    call1(1651, wnd, main_window);
    app[8] = P(wnd);
    line("  returned %d", call(1200, 0, 3, P("words"), 1, 0, 0));
    line("  enabled after it=%d", IsWindowEnabled(main_window));
    EnableWindow(main_window, FALSE);
    line("  returned %d", call(1200, 0, 3, P("words"), 1, 0, 0));
    line("  enabled after it=%d", IsWindowEnabled(main_window));
    EnableWindow(main_window, TRUE);
    popup = CreateWindowExA(0, "STATIC", "popup", WS_POPUP | WS_VISIBLE, 0, 0, 100, 50, main_window, 0,
                            GetModuleHandleA(0), 0);
    SetActiveWindow(popup);
    line("  returned %d", call(1200, 0, 3, P("words"), 1, 0, 0));
    app[8] = 0;
    call0(2463, wnd);
    DestroyWindow(main_window);
    main_window = 0;
    /* A program's own DoMessageBox answers for both. */
    methods[37] = P(own_box);
    line("overridden: %d", call(1200, 0, 3, P("words"), 0x41, 7, 0));
    methods[37] = fn(2512);
}

/* ---- exceptions ---- */

static DWORD table[8];

static DWORD none(void)
{
    line("  unexpected virtual call");
    return 0;
}

static void drop_exception(DWORD *e)
{
    DWORD one = 1;
    line("  deleted=%d", invoke(((DWORD *)e[0])[1], e, 1, &one) == P(e));
}

static DWORD get_message(DWORD *e, char *text, UINT max, UINT *help)
{
    DWORD argv[3];
    argv[0] = P(text);
    argv[1] = max;
    argv[2] = P(help);
    return invoke(((DWORD *)e[0])[5], e, 3, argv);
}

static void report(DWORD *e, UINT type, UINT id)
{
    DWORD argv[2];
    line(" ReportError(%x,%u)", type, id);
    argv[0] = type;
    argv[1] = id;
    line("  returned %d", invoke(((DWORD *)e[0])[6], e, 2, argv));
}

static void base_exception(void)
{
    DWORD *e, i, raw[6];
    char text[64];
    UINT help, ret;
    line("CException (350)");
    for (i = 0; i < 6; i++)
        raw[i] = 0xCCCCCCCC;
    line(" ret=%d auto=%x next=%x", call0(350, raw) == P(raw), raw[1], raw[2]);
    e = (DWORD *)invoke(*(DWORD *)raw[0], raw, 0, 0);
    line(" class [%s] size=%u schema=%x factory=%d", e[0], e[1], e[2], !!e[3]);
    e = (DWORD *)((void *(__cdecl *)(UINT))fn(823))(8);
    call0(350, e);
    for (i = 0; i < 7; i++)
        if (!((DWORD *)e[0])[i])
            line(" table slot %u is empty", i);
    lstrcpyA(text, "kept");
    help = 77;
    ret = get_message(e, text, 64, &help);
    line(" GetErrorMessage=%d text=%d help=%u", ret, text[0], help);
    line(" ReportError slot is 5651=%d", ((DWORD *)e[0])[6] == fn(5651));
    known = 0;
    report(e, 0, 0);
    known = "alpha";
    report(e, 1, 101);
    known = 0;
    report(e, 0, 404);
    drop_exception(e);
}

static void class_data(WORD ord)
{
    DWORD *c = (DWORD *)fn(ord);
    if (!c) {
        line(" class %d is missing", ord);
        return;
    }
    line(" class [%s] size=%u schema=%x factory=%d", c[0], c[1], c[2], !!c[3]);
}

/* CArchiveException's messages: the cause at 8, the file's name at 12. */
static void archive_exception(void)
{
    DWORD e[4], argv[3];
    char text[600];
    UINT help;
    int cause, ret;
    line("CArchiveException::GetErrorMessage (3123)");
    class_data(1789);
    known = "SAVE.DAT";
    for (cause = 0; cause < 10; cause++) {
        call0(350, e);
        e[2] = cause;
        call1(537, &e[3], "SAVE.DAT");
        help = 77;
        text[0] = 0;
        argv[0] = P(text);
        argv[1] = 600;
        argv[2] = P(&help);
        ret = invoke(fn(3123), e, 3, argv);
        line(" cause %d: %d help=%x", cause, ret, help);
        own_text("text", text);
        call0(800, &e[3]);
    }
}

/* Which cause each Windows error gives. */
static void causes(void)
{
    int i, now, last = -1;
    line("CFileException::OsErrorToException (5208)");
    class_data(1835);
    for (i = -1; i < 2000; i++) {
        now = call(5208, 0, 1, i, 0, 0, 0);
        if (now != last)
            line(" from %d: %d", i, now);
        last = now;
    }
}

/* CFileException, whose constructor is inline in a program. */
static void make_file_exception(DWORD *e, int cause, LONG error, char *name)
{
    int i;
    call0(350, e);
    for (i = 0; i < 8; i++)
        table[i] = P(none);
    table[5] = fn(3127);
    table[6] = fn(5651);
    e[0] = P(table);
    e[2] = cause;
    e[3] = error;
    call0(540, &e[4]);
    if (name)
        call1(860, &e[4], name);
}

static void file_exception(void)
{
    static UINT sizes[] = {0, 1, 2, 8, 64};
    DWORD e[5];
    char text[600], full[600], cut[600];
    UINT help;
    int cause, i, ret;
    line("CFileException::GetErrorMessage (3127)");
    for (cause = 0; cause < 17; cause++) {
        make_file_exception(e, cause, -1, "SAVE.DAT");
        help = 77;
        text[0] = 0;
        ret = get_message(e, text, 600, &help);
        line(" cause %d: %d help=%x", cause, ret, help);
        known = "SAVE.DAT";
        own_text("text", text);
        call0(800, &e[4]);
    }
    make_file_exception(e, 2, 2, 0);
    help = 77;
    ret = get_message(e, full, 600, &help);
    line(" no name: %d help=%x text=%d", ret, help, full[0] != 0);
    line(" no help: %d", get_message(e, full, 600, 0));
    for (i = 0; i < 5; i++) {
        text[0] = '#';
        text[1] = '#';
        text[2] = 0;
        ret = get_message(e, text, sizes[i], &help);
        lstrcpynA(cut, full, sizes[i] ? sizes[i] : 1);
        line(" room %u: %d cut there=%d left alone=%d", sizes[i], ret, !lstrcmpA(text, cut),
             !lstrcmpA(text, "##"));
    }
    known = 0;
    report(e, 0, 0);
    known = 0;
    report(e, 0, 101);
    call0(800, &e[4]);
}

/* ---- files ---- */

static DWORD disk[8];

static void put_file(char *name, char *text)
{
    DWORD n;
    HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(h, text, lstrlenA(text), &n, 0);
    CloseHandle(h);
}

static void fields(char *tag)
{
    line("  %s handle=%d close=%u name nil=%d [%s]", tag, disk[1] != 0xFFFFFFFF, disk[2],
         (char *)disk[3] == empty, disk[3]);
}

/* How others can open the file while it is open, and what it allows. */
static void rights(void)
{
    static DWORD access[] = {GENERIC_READ, GENERIC_WRITE};
    char got[8] = "", *p = got, b;
    DWORD n, i;
    for (i = 0; i < 2; i++) {
        HANDLE h = CreateFileA("C:\\ORD.BIN", access[i], FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                               OPEN_EXISTING, 0, 0);
        *p++ = h != INVALID_HANDLE_VALUE ? (i ? 'w' : 'r') : '-';
        if (h != INVALID_HANDLE_VALUE)
            CloseHandle(h);
    }
    *p = 0;
    line("  others=%s size=%u at=%u read=%d write=%d", got, GetFileSize((HANDLE)disk[1], 0),
         SetFilePointer((HANDLE)disk[1], 0, 0, FILE_CURRENT),
         ReadFile((HANDLE)disk[1], &b, 1, &n, 0) && n, WriteFile((HANDLE)disk[1], "x", 1, &n, 0) && n);
}

static void open_error(char *what, char *name, UINT mode, DWORD *e)
{
    DWORD ret;
    make_file_exception(e, 99, 98, 0);
    call0(354, disk);
    ret = call3(5186, disk, name, mode, e);
    line(" %s: %d cause=%d error=%d name [%s]", what, ret, e[2], e[3], e[4]);
    fields("file");
    if (ret)
        call0(1979, disk);
    call0(665, disk);
    call0(800, &e[4]);
}

static void files(void)
{
    static UINT modes[] = {0,      1,      2,      0x10,   0x20,   0x30,   0x40,   0x42,   0x11,
                           0x22,   0x80,   0x8000, 0x4000, 0x1001, 0x1002, 0x3001, 0x3002, 0x1041,
                           0x1000, 0x9012, 0x0100, 3};
    DWORD e[5], flags, ret;
    HANDLE h;
    int i;
    line("CFile (354)");
    for (i = 0; i < 8; i++)
        disk[i] = 0xCCCCCCCC;
    line("  ret=%d next=%x", call0(354, disk) == P(disk), disk[4]);
    fields("new");
    line("Open (5186)");
    SetCurrentDirectoryA("C:\\");
    for (i = 0; i < 22; i++) {
        put_file("C:\\ORD.BIN", "0123456789");
        call0(354, disk);
        make_file_exception(e, 99, 98, 0);
        ret = call3(5186, disk, "ORD.BIN", modes[i], e);
        line(" mode %x: %d cause=%d error=%d", modes[i], ret, e[2], e[3]);
        fields("open");
        if (disk[1] != 0xFFFFFFFF) {
            if (GetHandleInformation((HANDLE)disk[1], &flags))
                line("  inherit=%d", flags & HANDLE_FLAG_INHERIT);
            rights();
            call0(1979, disk);
        }
        fields("closed");
        call0(665, disk);
        call0(800, &e[4]);
        DeleteFileA("C:\\ORD.BIN");
    }
    line("Open's errors");
    put_file("C:\\ORD.BIN", "abc");
    open_error("no error, small letters", "ord.bin", 0, e);
    open_error("no error, a relative path", "WINDOWS\\..\\ORD.BIN", 0, e);
    open_error("absent file", "ABSENT.BIN", 0, e);
    open_error("absent file to write", "ABSENT.BIN", 1, e);
    open_error("absent folder", "C:\\NOWHERE\\ABSENT.BIN", 0, e);
    open_error("absent folder, create", "C:\\NOWHERE\\ABSENT.BIN", 0x1001, e);
    open_error("absent drive", "Q:\\ABSENT.BIN", 0, e);
    open_error("a folder", "C:\\WINDOWS", 0, e);
    open_error("a folder, create", "C:\\WINDOWS", 0x1001, e);
    open_error("no name", "", 0, e);
    open_error("bad name", "a*b?.bin", 0, e);
    put_file("C:\\ORD.BIN", "abc");
    SetFileAttributesA("C:\\ORD.BIN", FILE_ATTRIBUTE_READONLY);
    open_error("read-only file, read", "ORD.BIN", 0, e);
    open_error("read-only file, write", "ORD.BIN", 1, e);
    open_error("read-only file, create", "ORD.BIN", 0x1001, e);
    SetFileAttributesA("C:\\ORD.BIN", 0);
    h = CreateFileA("C:\\ORD.BIN", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    open_error("file in use", "ORD.BIN", 0, e);
    CloseHandle(h);
    call0(354, disk);
    line(" no exception object: %d", call3(5186, disk, "ABSENT.BIN", 0, 0));
    fields("file");
    line(" again: %d", call3(5186, disk, "ORD.BIN", 0, 0));
    fields("file");
    call0(1979, disk);
    call0(665, disk);
    DeleteFileA("C:\\ORD.BIN");
}

/* ---- fonts ---- */

static void font(char *tag, int size, char *face, DWORD *dc)
{
    static DWORD slots[8];
    DWORD f[2], mapped, deleted;
    LOGFONTA lf;
    f[0] = P(slots);
    f[1] = 0;
    line(" %s: %d", tag, call3(2243, f, size, face, dc));
    if (!f[1])
        return;
    GetObjectA((HANDLE)f[1], sizeof lf, &lf);
    line("  height=%d width=%d weight=%d charset=%d italic=%d precision=%d,%d,%d pitch=%d face [%s]",
         lf.lfHeight, lf.lfWidth, lf.lfWeight, lf.lfCharSet, lf.lfItalic, lf.lfOutPrecision,
         lf.lfClipPrecision, lf.lfQuality, lf.lfPitchAndFamily, lf.lfFaceName);
    mapped = call(2860, 0, 1, f[1], 0, 0, 0) == P(f);
    deleted = call0(2414, f);
    line("  mapped=%d deleted=%d left=%x", mapped, deleted, f[1]);
}

static void fonts(void)
{
    static DWORD zero[4];
    DWORD dc[4];
    HDC h = CreateCompatibleDC(0);
    line("CFont::CreatePointFont (2243), %d dots an inch", GetDeviceCaps(h, LOGPIXELSY));
    font("10 points", 100, "Arial", 0);
    font("8.5 points", 85, "Arial", 0);
    font("0 points", 0, "Arial", 0);
    font("-12 points", -120, "Arial", 0);
    font("long face", 100, "A face name that is longer than its room", 0);
    font("no face", 100, "", 0);
    dc[0] = P(zero);
    dc[1] = dc[2] = P(h);
    dc[3] = 0;
    font("DC", 100, "Arial", dc);
    SetMapMode(h, MM_LOMETRIC);
    font("DC in MM_LOMETRIC", 100, "Arial", dc);
    SetMapMode(h, MM_ANISOTROPIC);
    SetWindowExtEx(h, 100, 300, 0);
    SetViewportExtEx(h, 100, 100, 0);
    font("DC with 3 units a dot", 100, "Arial", dc);
    SetViewportOrgEx(h, 5, 50, 0);
    SetWindowOrgEx(h, 7, 20, 0);
    font("DC with moved origins", 100, "Arial", dc);
    dc[1] = 0;
    font("DC without an output", 100, "Arial", dc);
    DeleteDC(h);
}

static DWORD __fastcall instance(void *self)
{
    call0(540, &empty);
    slices();
    find_one_of();
    format();
    array();
    addresses();
    files();
    fonts();
    hook = SetWindowsHookExA(WH_CBT, cbt, 0, GetCurrentThreadId());
    answer = 1;
    base_exception();
    file_exception();
    archive_exception();
    causes();
    boxes();
    UnhookWindowsHookEx(hook);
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
    line("CFile (353) of a folder that is absent, by a relative path");
    SetUnhandledExceptionFilter(thrown);
    call2(353, app, "NOWHERE\\ABSENT.BIN", 0x1001);
    line("not thrown");
    line("done");
    CloseHandle(log_file);
    ExitProcess(0);
}
