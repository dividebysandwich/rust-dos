/* PRB.EXE: DDX_Text and the DDV checks through CWnd::UpdateData, and
   CRichEditCtrl. Writes C:\PRB.TXT. */
#include <windows.h>
#include <richedit.h>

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

/* ---- the data exchange of a window with two edit controls ---- */

static HWND top, one, two;
static DWORD dlg[64], slots[64];
static int changes, boxes;

static BOOL holds(char *text, char *part)
{
    int i, k;
    for (i = 0; text[i]; i++) {
        for (k = 0; part[k] && text[i + k] == part[k]; k++)
            ;
        if (!part[k])
            return TRUE;
    }
    return FALSE;
}
/* CWinApp::DoMessageBox. The log has no words of the box, only whether
   they hold a number of ours. */
static DWORD __stdcall own_box(char *text, UINT type, UINT help)
{
    boxes++;
    line("   box type=%x help=%x empty=%d holds 3=%d 10=%d, focus one=%d two=%d", type, help, !*text,
         holds(text, "3"), holds(text, "10"), GetFocus() == one, GetFocus() == two);
    if (text[0] == 'P' && text[1] == ':')
        line("   the program's text [%s]", text);
    return 1;
}

static LRESULT CALLBACK window_proc(HWND h, UINT msg, WPARAM w, LPARAM l)
{
    if (msg == WM_COMMAND && HIWORD(w) == EN_CHANGE)
        changes++;
    return DefWindowProcA(h, msg, w, l);
}

/* What DoDataExchange does in a case. */
enum { GET_INT, GET_TEXT, MAX_CHARS, INT_AND_RANGE, TWO, NO_CONTROL, RANGE_ALONE, CONTROL, FAIL, TEXT_LIMIT,
       CONTROL_GONE, ONE_THEN_GONE, KEPT_LIMIT };
static int what, reached;
static int number, low, high, limit;
static char *text;
static DWORD second[64], third[64], fourth[64];

static void context(char *when, DWORD *dx)
{
    line("   %s: saves=%d window=%d last one=%d two=%d none=%d edit=%d", when, dx[0], dx[1] == P(dlg),
         dx[2] == P(one), dx[2] == P(two), dx[2] == 0, dx[2] ? dx[3] : -1);
}
static DWORD __fastcall exchange(void *self, DWORD edx, DWORD *dx)
{
    reached = 0;
    switch (what) {
    case GET_INT:
        call3(2362, 0, dx, 1001, &number);
        break;
    case GET_TEXT:
        call3(2370, 0, dx, 1001, &text);
        break;
    case MAX_CHARS:
        call3(2370, 0, dx, 1001, &text);
        call3(2289, 0, dx, &text, limit);
        break;
    case INT_AND_RANGE:
        call3(2362, 0, dx, 1001, &number);
        call(2294, 0, 4, P(dx), number, low, high);
        break;
    case RANGE_ALONE:
        call(2294, 0, 4, P(dx), number, low, high);
        break;
    case TWO:
        context("before", dx);
        call3(2362, 0, dx, 1001, &number);
        context("after one", dx);
        reached = 1;
        call3(2370, 0, dx, 1002, &text);
        context("after two", dx);
        break;
    case CONTROL:
        call3(2362, 0, dx, 1001, &number);
        call3(2302, 0, dx, 1002, second);
        context("after DDX_Control", dx);
        reached = 1;
        call0(2737, dx);
        break;
    case FAIL:
        call0(2737, dx);
        break;
    case TEXT_LIMIT:
        call3(2302, 0, dx, 1002, second);
        call3(2289, 0, dx, &text, limit);
        break;
    case KEPT_LIMIT:
        call3(2302, 0, dx, 1002, fourth);
        context("after DDX_Control", dx);
        call3(2289, 0, dx, &text, limit);
        break;
    case CONTROL_GONE:
        call3(2302, 0, dx, 1999, third);
        break;
    case ONE_THEN_GONE:
        call3(2362, 0, dx, 1001, &number);
        reached = 1;
        call3(2362, 0, dx, 1999, &number);
        break;
    case NO_CONTROL:
        call3(2362, 0, dx, 1999, &number);
        break;
    }
    reached = 2;
    return 0;
}
static DWORD update(int operation, BOOL save)
{
    DWORD got, last, from, to;
    what = operation;
    changes = boxes = 0;
    SetLastError(4242);
    got = call1(6334, dlg, save);
    last = GetLastError();
    SendMessageA(one, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    line("   UpdateData=%d reached=%d boxes=%d changes=%d last=%d focus one=%d two=%d selected %d-%d",
         got, reached, boxes, changes, last, GetFocus() == one, GetFocus() == two, from, to);
    return got;
}
static void start_case(char *in)
{
    SetWindowTextA(one, in);
    SendMessageA(one, EM_SETSEL, 0, 0);
    SetFocus(two);
}

static void integers(void)
{
    static char *in[] = {"12", " 12", "12 ", "12 \t", "+5", "-7", "- 3", "--3", "", " ", "abc",
                         "12abc", "12 13", "007", "0x10", "1.5", "2147483647", "2147483648",
                         "-2147483648", "-2147483649", "4294967295", "99999999999", "\t3", "1,000",
                         "0", "00", "-0", "+0", "0 ", "\r\n5", "5\r\n", "\r\n0", "5\v",
                         "0000000000000000000000000000012x", "0000000000000000000000000000001x",
                         "00000000000000000000000000000012x",
                         " 0", "\t0", " \r\n5", "\v5"};
    static int out[] = {0, 7, -5, 2147483647, 0x80000000};
    char now[40];
    int i;
    line("DDX_Text (2362) of an int, saving");
    for (i = 0; i < 40; i++) {
        number = 777;
        start_case(in[i]);
        line("  %d: [%s]", i, in[i][0] == '\r' || in[i][1] == '\r' || in[i][1] == '\v' || in[i][0] == '\v' ? "" : in[i]);
        update(GET_INT, TRUE);
        line("   value=%d", number);
    }
    line("DDX_Text of an int, loading");
    for (i = 0; i < 5; i++) {
        number = out[i];
        start_case("x");
        update(GET_INT, FALSE);
        GetWindowTextA(one, now, 40);
        line("   %d shows [%s]", number, now);
    }
    line(" the same number again");
    update(GET_INT, FALSE);
}
static void strings(void)
{
    static char *in[] = {"", "hello", " two words ", "a\r\nb"};
    char now[400], long_text[301];
    int i;
    line("DDX_Text (2370) of a CString, saving");
    call0(540, &text);
    for (i = 0; i < 4; i++) {
        call1(860, &text, "old");
        start_case(in[i]);
        update(GET_TEXT, TRUE);
        line("   length=%d header length=%d same=%d", lstrlenA(text), ((DWORD *)text)[-2],
             !lstrcmpA(text, in[i]));
    }
    for (i = 0; i < 300; i++)
        long_text[i] = 'a' + i % 26;
    long_text[300] = 0;
    start_case(long_text);
    update(GET_TEXT, TRUE);
    line("   length=%d same=%d", lstrlenA(text), !lstrcmpA(text, long_text));
    line("DDX_Text of a CString, loading");
    for (i = 0; i < 4; i++) {
        call1(860, &text, in[i]);
        start_case("x");
        update(GET_TEXT, FALSE);
        GetWindowTextA(one, now, 400);
        line("   same=%d", !lstrcmpA(now, in[i]));
    }
    line(" the same text again");
    update(GET_TEXT, FALSE);
    call1(860, &text, long_text);
    start_case("x");
    update(GET_TEXT, FALSE);
    line(" a long one again");
    update(GET_TEXT, FALSE);
    call0(800, &text);
}
/* The limits that EM_LIMITTEXT and CB_LIMITTEXT leave. */
static void limits_of(char *name, HWND h, HWND edit, UINT msg)
{
    static int in[] = {0, 1, 32766, 32767, 40000, 65535, 65536, 100000, 0x7fffffff, -1};
    int i;
    line(" %s: window=%d, limit at first=%d", name, h != 0, SendMessageA(edit, EM_GETLIMITTEXT, 0, 0));
    for (i = 0; h && i < 10; i++) {
        SendMessageA(h, msg, msg == EM_EXLIMITTEXT ? 0 : in[i], in[i]);
        line("  %d gives %d", in[i], SendMessageA(edit, EM_GETLIMITTEXT, 0, 0));
    }
}
static void text_limits(void)
{
    static char *class[] = {"EDIT", "EDIT", "COMBOBOX", "RICHEDIT", "RichEdit20A", "RICHEDIT",
                            "RichEdit20A", "RICHEDIT", "RichEdit20A"};
    static char *name[] = {"EDIT", "EDIT with more lines", "COMBOBOX", "RICHEDIT", "RichEdit20A",
                           "RICHEDIT with one line", "RichEdit20A with one line",
                           "RICHEDIT, EM_EXLIMITTEXT", "RichEdit20A, EM_EXLIMITTEXT"};
    static DWORD style[] = {0, ES_MULTILINE, CBS_DROPDOWN, ES_MULTILINE, ES_MULTILINE, 0, 0,
                            ES_MULTILINE, ES_MULTILINE};
    static char words[] = "some words to select";
    CHARRANGE range;
    HWND h, edit;
    int i, k;
    line("EM_LIMITTEXT");
    LoadLibraryA("RICHED32.DLL");
    LoadLibraryA("RICHED20.DLL");
    for (i = 0; i < 9; i++) {
        h = CreateWindowExA(0, class[i], "", WS_CHILD | style[i], 0, 0, 100, 60, top, (HMENU)1009, 0, 0);
        edit = i == 2 ? GetWindow(h, GW_CHILD) : h;
        limits_of(name[i], h, edit, i == 2 ? CB_LIMITTEXT : i > 6 ? EM_EXLIMITTEXT : EM_LIMITTEXT);
        for (k = 0; i > 2 && i < 7 && k < 3; k++) {
            SetWindowTextA(h, words);
            range.cpMin = k == 1 ? 0 : 2;
            range.cpMax = k == 0 ? 5 : k == 1 ? -1 : 99;
            line("  EM_EXSETSEL %d to %d=%d", range.cpMin, range.cpMax,
                 SendMessageA(h, EM_EXSETSEL, 0, P(&range)));
        }
        DestroyWindow(h);
    }
    FreeLibrary(GetModuleHandleA("RICHED20.DLL"));
    FreeLibrary(GetModuleHandleA("RICHED32.DLL"));
}
static void checks(void)
{
    static int limits[] = {2, 3, 4, 0};
    static int values[] = {4, 5, 10, 11, -1};
    char now[40];
    int i;
    line("DDV_MaxChars (2289) of [abc], saving");
    call0(540, &text);
    for (i = 0; i < 4; i++) {
        start_case("abc");
        SendMessageA(one, EM_LIMITTEXT, 77, 0);
        limit = limits[i];
        line("  %d", limit);
        update(MAX_CHARS, TRUE);
        line("   value [%s] limit=%d", text, SendMessageA(one, EM_GETLIMITTEXT, 0, 0));
    }
    line("DDV_MaxChars, loading");
    for (i = 0; i < 4; i++) {
        call1(860, &text, "abcd");
        start_case("x");
        SendMessageA(one, EM_LIMITTEXT, 77, 0);
        limit = limits[i];
        line("  %d", limit);
        update(MAX_CHARS, FALSE);
        GetWindowTextA(one, now, 40);
        line("   shows [%s] limit=%d", now, SendMessageA(one, EM_GETLIMITTEXT, 0, 0));
    }
    text_limits();
    SendMessageA(one, EM_LIMITTEXT, 0, 0);
    call0(800, &text);
    low = 5;
    high = 10;
    line("DDV_MinMaxInt (2294) from 5 to 10, saving");
    for (i = 0; i < 5; i++) {
        wsprintfA(now, "%d", values[i]);
        start_case(now);
        line("  %s", now);
        update(INT_AND_RANGE, TRUE);
        line("   value=%d", number);
    }
    line("DDV_MinMaxInt, loading");
    for (i = 0; i < 5; i++) {
        number = values[i];
        start_case("x");
        update(INT_AND_RANGE, FALSE);
        GetWindowTextA(one, now, 40);
        line("   shows [%s]", now);
    }
    line(" the check alone, saving");
    number = 11;
    start_case("x");
    update(RANGE_ALONE, TRUE);
}
static void order(void)
{
    DWORD from, to;
    int i;
    line("two controls");
    call0(540, &text);
    SetWindowTextA(two, "second");
    start_case("12");
    SetFocus(top);
    update(TWO, TRUE);
    line("   %d [%s]", number, text);
    call1(860, &text, "old");
    start_case("bad");
    update(TWO, TRUE);
    line("   [%s]", text);
    number = 3;
    update(TWO, FALSE);
    line("loading a one-line control that has the text, then in another case, then not");
    for (i = 0; i < 3; i++) {
        call1(860, &text, i == 0 ? "second" : i == 1 ? "SECOND" : "third");
        SetWindowTextA(two, "second");
        SetFocus(top);
        SendMessageA(two, EM_SETSEL, 1, 2);
        update(TWO, FALSE);
        SendMessageA(two, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
        line("   selected in the second %d-%d", from, to);
    }
    line("CDataExchange::Fail (2737) alone, then after a number and DDX_Control (2302)");
    start_case("12");
    update(FAIL, TRUE);
    update(FAIL, FALSE);
    call0(567, second);
    SetFocus(one);
    update(CONTROL, TRUE);
    SendMessageA(two, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    line("   selected in the second %d-%d, attached=%d", from, to, second[8] == P(two));
    SetFocus(one);
    update(CONTROL, FALSE);
    line("DDV_MaxChars after DDX_Control, loading");
    SendMessageA(two, EM_LIMITTEXT, 77, 0);
    limit = 5;
    update(TEXT_LIMIT, FALSE);
    line("   limit=%d", SendMessageA(two, EM_GETLIMITTEXT, 0, 0));
    line(" the control kept by a new object");
    call0(2446, second);
    two = CreateWindowExA(0, "EDIT", "second", WS_CHILD | WS_VISIBLE, 0, 130, 200, 20, top,
                          (HMENU)1002, 0, 0);
    call0(567, fourth);
    SendMessageA(two, EM_LIMITTEXT, 77, 0);
    update(KEPT_LIMIT, FALSE);
    line("   limit=%d", SendMessageA(two, EM_GETLIMITTEXT, 0, 0));
    line("a control that isn't there, after one that is");
    start_case("12");
    update(ONE_THEN_GONE, TRUE);
    line("a control that isn't there");
    update(NO_CONTROL, TRUE);
    update(NO_CONTROL, FALSE);
    line(" DDX_Control");
    call0(567, third);
    update(CONTROL_GONE, TRUE);
    update(CONTROL_GONE, FALSE);
    call0(800, &text);
}

/* ---- the rich edit control ---- */

static WNDPROC before_us;
static DWORD expected;
static LRESULT CALLBACK recorder(HWND h, UINT msg, WPARAM w, LPARAM l)
{
    LRESULT got;
    BOOL format = msg == EM_SETPARAFORMAT || msg == EM_SETCHARFORMAT;
    if (msg >= WM_USER || msg == EM_SETSEL)
        line("   message %x w=%x, l is ours=%d", msg, w, l == expected);
    if (format)
        line("   size=%d mask=%x", ((DWORD *)l)[0], ((DWORD *)l)[1]);
    if (msg == EM_EXSETSEL)
        line("   from %d to %d", ((DWORD *)l)[0], ((DWORD *)l)[1]);
    got = CallWindowProcA(before_us, h, msg, w, l);
    if (format || msg == EM_EXSETSEL)
        line("   answer=%d", got);
    return got;
}
static void selected(HWND h)
{
    CHARRANGE range;
    DWORD from, to;
    CallWindowProcA(before_us, h, EM_EXGETSEL, 0, P(&range));
    CallWindowProcA(before_us, h, EM_GETSEL, P(&from), P(&to));
    line("  selected %d to %d, or %d to %d", range.cpMin, range.cpMax, from, to);
}
/* What GetRuntimeClass, in slot 0, says. */
static char *class_name(DWORD *object)
{
    return *(char **)invoke(*(DWORD *)object[0], object, 0, 0);
}
static void rich_edit(void)
{
    static DWORD parent[64], rich[64], table[64];
    static PARAFORMAT para;
    static CHARFORMATA chars;
    RECT rect, shown;
    char name[60];
    DWORD got, last, i;
    HWND h;
    line("rich edit: RICHED32 loaded before=%d", GetModuleHandleA("RICHED32.DLL") != 0);
    call0(567, parent);
    call1(1651, parent, top);
    call0(567, rich);
    SetRect(&rect, 10, 20, 110, 80);
    SetLastError(4242);
    got = call(2111, rich, 4, WS_CHILD | WS_VISIBLE | ES_MULTILINE, P(&rect), P(parent), 1003);
    last = GetLastError();
    line(" Create=%d last=%d RICHED32 loaded=%d window=%d", got, last,
         GetModuleHandleA("RICHED32.DLL") != 0, rich[8] != 0);
    h = (HWND)rich[8];
    if (!h)
        return;
    GetClassNameA(h, name, 60);
    GetWindowRect(h, &shown);
    MapWindowPoints(0, top, (POINT *)&shown, 2);
    line(" class [%s] style=%x ex=%x id=%d parent=%d at %d,%d,%d,%d text length=%d", name,
         GetWindowLongA(h, GWL_STYLE), GetWindowLongA(h, GWL_EXSTYLE), GetDlgCtrlID(h),
         GetParent(h) == top, shown.left, shown.top, shown.right, shown.bottom,
         GetWindowTextLengthA(h));
    SetWindowTextA(h, "some words to select");
    before_us = (WNDPROC)SetWindowLongA(h, GWL_WNDPROC, P(recorder));
    line(" SetSel (6134) with 2 and 5");
    call2(6134, rich, 2, 5);
    selected(h);
    line(" SetSel (6134) with -1 and 0");
    call2(6134, rich, -1, 0);
    selected(h);
    line(" SetSel (6134) with 0 and -1");
    call2(6134, rich, 0, -1);
    selected(h);
    line(" SetSel (6134) with 5 and 2, then 3 and 99");
    call2(6134, rich, 5, 2);
    selected(h);
    call2(6134, rich, 3, 99);
    selected(h);
    chars.cbSize = 1;
    chars.dwMask = CFM_BOLD;
    chars.dwEffects = CFE_BOLD;
    expected = P(&chars);
    line(" SetSelectionCharFormat (6136)");
    got = call1(6136, rich, &chars);
    line("  returned %d, size=%d", got, chars.cbSize);
    para.cbSize = 1;
    para.dwMask = PFM_ALIGNMENT;
    para.wAlignment = PFA_CENTER;
    expected = P(&para);
    line(" SetParaFormat (6070)");
    got = call1(6070, rich, &para);
    line("  returned %d, size=%d", got, para.cbSize);
    SetWindowLongA(h, GWL_WNDPROC, P(before_us));
    for (i = 0; i < 60; i++)
        table[i] = ((DWORD *)rich[0])[i];
    rich[0] = P(table);
    SetLastError(4242);
    call0(781, rich);
    last = GetLastError();
    line(" the destructor: last=%d window=%d field=%d class=%s", last, IsWindow(h), rich[8],
         class_name(rich));
    call0(567, rich);
    SetLastError(4242);
    call0(781, rich);
    line(" without a window: last=%d class=%s", GetLastError(), class_name(rich));
    call0(567, rich);
    line(" Create without a parent");
    SetLastError(4242);
    got = call(2111, rich, 4, WS_POPUP, P(&rect), 0, 0);
    line("  Create=%d window=%d", got, rich[8] != 0);
    call0(2446, rich);
    call0(2463, parent);
}

/* The program has strings with MFC's IDs. */
static void own_strings(void)
{
    line("the program's own strings");
    start_case("bad");
    update(GET_INT, TRUE);
    call0(540, &text);
    start_case("abc");
    limit = 2;
    update(MAX_CHARS, TRUE);
    call0(800, &text);
    low = -5;
    high = 10;
    start_case("11");
    update(INT_AND_RANGE, TRUE);
    line(" a control that isn't there");
    update(NO_CONTROL, TRUE);
}

/* OnInitDialog of a CDialog with a control that isn't there. */
static DWORD __fastcall own_init(DWORD *self)
{
    DWORD got;
    PostMessageA((HWND)self[8], WM_COMMAND, IDCANCEL, 0);
    reached = 0;
    got = call0(4710, self);
    line("  OnInitDialog=%d reached=%d flags=%x result=%d", got, reached, self[10], self[12]);
    return got;
}
static HWND made;
static BOOL ends;
static DWORD __fastcall modeless_init(DWORD *self)
{
    DWORD got;
    made = (HWND)self[8];
    reached = 0;
    got = call0(4710, self);
    line("  OnInitDialog=%d reached=%d m_hWnd=%d window=%d flags=%x result=%d", got, reached, self[8] != 0,
         !!IsWindow(made), self[10], self[12]);
    if (ends) {
        call1(2645, self, 7);
        line("  EndDialog: m_hWnd=%d window=%d flags=%x result=%d", self[8] != 0, !!IsWindow(made),
             self[10], self[12]);
    }
    return got;
}
static void dialogs(void)
{
    static DWORD dialog[64], table[64];
    int i, k;
    line("CDialog::DoModal (2514), closed by a posted IDCANCEL");
    for (what = GET_INT; what >= 0; what = what == GET_INT ? NO_CONTROL : -1) {
        call2(324, dialog, 101, 0);
        for (i = 0; i < 60; i++)
            table[i] = ((DWORD *)dialog[0])[i];
        table[35] = P(exchange);
        table[49] = P(own_init);
        dialog[0] = P(table);
        line(what == GET_INT ? " a control that is there" : " a control that isn't there");
        line("  DoModal=%d", call0(2514, dialog));
        call0(641, dialog);
    }
    line("CDialog::Create (2086)");
    for (k = 0; k < 3; k++) {
        what = k == 1 ? NO_CONTROL : GET_INT;
        ends = k == 2;
        call2(324, dialog, 0, 0);
        table[49] = P(modeless_init);
        dialog[0] = P(table);
        line(k == 0 ? " a control that is there" : k == 1 ? " a control that isn't there" : " EndDialog (2645)");
        i = call2(2086, dialog, 101, dlg);
        line("  flags=%x result=%d", dialog[10], dialog[12]);
        line("  Create=%d m_hWnd=%d first=%d now=%d visible=%d", i, dialog[8] != 0,
             made != 0, !!IsWindow(made), !!IsWindowVisible(made));
        for (i = 0; k == 0 && i < 3; i++) {
            MSG m;
            int nulls = 0;
            if (i == 0)
                call0(4853, dialog);
            else
                call1(2645, dialog, i == 1 ? 9 : 5);
            while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE) && m.message != WM_PAINT)
                nulls += m.message == WM_NULL && m.hwnd == made;
            line("  %s: flags=%x result=%d window=%d WM_NULL=%d", i == 0 ? "OnOK (4853)" : "EndDialog",
                 dialog[10], dialog[12], !!IsWindow(made), nulls);
        }
        call0(641, dialog);
        line("  after the destructor: window=%d", !!IsWindow(made));
    }
}

static DWORD __fastcall instance(void *self)
{
    static WNDCLASSA wc;
    DWORD i, *state;
    wc.lpfnWndProc = window_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "ExchangeProbe";
    RegisterClassA(&wc);
    top = CreateWindowExA(0, "ExchangeProbe", "Probe", WS_POPUP | WS_VISIBLE, 0, 0, 300, 200, 0, 0,
                          wc.hInstance, 0);
    one = CreateWindowExA(0, "EDIT", "", WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOHSCROLL, 0,
                          100, 200, 20, top, (HMENU)1001, wc.hInstance, 0);
    two = CreateWindowExA(0, "EDIT", "", WS_CHILD | WS_VISIBLE, 0, 130, 200, 20, top, (HMENU)1002,
                          wc.hInstance, 0);
    SendMessageA(one, EM_LIMITTEXT, 0, 0);
    SetActiveWindow(top);
    call0(567, dlg);
    call1(1651, dlg, top);
    for (i = 0; i < 60; i++)
        slots[i] = ((DWORD *)dlg[0])[i];
    slots[35] = P(exchange);
    dlg[0] = P(slots);
    /* Strings are looked for in this module first: one without them, then
       this program. */
    state = (DWORD *)call0(1168, 0);
    line("strings are looked for in the program=%d", state[3] == P(GetModuleHandleA(0)));
    state[3] = P(GetModuleHandleA("KERNEL32.DLL"));
    integers();
    strings();
    checks();
    order();
    state[3] = P(GetModuleHandleA(0));
    own_strings();
    dialogs();
    call0(2463, dlg);
    rich_edit();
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
    log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    mfc = LoadLibraryA("MFC42.DLL");
    if (!mfc)
        ExitProcess(1);
    version();
    call1(561, app, 0);
    for (i = 0; i < 41; i++)
        methods[i] = ((DWORD *)app[0])[i];
    methods[22] = P(instance);
    methods[37] = P(own_box);
    app[0] = P(methods);
    main_fn = (void *)fn(1576);
    main_fn(GetModuleHandleA(0), 0, "", SW_SHOW);
    line("done");
    ExitProcess(0);
}
