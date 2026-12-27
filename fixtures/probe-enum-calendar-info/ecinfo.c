/*
 * Probe of KERNEL32.EnumCalendarInfoA on Windows 98 SE (#4391).
 * Built without the C runtime (see build.cmd).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static char g_buf[4096];
static int g_count;
static int g_stop_at;

static void write_str(const char *s) {
    DWORD n = 0, written = 0;
    while (s[n]) n++;
    WriteFile(g_log, s, n, &written, NULL);
}

static void write_fmt(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(g_buf, fmt, ap);
    va_end(ap);
    write_str(g_buf);
}

static BOOL CALLBACK enum_cb(LPSTR s) {
    g_count++;
    if (g_count > 1) write_str("|");
    write_str("\"");
    write_str(s ? s : "<NULL>");
    write_str("\"");
    if (g_stop_at > 0 && g_count >= g_stop_at) return FALSE;
    return TRUE;
}

static void probe_one(const char *label, CALINFO_ENUMPROCA cb, LCID lcid, CALID cal, CALTYPE ct, int stop_at) {
    BOOL ret;
    DWORD err;
    g_count = 0;
    g_stop_at = stop_at;
    write_fmt("%s: [", label);
    SetLastError(0);
    ret = EnumCalendarInfoA(cb, lcid, cal, ct);
    err = GetLastError();
    write_fmt("] ret=%d err=%u count=%d\r\n", ret, err, g_count);
}

void __stdcall start(void) {
    DWORD ver = GetVersion();
    unsigned int ct;
    char name[64];

    CreateDirectoryA("C:\\ECINFO", NULL);
    g_log = CreateFileA("C:\\ECINFO\\ECINFO.TXT", GENERIC_WRITE, 0, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (g_log == INVALID_HANDLE_VALUE) ExitProcess(1);

    write_fmt("version=%08X\r\n", ver);

    /* All CALTYPEs 0x01..0x31 with en-US + ENUM_ALL_CALENDARS */
    for (ct = 0x01; ct <= 0x31; ct++) {
        wsprintfA(name, "us_all_0x%02X", ct);
        probe_one(name, enum_cb, 0x0409, ENUM_ALL_CALENDARS, ct, 0);
    }

    /* Specific calendar IDs */
    probe_one("us_cal1_0x01", enum_cb, 0x0409, 1, 0x01, 0);
    probe_one("us_cal2_0x01", enum_cb, 0x0409, 2, 0x01, 0);
    probe_one("us_cal0_0x01", enum_cb, 0x0409, 0, 0x01, 0);
    probe_one("us_cal99_0x01", enum_cb, 0x0409, 99, 0x01, 0);
    probe_one("userdef_all_0x15", enum_cb, LOCALE_USER_DEFAULT, ENUM_ALL_CALENDARS, 0x15, 0);

    /* German locale (0x0407) */
    probe_one("de_all_0x01", enum_cb, 0x0407, ENUM_ALL_CALENDARS, 0x01, 0);
    probe_one("de_all_0x02", enum_cb, 0x0407, ENUM_ALL_CALENDARS, 0x02, 0);
    probe_one("de_all_0x04", enum_cb, 0x0407, ENUM_ALL_CALENDARS, 0x04, 0);
    probe_one("de_all_0x2F", enum_cb, 0x0407, ENUM_ALL_CALENDARS, 0x2F, 0);
    probe_one("de_all_0x30", enum_cb, 0x0407, ENUM_ALL_CALENDARS, 0x30, 0);

    /* Flags */
    probe_one("flag_nouser_0x05", enum_cb, 0x0409, 1, 0x80000005, 0);
    probe_one("flag_cpacp_0x05", enum_cb, 0x0409, 1, 0x40000005, 0);
    probe_one("flag_retnum_0x01", enum_cb, 0x0409, 1, 0x20000001, 0);
    probe_one("flag_0x101", enum_cb, 0x0409, 1, 0x00000101, 0);

    /* Early stop */
    probe_one("early_stop_0x05", enum_cb, 0x0409, ENUM_ALL_CALENDARS, 0x05, 2);

    /* Error cases and precedence */
    probe_one("err_null_cb", NULL, 0x0409, 1, 0x15, 0);
    probe_one("err_null_cb_bad_ct", NULL, 0x0409, 1, 0x99, 0);
    probe_one("err_bad_lcid", enum_cb, 0xDEAD, 1, 0x15, 0);
    probe_one("err_bad_lcid_bad_ct", enum_cb, 0xDEAD, 1, 0x99, 0);
    probe_one("err_bad_cal_bad_ct", enum_cb, 0x0409, 99, 0x99, 0);
    probe_one("err_zero_ct", enum_cb, 0x0409, 1, 0x00, 0);

    write_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
