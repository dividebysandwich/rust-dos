#include <windows.h>
#include <string.h>

#define EN_US 0x0409UL
#define EN_GB 0x0809UL
#define EN_AU 0x0C09UL
#define DE_DE 0x0407UL
#define JA_JP 0x0411UL
#define TIME_ONLY 1UL
#define DATE_ONLY 2UL
#define NO_OVERRIDE 0x80000000UL
#define VT_BSTR 8
#define VT_DATE 7

typedef struct DateBits {
    DWORD words[2];
} DateBits;

typedef struct Variant16 {
    WORD type, reserved[3];
    union {
        DateBits date;
        LPSTR string;
    } value;
} Variant16;

typedef long (FAR PASCAL *ParseDate)(LPCSTR, DWORD, DWORD, DateBits FAR *);
typedef long (FAR PASCAL *ChangeType)(Variant16 FAR *, Variant16 FAR *,
                                    DWORD, WORD, WORD);
typedef LPSTR (FAR PASCAL *AllocString)(LPCSTR);
typedef void (FAR PASCAL *FreeString)(LPSTR);

struct DateCase { LPCSTR input; DWORD locale, flags; };
static const struct DateCase tests[] = {
    {"1/10/1996", EN_US, 0}, {"1/10/1996", EN_GB, 0},
    {"1/10/1996", EN_AU, 0}, {"1/10/1996", EN_US, NO_OVERRIDE},
    {"1/10/1996", 0x0400, 0}, {"1/10/1996", 0x1234, 0},
    {"13/2/1996", EN_US, 0}, {"2/13/1996", EN_GB, 0},
    {"1996/01/10", JA_JP, 0}, {"1996-01-10", EN_US, 0},
    {"10.01.1996", DE_DE, 0}, {"1-10-1996", EN_US, 0},
    {"1/10-1996", EN_US, 0}, {" 01/10/1996 ", EN_US, 0},
    {"10 January 1996", EN_US, 0}, {"Jan. 10, 1996", EN_US, 0},
    {"1/10/29", EN_US, 0}, {"1/10/30", EN_US, 0},
    {"1/10/00", EN_US, 0}, {"1/10/0099", EN_US, 0},
    {"1/10/0100", EN_US, 0}, {"1/10/10000", EN_US, 0},
    {"2/29/1900", EN_US, 0}, {"2/29/2000", EN_US, 0},
    {"2/30/1996", EN_US, 0}, {"1/0/1996", EN_US, 0},
    {"12/29/1899 06:00:00", EN_US, 0},
    {"1/10/1996 8:30:25 PM", EN_US, 0},
    {"1/10/1996 8:30:25 PM", EN_US, DATE_ONLY},
    {"1/10/1996 8:30:25 PM", EN_US, TIME_ONLY},
    {"1/10/1996 8:30:25 PM", EN_US, TIME_ONLY | DATE_ONLY},
    {"1/10/1996", EN_US, TIME_ONLY}, {"1/10/1996", EN_US, DATE_ONLY},
    {"8:30:25 PM", EN_US, 0}, {"8:30:25 PM", EN_US, DATE_ONLY},
    {"8:30:25 PM", EN_US, TIME_ONLY}, {"24:00", EN_US, 0},
    {"12:00 AM", EN_US, 0}, {"12:00 PM", EN_US, 0},
    {"35074", EN_US, 0}, {"0", EN_US, 0}, {"", EN_US, 0},
    {"garbage", EN_US, 0}, {"1/10/1996garbage", EN_US, 0},
};

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE library = LoadLibrary("OLE2DISP.DLL");
    ParseDate parse;
    ChangeType change;
    AllocString allocate;
    FreeString release;
    HFILE log;
    WORD i;
    char line[160];
    (void) current;
    (void) previous;
    (void) cmd;
    (void) show;
    if (library < 32)
        return 2;
    parse = (ParseDate)GetProcAddress(library, MAKEINTRESOURCE(80));
    change = (ChangeType)GetProcAddress(library, MAKEINTRESOURCE(108));
    allocate = (AllocString)GetProcAddress(library, MAKEINTRESOURCE(2));
    release = (FreeString)GetProcAddress(library, MAKEINTRESOURCE(6));
    if (!parse || !change || !allocate || !release || sizeof(Variant16) != 16)
        return 3;
    log = _lcreat("C:\\AFLLDATE.TXT", 0);
    if (log == HFILE_ERROR)
        return 4;
    for (i = 0; i < sizeof(tests) / sizeof(tests[0]); ++i) {
        const struct DateCase *test = tests + i;
        DateBits value;
        DWORD status;
        int chars;
        value.words[0] = 0x11111111UL;
        value.words[1] = 0x22222222UL;
        status = parse(test->input, test->locale, test->flags, &value);
        chars = wsprintf(line, "date %02u %04lX %08lX %08lX %08lX%08lX <%s>\r\n",
                        i, test->locale, test->flags, status, value.words[1],
                        value.words[0], test->input);
        _lwrite(log, line, chars);
        if (test->flags == 0) {
            Variant16 source, destination;
            _fmemset(&source, 0, sizeof(source));
            _fmemset(&destination, 0, sizeof(destination));
            source.type = VT_BSTR;
            source.value.string = allocate(test->input);
            status = change(&destination, &source, test->locale, 0, VT_DATE);
            value = destination.value.date;
            chars = wsprintf(line, "var  %02u %04X %08lX %08lX%08lX\r\n",
                            i, destination.type, status, value.words[1], value.words[0]);
            _lwrite(log, line, chars);
            release(source.value.string);
        }
    }
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    FreeLibrary(library);
    return 0;
}
