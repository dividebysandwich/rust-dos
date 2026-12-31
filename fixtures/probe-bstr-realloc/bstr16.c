/* bstr32.c's calls of OLE2DISP.DLL, the 16-bit one, whose strings are of
 * bytes. Writes C:\BSTR\BSTR16.TXT. build.sh builds it. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef char __far *BSTR16;
typedef BSTR16 (__far __pascal *ALLOC)(const char __far *);
typedef int (__far __pascal *REALLOC)(BSTR16 __far *, const char __far *);
typedef int (__far __pascal *REALLOCLEN)(BSTR16 __far *, const char __far *, unsigned);
typedef unsigned (__far __pascal *LEN)(BSTR16);
typedef long (__far __pascal *INIT)(void __far *);

static FILE *out;
static LEN len;

static void show(const char *what, int result, BSTR16 s, unsigned known)
{
    unsigned i, n = s ? len(s) : 0;
    fprintf(out, "%s: %d, ", what, result);
    if (!s) {
        fprintf(out, "NULL\n");
        return;
    }
    fprintf(out, "length %u, \"", n);
    for (i = 0; i < n && i < known; i++)
        fputc(s[i] ? s[i] : '.', out);
    fprintf(out, "\"%s, end %u\n", n > known ? " and more" : "", (unsigned char)s[n]);
}

int PASCAL WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    static const unsigned lengths[] = {0, 1, 4, 7, 8, 9, 12, 100, 5000};
    HINSTANCE ole2, disp;
    ALLOC alloc;
    REALLOC re;
    REALLOCLEN relen;
    char what[80];
    unsigned i;
    BSTR16 s;
    int r;

    out = fopen("C:\\BSTR\\BSTR16.TXT", "w");
    if (!out)
        return 1;
    ole2 = LoadLibrary("OLE2.DLL");
    disp = LoadLibrary("OLE2DISP.DLL");
    if (ole2 < HINSTANCE_ERROR || disp < HINSTANCE_ERROR) {
        fprintf(out, "no OLE2 (%u, %u)\ndone\n", ole2, disp);
        fclose(out);
        return 1;
    }
    /* The strings are of the task's allocator. */
    ((INIT)GetProcAddress(ole2, "OleInitialize"))(NULL);
    alloc = (ALLOC)GetProcAddress(disp, "SysAllocString");
    re = (REALLOC)GetProcAddress(disp, "SysReAllocString");
    relen = (REALLOCLEN)GetProcAddress(disp, "SysReAllocStringLen");
    len = (LEN)GetProcAddress(disp, "SysStringLen");
    for (i = 0; i < sizeof lengths / sizeof *lengths; i++) {
        s = alloc("ABCDEFGH");
        r = relen(&s, NULL, lengths[i]);
        sprintf(what, "Len, NULL, %u", lengths[i]);
        show(what, r, s, 8);
    }
    s = alloc("ABCDEFGH");
    r = relen(&s, s, 4);
    show("Len, itself, 4", r, s, 4);
    s = alloc("ABCDEFGH");
    r = relen(&s, s + 2, 4);
    show("Len, itself from 2, 4", r, s, 4);
    s = alloc("ABCDEFGH");
    r = relen(&s, "xyz", 3);
    show("Len, xyz, 3", r, s, 3);
    s = NULL;
    r = relen(&s, "xyz", 3);
    show("Len, no string, xyz, 3", r, s, 3);
    s = NULL;
    r = relen(&s, NULL, 3);
    show("Len, no string, NULL, 3", r, s, 0);
    s = alloc("ABCDEFGH");
    r = re(&s, "xyz");
    show("String, xyz", r, s, 3);
    s = alloc("ABCDEFGH");
    r = re(&s, NULL);
    show("String, NULL", r, s, 8);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
