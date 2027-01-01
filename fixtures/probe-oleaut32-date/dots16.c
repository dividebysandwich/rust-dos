/* The rows "number" of date32.c for the 16-bit OLE2DISP.DLL:
 * VarDateFromStr of texts with a point or a comma. Writes
 * C:\DATE32\DOTS16.TXT. build.sh builds it. */
#include <windows.h>

typedef struct { DWORD words[2]; } DateBits;
typedef long (FAR PASCAL *ParseDate)(LPCSTR, DWORD, DWORD, DateBits FAR *);

static const struct { LPCSTR text; DWORD lcid; } in[] = {
    {"1.5", 0x0409}, {"13.50", 0x0409}, {"1,234", 0x0409}, {"1.5", 0x0407},
    {"1,5", 0x0407}, {"10.01.1996", 0x0409}, {"12.25.2010", 0x0409},
    {"10.01", 0x0409}, {"10.01", 0x0407}, {"10,1", 0x0409}, {"1.5.", 0x0409},
    {"1.1996", 0x0409}, {"10.01.96", 0x0809}, {"5/6/1996", 0x0C0A},
};

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE library = LoadLibrary("OLE2DISP.DLL");
    ParseDate parse = (ParseDate)GetProcAddress(library, MAKEINTRESOURCE(80));
    HFILE log = _lcreat("C:\\DATE32\\DOTS16.TXT", 0);
    char line[120];
    unsigned i;

    (void) current;
    (void) previous;
    (void) cmd;
    (void) show;
    for (i = 0; i < sizeof in / sizeof *in; i++) {
        DateBits date = {{0, 0}};
        long hr = parse(in[i].text, in[i].lcid, 0, &date);

        /* The date's bits: no real numbers, for which Open Watcom's program
         * would need a coprocessor library. */
        _lwrite(log, line, wsprintf(line, "number %s %04lX %08lX %08lX%08lX\r\n",
                                    (LPSTR)in[i].text, in[i].lcid, hr,
                                    date.words[1], date.words[0]));
    }
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    return 0;
}
