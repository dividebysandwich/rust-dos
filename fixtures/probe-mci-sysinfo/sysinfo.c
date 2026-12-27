/* SYSINFO: what Windows 98 SE's MCI_SYSINFO answers for
 * MCI_SYSINFO_INSTALLNAME and MCI_SYSINFO_NAME, given an open device's
 * ID, MCI_ALL_DEVICE_ID or an ID that isn't open, with a number of 0, 1
 * or 5 and a return buffer of 64 or 2 characters. F1 Racing Simulation
 * opens cdaudio, then asks MCI_SYSINFO_INSTALLNAME of that device's ID
 * and plays no CD music when the call fails.
 *
 * It opens cdaudio as the game does (MCI_OPEN_TYPE, MCI_OPEN_TYPE_ID,
 * MCI_OPEN_SHAREABLE, MCI_DEVTYPE_CD_AUDIO), and waveaudio and
 * sequencer by name, makes each call, and logs its return code, the
 * text, and the number field afterwards. Then the same through
 * mciSendStringA. The log is C:\SYSINFO\SYSINFO.TXT. */
#include <windows.h>
#include <mmsystem.h>
#include <stdarg.h>

static HANDLE out;

static void say(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    n = (DWORD)wvsprintfA(line, fmt, a);
    va_end(a);
    WriteFile(out, line, n, &n, 0);
}

static void sysinfo(const char *what, MCIDEVICEID id, DWORD flags, DWORD number,
                    DWORD size)
{
    char text[64];
    MCI_SYSINFO_PARMSA p;
    MCIERROR e;
    lstrcpyA(text, "(unchanged)");
    p.dwCallback = 0;
    p.lpstrReturn = text;
    p.dwRetSize = size;
    p.dwNumber = number;
    p.wDeviceType = 0;
    e = mciSendCommandA(id, MCI_SYSINFO, flags, (DWORD)(LPVOID)&p);
    say("%s id %lu flags %04lX number %lu size %lu: %lu text '%s' number "
        "after %lu\r\n",
        what, (unsigned long)id, flags, number, size, (unsigned long)e, text,
        p.dwNumber);
}

static void calls(const char *what, MCIDEVICEID id)
{
    sysinfo(what, id, MCI_SYSINFO_INSTALLNAME, 0, 64);
    sysinfo(what, id, MCI_SYSINFO_INSTALLNAME, 1, 64);
    sysinfo(what, id, MCI_SYSINFO_INSTALLNAME, 5, 64);
    sysinfo(what, id, MCI_SYSINFO_INSTALLNAME, 0, 2);
    sysinfo(what, id, MCI_SYSINFO_NAME, 0, 64);
    sysinfo(what, id, MCI_SYSINFO_NAME, 1, 64);
    sysinfo(what, id, MCI_SYSINFO_QUANTITY, 0, 64);
}

static void string(const char *command)
{
    char text[64];
    MCIERROR e;
    lstrcpyA(text, "(unchanged)");
    e = mciSendStringA(command, text, sizeof text, 0);
    say("string '%s': %lu text '%s'\r\n", command, (unsigned long)e, text);
}

static MCIDEVICEID open_name(const char *name)
{
    MCI_OPEN_PARMSA o;
    MCIERROR e;
    o.dwCallback = 0;
    o.wDeviceID = 0;
    o.lpstrDeviceType = name;
    o.lpstrElementName = 0;
    o.lpstrAlias = 0;
    e = mciSendCommandA(0, MCI_OPEN, MCI_OPEN_TYPE, (DWORD)(LPVOID)&o);
    say("open %s: %lu id %lu\r\n", name, (unsigned long)e,
        (unsigned long)o.wDeviceID);
    return e ? 0 : o.wDeviceID;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    MCI_OPEN_PARMSA o;
    MCIERROR e;
    MCIDEVICEID cd, wave, seq;
    (void)inst;
    (void)prev;
    (void)cmd;
    (void)show;
    out = CreateFileA("C:\\SYSINFO\\SYSINFO.TXT", GENERIC_WRITE, 0, 0,
                      CREATE_ALWAYS, 0, 0);
    say("version %08lX\r\n", GetVersion());

    o.dwCallback = 0;
    o.wDeviceID = 0;
    o.lpstrDeviceType = (LPCSTR)MCI_DEVTYPE_CD_AUDIO;
    o.lpstrElementName = 0;
    o.lpstrAlias = 0;
    e = mciSendCommandA(0, MCI_OPEN,
                        MCI_OPEN_TYPE | MCI_OPEN_TYPE_ID | MCI_OPEN_SHAREABLE,
                        (DWORD)(LPVOID)&o);
    cd = e ? 0 : o.wDeviceID;
    say("open cdaudio by type ID: %lu id %lu\r\n", (unsigned long)e,
        (unsigned long)cd);
    wave = open_name("waveaudio");
    seq = open_name("sequencer");

    if (cd)
        calls("cdaudio", cd);
    if (wave)
        calls("waveaudio", wave);
    if (seq)
        calls("sequencer", seq);
    calls("all", MCI_ALL_DEVICE_ID);
    calls("not open", 77);

    string("sysinfo cdaudio installname");
    string("sysinfo waveaudio installname");
    string("sysinfo cdaudio name 1");
    string("sysinfo all installname");
    string("sysinfo cdaudio quantity");

    if (cd)
        mciSendCommandA(cd, MCI_CLOSE, 0, 0);
    if (wave)
        mciSendCommandA(wave, MCI_CLOSE, 0, 0);
    if (seq)
        mciSendCommandA(seq, MCI_CLOSE, 0, 0);
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
