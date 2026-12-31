/* SysReAllocString and SysReAllocStringLen of OLEAUT32.DLL: what is in the
 * string after them, with no text given (NULL), with text of the string
 * itself, and with no string yet. Writes C:\BSTR\BSTR32.TXT.
 * build.sh builds it. */
#include <windows.h>
#include <oleauto.h>
#include <stdio.h>

static FILE *out;

/* The characters of s, "." for a 0 and "?" for one that isn't a letter of
 * ours, up to `known`; then its end. */
static void show(const char *what, int result, BSTR s, unsigned known)
{
    unsigned i, n = s ? SysStringLen(s) : 0;
    fprintf(out, "%s: %d, ", what, result);
    if (!s) {
        fprintf(out, "NULL\n");
        return;
    }
    fprintf(out, "length %u, \"", n);
    for (i = 0; i < n && i < known; i++)
        fputc(s[i] == 0 ? '.' : s[i] < 128 ? (char)s[i] : '?', out);
    fprintf(out, "\"%s, end %u\n", n > known ? " and more" : "", s[n]);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d)
{
    static const unsigned lengths[] = {0, 1, 4, 7, 8, 9, 12, 100, 5000};
    char what[80];
    unsigned i;
    BSTR s;
    int r;

    out = fopen("C:\\BSTR\\BSTR32.TXT", "w");
    if (!out)
        return 1;
    for (i = 0; i < sizeof lengths / sizeof *lengths; i++) {
        s = SysAllocString(L"ABCDEFGH");
        r = SysReAllocStringLen(&s, NULL, lengths[i]);
        sprintf(what, "Len, NULL, %u", lengths[i]);
        show(what, r, s, 8);
        SysFreeString(s);
    }
    s = SysAllocString(L"ABCDEFGH");
    r = SysReAllocStringLen(&s, s, 4);
    show("Len, itself, 4", r, s, 4);
    SysFreeString(s);
    s = SysAllocString(L"ABCDEFGH");
    r = SysReAllocStringLen(&s, s + 2, 4);
    show("Len, itself from 2, 4", r, s, 4);
    SysFreeString(s);
    s = SysAllocString(L"ABCDEFGH");
    r = SysReAllocStringLen(&s, L"xyz", 3);
    show("Len, xyz, 3", r, s, 3);
    SysFreeString(s);
    s = NULL;
    r = SysReAllocStringLen(&s, L"xyz", 3);
    show("Len, no string, xyz, 3", r, s, 3);
    SysFreeString(s);
    s = NULL;
    r = SysReAllocStringLen(&s, NULL, 3);
    show("Len, no string, NULL, 3", r, s, 0);
    SysFreeString(s);
    s = SysAllocString(L"ABCDEFGH");
    r = SysReAllocString(&s, L"xyz");
    show("String, xyz", r, s, 3);
    SysFreeString(s);
    s = SysAllocString(L"ABCDEFGH");
    r = SysReAllocString(&s, NULL);
    show("String, NULL", r, s, 8);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
