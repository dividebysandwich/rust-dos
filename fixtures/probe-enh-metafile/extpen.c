/* What GetObjectType and GetObject give for the pens of Wine's gdi32
 * pen test (tests/conformance/wine/gdi32/pen.c, test_logpen): each style,
 * made by CreatePen, by ExtCreatePen as a cosmetic pen 1 wide and as a
 * geometric pen 3 wide with a solid brush. Writes C:\EXTPEN\EXTPEN.TXT,
 * one line a pen, then "done". */
#include <windows.h>

static HANDLE logf;

static void put(const char *s)
{
    DWORD got;
    WriteFile(logf, s, lstrlenA(s), &got, 0);
    WriteFile(logf, "\r\n", 2, &got, 0);
}

static const struct {
    DWORD style;
    const char *name;
} styles[] = {
    {PS_SOLID, "solid"},
    {PS_DASH, "dash"},
    {PS_DOT, "dot"},
    {PS_DASHDOT, "dashdot"},
    {PS_DASHDOTDOT, "dashdotdot"},
    {PS_NULL, "null"},
    {PS_INSIDEFRAME, "insideframe"},
    {PS_USERSTYLE, "userstyle"},
    {PS_ALTERNATE, "alternate"},
};

static void report(const char *how, const char *name, HPEN pen, DWORD made)
{
    char line[256];
    char buf[256];
    DWORD type, size, full, err;
    if (!pen) {
        wsprintfA(line, "%s %s: no pen, err %lu", how, name, made);
        put(line);
        return;
    }
    type = GetObjectType(pen);
    SetLastError(0);
    size = GetObjectA(pen, 0, 0);
    err = GetLastError();
    full = GetObjectA(pen, sizeof buf, buf);
    wsprintfA(line, "%s %s: type %lu size %lu err %lu full %lu stock-null %d",
              how, name, type, size, err, full,
              pen == (HPEN)GetStockObject(NULL_PEN));
    put(line);
    DeleteObject(pen);
}

void start(void)
{
    LOGBRUSH lb;
    DWORD user[2] = {0xabc, 0xdef};
    unsigned i;
    HPEN pen;
    CreateDirectoryA("C:\\EXTPEN", 0);
    logf = CreateFileA("C:\\EXTPEN\\EXTPEN.TXT", GENERIC_WRITE, 0, 0,
                       CREATE_ALWAYS, 0, 0);
    {
        char line[64];
        wsprintfA(line, "GetVersion %08lX", GetVersion());
        put(line);
    }
    lb.lbStyle = BS_SOLID;
    lb.lbColor = RGB(0x12, 0x34, 0x56);
    lb.lbHatch = 0;
    for (i = 0; i < sizeof styles / sizeof styles[0]; i++) {
        DWORD s = styles[i].style;
        SetLastError(0);
        pen = CreatePen(s, 1, lb.lbColor);
        report("CreatePen", styles[i].name, pen, GetLastError());
        SetLastError(0);
        if (s == PS_USERSTYLE)
            pen = ExtCreatePen(PS_COSMETIC | s, 1, &lb, 2, user);
        else
            pen = ExtCreatePen(PS_COSMETIC | s, 1, &lb, 0, 0);
        report("ExtCreatePen cosmetic", styles[i].name, pen, GetLastError());
        SetLastError(0);
        if (s == PS_USERSTYLE)
            pen = ExtCreatePen(PS_GEOMETRIC | s, 3, &lb, 2, user);
        else
            pen = ExtCreatePen(PS_GEOMETRIC | s, 3, &lb, 0, 0);
        report("ExtCreatePen geometric", styles[i].name, pen, GetLastError());
    }
    /* The probe's earlier pen (emfprb.c, "its type"). */
    SetLastError(0);
    pen = ExtCreatePen(PS_GEOMETRIC | PS_ENDCAP_FLAT, 5, &lb, 0, 0);
    report("ExtCreatePen geometric flat", "solid", pen, GetLastError());
    put("done");
    CloseHandle(logf);
    ExitProcess(0);
}
