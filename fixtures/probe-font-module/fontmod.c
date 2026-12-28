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

/* The same for a TrueType font: a copy of ARIAL.TTF with another face name,
   and the .FOT file that CreateScalableFontResource writes for it. */
#define TTF "C:\\PRB\\ZRIAL.TTF"
#define FOT "C:\\PRB\\ZRIAL.FOT"

static BOOL copy_truetype(void) {
    HFILE f = _lopen("C:\\WINDOWS\\FONTS\\ARIAL.TTF", OF_READ), out;
    UINT n, i;
    if (f == HFILE_ERROR)
        return FALSE;
    out = _lcreat(TTF, 0);
    while ((n = _lread(f, data, 30000)) != 0 && n != (UINT)-1) {
        for (i = 0; i + 9 < n; i++)
            if (data[i] == 'A' && data[i + 1] == 'r' && data[i + 2] == 'i' && data[i + 3] == 'a' && data[i + 4] == 'l' ||
                data[i] == 'A' && data[i + 2] == 'r' && data[i + 4] == 'i' && data[i + 6] == 'a' && data[i + 8] == 'l')
                data[i] = 'Z';
        _lwrite(out, data, n);
    }
    _lclose(out);
    _lclose(f);
    return TRUE;
}

static void truetype(LPCSTR what, int r, HINSTANCE h) {
    HDC dc = GetDC(0);
    int uses = h > HINSTANCE_ERROR ? GetModuleUsage(h) : -1;
    found = 0;
    EnumFontFamilies(dc, "Zrial", (FONTENUMPROC)each, 0);
    ReleaseDC(0, dc);
    wsprintf(line, "%s = %d; sizes %d, in use %d", what, r, found, uses);
    put(line);
}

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
    call("the file, its module not loaded", TRUE, COPY, h);
    call("the file", FALSE, COPY, h);
    if (copy_truetype()) {
        truetype("CreateScalableFontResource", CreateScalableFontResource(0, FOT, TTF, NULL), 0);
        h = LoadLibrary(FOT);
        truetype("LoadLibrary of the .FOT", h > HINSTANCE_ERROR, h);
        truetype("add the .FOT's module", AddFontResource(OF(h)), h);
        truetype("add it again", AddFontResource(OF(h)), h);
        truetype("remove it", RemoveFontResource(OF(h)), h);
        truetype("remove it", RemoveFontResource(OF(h)), h);
        truetype("add the .FOT file", AddFontResource(FOT), h);
        truetype("remove its module", RemoveFontResource(OF(h)), h);
        if (h > HINSTANCE_ERROR) FreeLibrary(h);
    }
    h = LoadLibrary("C:\\WINDOWS\\FONTS\\COURE.FON");
    truetype("LoadLibrary of COURE.FON", h > HINSTANCE_ERROR, h);
    truetype("add its module", AddFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("add its module", AddFontResource(OF(h)), h);
    truetype("add it again", AddFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("remove it", RemoveFontResource(OF(h)), h);
    truetype("add its module", AddFontResource(OF(h)), h);
    truetype("add the file", AddFontResource("COURE.FON"), h);
    if (h > HINSTANCE_ERROR) FreeLibrary(h);
    m = GetModuleHandle("USER");
    call("USER", TRUE, OF(m), 0);
    call("the program", TRUE, OF(i), 0);
    call("the program's module", TRUE, OF(GetModuleHandle("FONTMOD")), 0);
    call("0", TRUE, OF(0), 0);
    call("5", TRUE, OF(5), 0);
    put("done");
    return 0;
}
