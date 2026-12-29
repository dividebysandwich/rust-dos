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
#define VARIANT_NO_OVERRIDE 0x0004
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
                                    WORD, WORD);
typedef long (FAR PASCAL *ChangeTypeEx)(Variant16 FAR *, Variant16 FAR *,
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
    {"1/10/1996", EN_GB, NO_OVERRIDE},
    {"1/10/1996", EN_AU, NO_OVERRIDE},
    {"1/10/1996", 0x0400, NO_OVERRIDE},
    {"1/10/1996", 0x1234, NO_OVERRIDE},
    {"10 janv. 1996", 0x040C, 0}, {"10 janvier 1996", 0x040C, 0},
    {"1/10/29", JA_JP, 0}, {"13/2/10", EN_US, 0},
    {"January 10 1996 8:30 PM", EN_AU, 0},
    {"10 Jan. 1996 8:30 PM", EN_AU, 0},
    {"1/10/1996", 0x0000, 0}, {"1/10/1996", 0x0800, 0},
    {"1/10/1996", 0x0009, 0}, {"1/10/1996", 0x0040, 0},
    {"10 f\xE9vrier 1996", 0x040C, 0},
    {"10 f\xE9vrier 1996", EN_US, 0},
    {"10/01/1996 8.30", 0x0410, 0},
    {"PM 8:30", EN_US, 0}, {"8:30PM", EN_US, 0},
    {"1//10/1996", EN_US, 0}, {"1/10", EN_US, 0},
    {"January 1996", EN_US, 0}, {"1/10/1996/", EN_US, 0},
    {"Monday, January 8, 1996", EN_US, 0},
    {"8:30:25.123", EN_US, 0}, {"12:34:56 1/10/1996", EN_US, 0},
    {"January 10 1996", 0x040C, 0},
    {"1/1996", EN_US, 0}, {"1996/01", EN_US, 0},
    {"1996 January", EN_US, 0}, {"January 10", EN_US, 0},
    {"10 January", EN_US, 0}, {"1 10", EN_US, 0},
    {"13/2", EN_US, 0}, {"31/1", EN_US, 0},
    {"10/13", EN_GB, 0}, {"10/1", JA_JP, 0},
    {"1/40", EN_US, 0}, {"40/1", EN_US, 0},
    {"1 / 10 /1996", EN_US, 0}, {"1/ 10/ 1996", EN_US, 0},
    {"1/10/1996,", EN_US, 0}, {"1..10.1996", EN_US, 0},
    {"2/30", EN_US, 0}, {"13/2/31", EN_US, 0},
    {"31/1/13", EN_GB, 0}, {"2/31/1", JA_JP, 0},
};

static void log_variant(HFILE log, LPCSTR kind, WORD index, DWORD status,
                        const Variant16 *variant)
{
    char line[80];
    int chars = wsprintf(line, "%s %02u %04X %08lX %08lX%08lX\r\n", kind,
                        index, variant->type, status,
                        variant->value.date.words[1],
                        variant->value.date.words[0]);
    _lwrite(log, line, chars);
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE library = LoadLibrary("OLE2DISP.DLL");
    ParseDate parse;
    ChangeType change;
    ChangeTypeEx change_ex;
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
    change = (ChangeType)GetProcAddress(library, MAKEINTRESOURCE(12));
    change_ex = (ChangeTypeEx)GetProcAddress(library, MAKEINTRESOURCE(108));
    allocate = (AllocString)GetProcAddress(library, MAKEINTRESOURCE(2));
    release = (FreeString)GetProcAddress(library, MAKEINTRESOURCE(6));
    if (!parse || !change || !change_ex || !allocate || !release
            || sizeof(Variant16) != 16)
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
        if (test->flags == 0 || test->flags == NO_OVERRIDE) {
            Variant16 source, destination;
            WORD flags = test->flags == NO_OVERRIDE ? VARIANT_NO_OVERRIDE : 0;
            _fmemset(&source, 0, sizeof(source));
            _fmemset(&destination, 0, sizeof(destination));
            source.type = VT_BSTR;
            source.value.string = allocate(test->input);
            status = change_ex(&destination, &source, test->locale, flags,
                               VT_DATE);
            log_variant(log, flags ? "noovr" : "var", i, status, &destination);
            if (test->locale == EN_US && test->flags == 0) {
                _fmemset(&destination, 0, sizeof(destination));
                status = change(&destination, &source, 0, VT_DATE);
                log_variant(log, "default", i, status, &destination);
            }
            release(source.value.string);
        }
    }
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    FreeLibrary(library);
    return 0;
}
