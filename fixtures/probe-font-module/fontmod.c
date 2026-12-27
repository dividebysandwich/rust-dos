/* AddFontResource and RemoveFontResource with a module's handle in place of
   a file's name. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\FONTMOD.TXT"
#define COPY "C:\\PRB\\ZOURE.FON"

static char line[300];
static char data[30000];
static int found;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

int FAR PASCAL _export each(LPLOGFONT f, LPTEXTMETRIC t, int type, LPARAM lp) {
    found++;
    return 1;
}

/* How many sizes GDI lists of the copy's face, and what a font of it is. */
static void state(LPCSTR what, HINSTANCE h) {
    HDC dc = GetDC(0);
    HFONT f = CreateFont(16, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Zourier"), old;
    char face[40];
    found = 0;
    EnumFontFamilies(dc, "Zourier", (FONTENUMPROC)each, 0);
    old = SelectObject(dc, f);
    GetTextFace(dc, sizeof(face), face);
    SelectObject(dc, old);
    DeleteObject(f);
    ReleaseDC(0, dc);
    wsprintf(line, "%s; sizes %d, a font of it is %s, module %d in use %d", what, found, (LPSTR)face,
             GetModuleHandle("ZOURE") != 0, h && GetModuleHandle("ZOURE") ? GetModuleUsage(GetModuleHandle("ZOURE")) : -1);
    put(line);
}

static void call(LPCSTR what, BOOL add, LPCSTR arg, HINSTANCE h) {
    char s[120];
    int r = add ? AddFontResource(arg) : RemoveFontResource(arg);
    wsprintf(s, "%s %s = %d", (LPSTR)(add ? "add" : "remove"), what, r);
    state(s, h);
}

static BOOL copy(void) {
    HFILE f = _lopen("C:\\WINDOWS\\FONTS\\COURE.FON", OF_READ);
    UINT n, i;
    if (f == HFILE_ERROR)
        return FALSE;
    n = _lread(f, data, sizeof(data));
    _lclose(f);
    for (i = 0; i + 7 < n; i++)
        if (data[i] == 'C' && (data[i + 1] == 'o' && data[i + 2] == 'u' && data[i + 3] == 'r' && data[i + 4] == 'i' ||
                               data[i + 1] == 'O' && data[i + 2] == 'U' && data[i + 3] == 'R' && data[i + 4] == 'E'))
            data[i] = 'Z';
    f = _lcreat(COPY, 0);
    _lwrite(f, data, n);
    _lclose(f);
    wsprintf(line, "copy of %u bytes", n);
    put(line);
    return TRUE;
}

#define OF(h) ((LPCSTR)MAKELONG(h, 0))

int PASCAL WinMain(HINSTANCE i, HINSTANCE prev, LPSTR cmd, int show) {
    HINSTANCE h;
    HMODULE m;
    _lclose(_lcreat(LOG, 0));
    if (!copy()) {
        put("no COURE.FON");
        put("done");
        return 0;
    }
    state("at first", 0);
    h = LoadLibrary(COPY);
    wsprintf(line, "LoadLibrary %s, its instance is its module: %d", (LPSTR)(h > HINSTANCE_ERROR ? "works" : "fails"),
             h == (HINSTANCE)GetModuleHandle("ZOURE"));
    put(line);
    state("loaded", h);
    call("the module", TRUE, OF(h), h);
    call("it again", TRUE, OF(h), h);
    call("it", FALSE, OF(h), h);
    call("it", FALSE, OF(h), h);
    call("it once more", FALSE, OF(h), h);
    call("the module", TRUE, OF(h), h);
    FreeLibrary(h);
    state("FreeLibrary", h);
    call("the module after FreeLibrary", FALSE, OF(h), h);
    call("it again", FALSE, OF(h), h);
    h = LoadLibrary(COPY);
    state("loaded again", h);
    call("the module", TRUE, OF(h), h);
    call("the file", FALSE, COPY, h);
    call("the module", FALSE, OF(h), h);
    call("the file", TRUE, COPY, h);
    call("the module", FALSE, OF(h), h);
    call("the file", FALSE, COPY, h);
    call("the module", TRUE, OF(h), h);
    call("the file", TRUE, COPY, h);
    call("the file", FALSE, COPY, h);
    call("the module", FALSE, OF(h), h);
    while (GetModuleHandle("ZOURE") && GetModuleUsage(GetModuleHandle("ZOURE")) > 0 && found++ < 9) FreeLibrary(h);
    state("freed", h);
    m = GetModuleHandle("USER");
    call("USER", TRUE, OF(m), 0);
    call("the program", TRUE, OF(i), 0);
    call("the program's module", TRUE, OF(GetModuleHandle("FONTMOD")), 0);
    call("0", TRUE, OF(0), 0);
    call("5", TRUE, OF(5), 0);
    put("done");
    return 0;
}
