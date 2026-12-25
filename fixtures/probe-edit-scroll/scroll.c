/* When an edit control scrolls to its caret: EM_SETSEL, EM_REPLACESEL,
 * EM_SCROLLCARET and typing, on controls with one and several lines. After
 * each step it logs the length of the text, the selection, the first line
 * in view, the vertical scroll bar's position, where the first character
 * is in pixels, and how often the parent was told of scrolling. See
 * README.md. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND parent, edit;
static int notes[2];

static LRESULT CALLBACK main_proc(HWND w, UINT m, WPARAM wp, LPARAM lp) {
    if (m == WM_COMMAND && HIWORD(wp) == EN_VSCROLL) notes[0]++;
    if (m == WM_COMMAND && HIWORD(wp) == EN_HSCROLL) notes[1]++;
    return DefWindowProcA(w, m, wp, lp);
}

static void state(const char *step) {
    DWORD from = 0, to = 0;
    LRESULT at = SendMessageA(edit, EM_POSFROMCHAR, 0, 0);
    LRESULT line = SendMessageA(edit, EM_GETFIRSTVISIBLELINE, 0, 0);
    SendMessageA(edit, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    fprintf(out, "  %s: length %d, selection %lu to %lu, first %ld, bar %d, x %d",
            step, GetWindowTextLengthA(edit), from, to, (long)line,
            GetScrollPos(edit, SB_VERT), (short)LOWORD(at));
    fprintf(out, ", EN_VSCROLL %d, EN_HSCROLL %d\n", notes[0], notes[1]);
    notes[0] = notes[1] = 0;
}

static void select_to(int from, int to) { SendMessageA(edit, EM_SETSEL, from, to); }
static void end(void) {
    int n = GetWindowTextLengthA(edit);
    select_to(n, n);
}
static void add(const char *text) { SendMessageA(edit, EM_REPLACESEL, 0, (LPARAM)text); }
static void caret(void) { SendMessageA(edit, EM_SCROLLCARET, 0, 0); }
static void type(char c) { SendMessageA(edit, WM_CHAR, c, 1); }

static void run(DWORD style, const char *name, BOOL focus) {
    static char text[2000];
    int i, lines = style & ES_MULTILINE;
    fprintf(out, "%s, %s\n", name, focus ? "with the focus" : "without the focus");
    edit = CreateWindowExA(0, "EDIT", "", WS_CHILD | WS_VISIBLE | style, 10, 10, 200,
                           lines ? 100 : 20, parent, (HMENU)1, GetModuleHandleA(NULL), NULL);
    SendMessageA(edit, WM_SETFONT, (WPARAM)GetStockObject(SYSTEM_FIXED_FONT), 0);
    SetFocus(focus ? edit : parent);
    /* A log from nothing, longer than the control is high. */
    for (i = 0; i < 9; i++) {
        wsprintfA(text, lines ? "log %d\r\n" : "log %d, ", i);
        end();
        if (i == 8) state("log, EM_SETSEL");
        add(text);
    }
    state("log, EM_REPLACESEL");
    text[0] = 0;
    for (i = 0; i < 40; i++)
        wsprintfA(text + lstrlenA(text), lines ? "line %d\r\n" : "word %d ", i);
    SetWindowTextA(edit, text);
    state("WM_SETTEXT");
    select_to(0, -1);
    state("EM_SETSEL 0, -1");
    select_to(-1, 0);
    state("EM_SETSEL -1, 0");
    end();
    state("EM_SETSEL end");
    add(lines ? "one\r\n" : "one ");
    state("EM_REPLACESEL");
    end();
    state("EM_SETSEL end");
    add(lines ? "two\r\n" : "two ");
    state("EM_REPLACESEL");
    select_to(0, 0);
    state("EM_SETSEL 0, 0");
    caret();
    state("EM_SCROLLCARET");
    end();
    state("EM_SETSEL end");
    caret();
    state("EM_SCROLLCARET");
    select_to(0, 0);
    state("EM_SETSEL 0, 0");
    type('x');
    state("typing");
    end();
    state("EM_SETSEL end");
    type('y');
    state("typing");
    select_to(0, 0);
    state("EM_SETSEL 0, 0");
    add("z");
    state("EM_REPLACESEL");
    select_to(100, 110);
    state("EM_SETSEL 100, 110");
    SendMessageA(edit, WM_KEYDOWN, VK_RIGHT, 1);
    state("Right");
    DestroyWindow(edit);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static const struct { DWORD style; const char *name; } kinds[] = {
        {ES_MULTILINE, "several lines"},
        {ES_MULTILINE | ES_AUTOVSCROLL, "several lines, ES_AUTOVSCROLL"},
        {ES_MULTILINE | WS_VSCROLL, "several lines, WS_VSCROLL"},
        {ES_MULTILINE | ES_AUTOVSCROLL | WS_VSCROLL, "several lines, ES_AUTOVSCROLL, WS_VSCROLL"},
        {ES_MULTILINE | ES_AUTOVSCROLL | WS_VSCROLL | ES_READONLY,
         "several lines, ES_AUTOVSCROLL, WS_VSCROLL, ES_READONLY"},
        {ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | WS_VSCROLL | WS_HSCROLL,
         "several lines, ES_AUTOVSCROLL, ES_AUTOHSCROLL, both bars"},
        {0, "one line"},
        {ES_AUTOHSCROLL, "one line, ES_AUTOHSCROLL"},
        {ES_AUTOVSCROLL, "one line, ES_AUTOVSCROLL"},
        {ES_AUTOHSCROLL | ES_READONLY, "one line, ES_AUTOHSCROLL, ES_READONLY"},
    };
    WNDCLASSA wc = {0};
    int i;
    out = fopen("C:\\SCROLL.TXT", "w");
    wc.lpfnWndProc = main_proc;
    wc.hInstance = inst;
    wc.lpszClassName = "scrollprobe";
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "scrollprobe", "scroll", WS_POPUP | WS_CAPTION | WS_VISIBLE, 50,
                             50, 300, 200, NULL, NULL, inst, NULL);
    SetForegroundWindow(parent);
    for (i = 0; i < 2 * (int)(sizeof kinds / sizeof *kinds); i++) {
        run(kinds[i / 2].style, kinds[i / 2].name, !(i & 1));
        fflush(out);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
