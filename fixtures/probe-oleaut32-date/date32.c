/* VarDateFromStr and VariantChangeTypeEx to VT_DATE of the 32-bit
 * OLEAUT32.DLL, for the texts of tests/win16/data/ole-date/date16.c, which
 * asks the 16-bit OLE2DISP.DLL. Writes C:\DATE32\DATE32.TXT, in its form.
 * build.sh builds it. */
#include <windows.h>
#include <oleauto.h>
#include <stdio.h>
#include <stdlib.h>

#define EN_US 0x0409UL
#define EN_GB 0x0809UL
#define EN_AU 0x0C09UL
#define DE_DE 0x0407UL
#define JA_JP 0x0411UL
#define TIME_ONLY 1UL
#define DATE_ONLY 2UL
#define NO_OVERRIDE 0x80000000UL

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

/* Of each ANSI code page of Windows 98, some of its locales. */
static const DWORD locales[] = {
    0x0409, 0x0809, 0x0407, 0x040C, 0x0410, 0x0C0A, 0x041D, 0x0413, 0x0816,
    0x0405, 0x040E, 0x0415, 0x0419, 0x0422, 0x0408, 0x041F, 0x040D, 0x0401,
    0x0429, 0x0425, 0x0426, 0x042A, 0x041E, 0x0411, 0x0804, 0x1004, 0x0412,
    0x0404, 0x0C04, 0x0439, 0x1234,
};

int WINAPI WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    FILE *out = fopen("C:\\DATE32\\DATE32.TXT", "wb");
    unsigned i;

    if (!out)
        return 1;
    for (i = 0; i < sizeof tests / sizeof *tests; i++) {
        const struct DateCase *t = &tests[i];
        WCHAR text[80];
        union { DATE date; DWORD words[2]; } d = {.words = {0x11111111, 0x22222222}};
        VARIANT from, to;
        HRESULT hr;

        MultiByteToWideChar(1252, 0, t->input, -1, text, 80);
        hr = VarDateFromStr(text, t->locale, t->flags, &d.date);
        fprintf(out, "date %02u %04lX %08lX %08lX %08lX%08lX <%s>\n", i, t->locale,
                t->flags, (DWORD)hr, d.words[1], d.words[0], t->input);
        if (t->flags)
            continue;
        VariantInit(&from);
        VariantInit(&to);
        V_VT(&from) = VT_BSTR;
        V_BSTR(&from) = SysAllocString(text);
        hr = VariantChangeTypeEx(&to, &from, t->locale, 0, VT_DATE);
        d.date = 0;
        if (V_VT(&to) == VT_DATE)
            d.date = V_DATE(&to);
        fprintf(out, "var %02u %04X %08lX %08lX%08lX\n", i, V_VT(&to), (DWORD)hr,
                d.words[1], d.words[0]);
        VariantClear(&from);
        VariantClear(&to);
    }
    /* Which locales it takes, with what the system says of them. */
    for (i = 0; i < sizeof locales / sizeof *locales; i++) {
        DATE date = 0;
        char page[8] = "none";
        HRESULT hr = VarDateFromStr(L"5/6/1996", locales[i], 0, &date);

        GetLocaleInfoA(locales[i], LOCALE_IDEFAULTANSICODEPAGE, page, sizeof page);
        fprintf(out, "locale %04lX %08lX %ld page %s %s, installed %d\n", locales[i],
                (DWORD)hr, (long)date, page,
                IsValidCodePage(atoi(page)) ? "there" : "missing",
                (int)IsValidLocale(locales[i], LCID_INSTALLED));
    }
    {
        DATE date = 0;
        fprintf(out, "no text %08lX\n", (DWORD)VarDateFromStr(NULL, EN_US, 0, &date));
    }
    /* A date's text in a locale, and formatting a text as a date. */
    for (i = 0; i < 5; i++) {
        static const LCID in[] = {EN_US, EN_GB, DE_DE, 0x0400, 0x1234};
        VARIANT from, to;
        char text[80] = "";
        HRESULT hr;

        VariantInit(&from);
        VariantInit(&to);
        V_VT(&from) = VT_DATE;
        V_DATE(&from) = 35074.854456018518;
        hr = VariantChangeTypeEx(&to, &from, in[i], 0, VT_BSTR);
        if (V_VT(&to) == VT_BSTR)
            WideCharToMultiByte(1252, 0, V_BSTR(&to), -1, text, 80, NULL, NULL);
        fprintf(out, "text %04lX %08lX \"%s\"\n", in[i], (DWORD)hr, text);
        VariantClear(&to);
    }
    {
        static const WCHAR *in[] = {L"1/10/1996", L"13/2/30", L"35074", L"0", L"8:30 PM", L"x"};
        typedef HRESULT(WINAPI *Format)(VARIANT *, LPCWSTR, int, int, ULONG, BSTR *);
        Format format = (Format)GetProcAddress(GetModuleHandleA("OLEAUT32.DLL"), "VarFormat");

        for (i = 0; format && i < sizeof in / sizeof *in; i++) {
            static WCHAR iso[] = L"yyyy-mm-dd hh:nn";
            VARIANT from;
            BSTR to = NULL;
            char text[80] = "";
            HRESULT hr;

            VariantInit(&from);
            V_VT(&from) = VT_BSTR;
            V_BSTR(&from) = SysAllocString(in[i]);
            hr = format(&from, iso, 0, 0, 0, &to);
            if (hr == S_OK && to)
                WideCharToMultiByte(1252, 0, to, -1, text, 80, NULL, NULL);
            fprintf(out, "format %ls %08lX \"%s\"\n", in[i], (DWORD)hr, text);
            VariantClear(&from);
        }
        if (!format)
            fprintf(out, "no VarFormat\n");
    }
    /* Numbers with a point or a comma, which could be dates. */
    {
        static const struct { LPWSTR text; LCID lcid; } in[] = {
            {L"1.5", EN_US}, {L"13.50", EN_US}, {L"1,234", EN_US}, {L"1.5", DE_DE},
            {L"1,5", DE_DE}, {L"10.01.1996", EN_US}, {L"12.25.2010", EN_US},
            {L"10.01", EN_US}, {L"10.01", DE_DE}, {L"10,1", EN_US}, {L"1.5.", EN_US},
            {L"-1.5", EN_US}, {L"1.5E3", EN_US}, {L"$1.50", EN_US}, {L"1/5", DE_DE},
            {L"1-5", EN_US}, {L"Jan 5", EN_US}, {L"1.1996", EN_US}, {L"10.01.96", EN_GB},
            {L"1.5 PM", EN_US}, {L"8.30PM", EN_US}, {L"1/10/1996 8.30", EN_US},
            {L"5/6/1996", 0x1009}, {L"5/6/1996", 0x080A}, {L"5/6/1996", 0x0C0C},
            {L"96-01-10", 0x0C0C}, {L"5/6/07", 0x0C0C}, {L"5/6/1996", 0x7C09},
        };
        for (i = 0; i < sizeof in / sizeof *in; i++) {
            VARIANT from, to;
            DATE date = 0;
            HRESULT hr = VarDateFromStr(in[i].text, in[i].lcid, 0, &date);

            VariantInit(&from);
            VariantInit(&to);
            V_VT(&from) = VT_BSTR;
            V_BSTR(&from) = SysAllocString(in[i].text);
            fprintf(out, "number %ls %04lX %08lX %.4f", in[i].text, in[i].lcid, (DWORD)hr, date);
            hr = VariantChangeTypeEx(&to, &from, in[i].lcid, 0, VT_DATE);
            fprintf(out, ", variant %08lX %.4f\n", (DWORD)hr,
                    V_VT(&to) == VT_DATE ? V_DATE(&to) : 0.0);
            VariantClear(&from);
        }
    }
    /* Dates to texts: the locales that share a language, and none. */
    {
        static const LCID in[] = {EN_US, EN_GB, DE_DE, EN_AU, 0x0C0A, 0x040A, 0x1009, 0x080A,
                                  0x7C09, 0x040C, 0x0C0C, 0x0411, 0x1234, 0x0000, 0x0800};
        static const DATE dates[] = {35074.854456018518, 40000.0, 0.25};
        unsigned d;

        for (i = 0; i < sizeof in / sizeof *in; i++) {
            for (d = 0; d < 3; d++) {
                VARIANT from, to;
                BSTR bstr = NULL;
                char a[80] = "", b[80] = "";
                HRESULT hr, hr2;

                VariantInit(&from);
                VariantInit(&to);
                V_VT(&from) = VT_DATE;
                V_DATE(&from) = dates[d];
                hr = VariantChangeTypeEx(&to, &from, in[i], 0, VT_BSTR);
                if (V_VT(&to) == VT_BSTR)
                    WideCharToMultiByte(1252, 0, V_BSTR(&to), -1, a, 80, NULL, NULL);
                hr2 = VarBstrFromDate(dates[d], in[i], 0, &bstr);
                if (bstr)
                    WideCharToMultiByte(1252, 0, bstr, -1, b, 80, NULL, NULL);
                fprintf(out, "written %04lX %.2f variant %08lX \"%s\", bstr %08lX \"%s\"\n",
                        in[i], dates[d], (DWORD)hr, a, (DWORD)hr2, b);
            }
            {
                char f[80] = "none";
                GetLocaleInfoA(in[i], LOCALE_SSHORTDATE, f, sizeof f);
                fprintf(out, "short date %04lX %s\n", in[i], f);
            }
        }
    }
    /* Texts that aren't plain, and errors that meet. */
    {
        VARIANT from, to;
        DATE date = 1.0;
        HRESULT hr;

        VariantInit(&from);
        VariantInit(&to);
        V_VT(&from) = VT_BSTR;
        V_BSTR(&from) = SysAllocStringLen(L"1/10/1996\0", 10);
        hr = VariantChangeTypeEx(&to, &from, EN_US, 0, VT_DATE);
        fprintf(out, "zero at the end %08lX %d\n", (DWORD)hr, V_VT(&to));
        VariantClear(&from);
        V_VT(&from) = VT_BSTR;
        V_BSTR(&from) = SysAllocStringLen(L"1/10/1996\0x", 11);
        hr = VariantChangeTypeEx(&to, &from, EN_US, 0, VT_DATE);
        fprintf(out, "zero in it %08lX %d\n", (DWORD)hr, V_VT(&to));
        VariantClear(&from);
        VariantInit(&to);
        V_VT(&from) = VT_BSTR;
        V_BSTR(&from) = NULL;
        hr = VariantChangeTypeEx(&to, &from, EN_US, 0, VT_DATE);
        fprintf(out, "a VARIANT without a text %08lX %d\n", (DWORD)hr, V_VT(&to));
        hr = VarDateFromStr(L"x", 0x1234, 0, &date);
        fprintf(out, "no locale and no date %08lX\n", (DWORD)hr);
        hr = VarDateFromStr(L"", 0x1234, 0, &date);
        fprintf(out, "no locale and an empty text %08lX\n", (DWORD)hr);
    }
    /* VarFormat of a number that could be a date. */
    {
        typedef HRESULT(WINAPI *Format)(VARIANT *, LPCWSTR, int, int, ULONG, BSTR *);
        Format format = (Format)GetProcAddress(GetModuleHandleA("OLEAUT32.DLL"), "VarFormat");
        static const WCHAR *in[] = {L"1.5", L"13.50", L"1,234", L"10.01.1996", L"1/5"};

        for (i = 0; format && i < sizeof in / sizeof *in; i++) {
            static WCHAR iso[] = L"yyyy-mm-dd hh:nn";
            VARIANT from;
            BSTR to = NULL;
            char text[80] = "";
            HRESULT hr;

            VariantInit(&from);
            V_VT(&from) = VT_BSTR;
            V_BSTR(&from) = SysAllocString(in[i]);
            hr = format(&from, iso, 0, 0, 0, &to);
            if (hr == S_OK && to)
                WideCharToMultiByte(1252, 0, to, -1, text, 80, NULL, NULL);
            fprintf(out, "format %ls %08lX \"%s\"\n", in[i], (DWORD)hr, text);
            VariantClear(&from);
        }
    }
    /* A format in German: does it read the text in German too? */
    {
        typedef HRESULT(WINAPI *Tokenize)(LPOLESTR, LPBYTE, int, int, int, LCID, int *);
        typedef HRESULT(WINAPI *FromTokens)(LPVARIANT, LPOLESTR, LPBYTE, ULONG, BSTR *, LCID);
        HMODULE dll = GetModuleHandleA("OLEAUT32.DLL");
        Tokenize tokenize = (Tokenize)GetProcAddress(dll, "VarTokenizeFormatString");
        FromTokens format = (FromTokens)GetProcAddress(dll, "VarFormatFromTokens");
        static const LCID in[] = {EN_US, EN_GB, DE_DE};
        static const WCHAR *texts[] = {L"10.01.1996", L"1/10/1996"};
        unsigned t;

        for (i = 0; tokenize && format && i < 3; i++) {
            for (t = 0; t < 2; t++) {
                static WCHAR iso[] = L"yyyy-mm-dd";
                BYTE tokens[256];
                VARIANT from;
                BSTR to = NULL;
                char text[80] = "";
                HRESULT hr = tokenize(iso, tokens, sizeof tokens, 0, 0, in[i], NULL);

                VariantInit(&from);
                V_VT(&from) = VT_BSTR;
                V_BSTR(&from) = SysAllocString(texts[t]);
                if (hr == S_OK)
                    hr = format(&from, iso, tokens, 0, &to, in[i]);
                if (hr == S_OK && to)
                    WideCharToMultiByte(1252, 0, to, -1, text, 80, NULL, NULL);
                fprintf(out, "tokens %04lX %ls %08lX \"%s\"\n", in[i], texts[t], (DWORD)hr, text);
                VariantClear(&from);
            }
        }
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
