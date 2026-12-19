#define WIN32_LEAN_AND_MEAN
#include <windows.h>

typedef char *(__cdecl *setlocale_fn)(int, const char *);
typedef int (__cdecl *isleadbyte_fn)(int);
typedef int (__cdecl *isctype_fn)(int, int);
typedef int *(__cdecl *p_mb_cur_max_fn)(void);
typedef int (__cdecl *setmbcp_fn)(int);
typedef int (__cdecl *getmbcp_fn)(void);
typedef int (__cdecl *wsprintf_fn)(char *, const char *, ...);

static HANDLE log_file = INVALID_HANDLE_VALUE;
static wsprintf_fn pwsprintf = NULL;

static void log_line(const char *s) {
    DWORD w = 0;
    DWORD n = 0;
    while (s[n]) n++;
    WriteFile(log_file, s, n, &w, NULL);
    WriteFile(log_file, "\r\n", 2, &w, NULL);
}

static void dump_case(
    const char *label,
    setlocale_fn p_setlocale,
    int cat,
    const char *loc_arg,
    isleadbyte_fn p_isleadbyte,
    isctype_fn p_isctype,
    unsigned short **pp_pctype,
    unsigned short *p_ctype,
    int *p_mb_cur_max,
    getmbcp_fn p_getmbcp
) {
    static const int vals[] = {
        0x00, 'A', 0x80, 0x81, 0x9F, 0xA0, 0xDF, 0xE0,
        0xFC, 0xFD, 0xFF, -1, -127, 0x181, 0x141, -191
    };
    char buf[256];
    const char *ret = NULL;
    int i;
    if (loc_arg) {
        ret = p_setlocale(cat, loc_arg);
        pwsprintf(buf, "[%s] setlocale(%d, \"%s\") = %s", label, cat, loc_arg, ret ? ret : "(null)");
    } else {
        ret = p_setlocale(cat, NULL);
        pwsprintf(buf, "[%s] setlocale(%d, NULL) = %s", label, cat, ret ? ret : "(null)");
    }
    log_line(buf);
    pwsprintf(buf, "  mb_cur_max=%d _getmbcp=%d _pctype=%08lX *_pctype=%08lX _ctype=%08lX",
        p_mb_cur_max ? *p_mb_cur_max : -99,
        p_getmbcp ? p_getmbcp() : -99,
        (unsigned long)pp_pctype,
        (unsigned long)(pp_pctype ? *pp_pctype : NULL),
        (unsigned long)p_ctype);
    log_line(buf);
    for (i = 0; i < (int)(sizeof(vals) / sizeof(vals[0])); i++) {
        int v = vals[i];
        int il = p_isleadbyte ? p_isleadbyte(v) : -99;
        int ic = p_isctype ? p_isctype(v, 0x8000) : -99;
        if (v >= -1 && v <= 255) {
            int pt = (pp_pctype && *pp_pctype) ? (int)((*pp_pctype)[v] & 0x8000) : -99;
            int ct = p_ctype ? (int)(p_ctype[v + 1] & 0x8000) : -99;
            pwsprintf(buf, "  c=%d (0x%X): isleadbyte=0x%X _isctype=0x%X pctype=0x%X ctype=0x%X",
                v, v, il, ic, pt, ct);
        } else {
            pwsprintf(buf, "  c=%d (0x%X): isleadbyte=0x%X _isctype=0x%X pctype=n/a ctype=n/a",
                v, v, il, ic);
        }
        log_line(buf);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HMODULE msvcrt;
    HMODULE user32;
    setlocale_fn p_setlocale;
    isleadbyte_fn p_isleadbyte;
    isctype_fn p_isctype;
    p_mb_cur_max_fn p_p_mb_cur_max;
    int *p_mb_cur_max;
    unsigned short **pp_pctype;
    unsigned short *p_ctype;
    setmbcp_fn p_setmbcp;
    getmbcp_fn p_getmbcp;
    char buf[256];
    (void)inst; (void)prev; (void)cmd; (void)show;

    user32 = LoadLibraryA("USER32.DLL");
    pwsprintf = (wsprintf_fn)GetProcAddress(user32, "wsprintfA");

    CreateDirectoryA("C:\\PROBEL", NULL);
    log_file = CreateFileA(
        "C:\\PROBEL\\OUT.TXT",
        GENERIC_WRITE,
        FILE_SHARE_READ,
        NULL,
        CREATE_ALWAYS,
        FILE_ATTRIBUTE_NORMAL,
        NULL
    );
    if (log_file == INVALID_HANDLE_VALUE) {
        return 1;
    }

    msvcrt = LoadLibraryA("MSVCRT.DLL");
    if (!msvcrt) {
        log_line("no MSVCRT.DLL");
        log_line("done");
        CloseHandle(log_file);
        return 1;
    }

    p_setlocale = (setlocale_fn)GetProcAddress(msvcrt, "setlocale");
    p_isleadbyte = (isleadbyte_fn)GetProcAddress(msvcrt, "isleadbyte");
    p_isctype = (isctype_fn)GetProcAddress(msvcrt, "_isctype");
    p_p_mb_cur_max = (p_mb_cur_max_fn)GetProcAddress(msvcrt, "__p___mb_cur_max");
    p_mb_cur_max = p_p_mb_cur_max ? p_p_mb_cur_max() : (int *)GetProcAddress(msvcrt, "__mb_cur_max");
    pp_pctype = (unsigned short **)GetProcAddress(msvcrt, "_pctype");
    p_ctype = (unsigned short *)GetProcAddress(msvcrt, "_ctype");
    p_setmbcp = (setmbcp_fn)GetProcAddress(msvcrt, "_setmbcp");
    p_getmbcp = (getmbcp_fn)GetProcAddress(msvcrt, "_getmbcp");

    pwsprintf(buf, "acp=%u", (unsigned)GetACP());
    log_line(buf);

    /* LC_ALL=0, LC_CTYPE=2, LC_NUMERIC=4 */
    dump_case("default", p_setlocale, 0, NULL, p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    dump_case("native_all", p_setlocale, 0, "", p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    dump_case("back_c", p_setlocale, 0, "C", p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    dump_case("ctype_932", p_setlocale, 2, ".932", p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    dump_case("numeric_c", p_setlocale, 4, "C", p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    dump_case("ctype_c", p_setlocale, 2, "C", p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);

    if (p_setmbcp) {
        int r = p_setmbcp(932);
        pwsprintf(buf, "[setmbcp932] _setmbcp(932) = %d", r);
        log_line(buf);
        dump_case("after_setmbcp932", p_setlocale, 0, NULL, p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);

        r = p_setmbcp(1252);
        pwsprintf(buf, "[setmbcp1252] _setmbcp(1252) = %d", r);
        log_line(buf);
        dump_case("after_setmbcp1252", p_setlocale, 0, NULL, p_isleadbyte, p_isctype, pp_pctype, p_ctype, p_mb_cur_max, p_getmbcp);
    }

    log_line("done");
    CloseHandle(log_file);
    return 0;
}
