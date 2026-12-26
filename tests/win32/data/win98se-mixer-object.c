/* MIXHND: what Windows 98 SE's mixer functions do with the object type
 * in their flags when the object isn't of that type, for #2808
 * (src/win32/winmm/mixer.rs, whose test reads the log).
 *
 * Hardcore 4x4 calls mixerOpen(&h, 0, 0, 0, MIXER_OBJECTF_HMIXER), with
 * 0 as the "handle", then mixerGetLineInfoA(h, ..., 3), which names h as
 * a mixer id (MIXER_OBJECTF_MIXER is 0), mixerGetLineControlsA(h, ...,
 * 2) the same way, and mixerSetControlDetails(h, ..., HMIXER). This
 * program makes those calls, and the same calls with other ids, handles
 * and object types around them, and logs each result.
 *
 * The program that ran has the XXH3-128 1ec05b5cfefe1cb27d834a5783ed0772.
 * The log the test reads (win98se-mixer-object.txt) is from one run on
 * Windows 98 SE (4.10.2222 A), booted in rust-dos at d5467d42 with
 * sbtype=sb16 at 220h, IRQ 7, DMA 1 and 5. Its mixer is Creative's
 * "SB16 Mixer [220]", as in win98se-sb16-mixer.txt.
 * win98se-mixer-object-86box.txt is from one run on Windows 98 SE in
 * 86Box 6.0 (a Pentium II at 350 MHz, a Sound Blaster 16 PnP, the same
 * driver name), on an image used for other programs before. The two
 * logs differ only in the handles' values. Each run was started from
 * Start > Run, and the logs are committed with LF line ends. This
 * comment was changed after the runs; the code wasn't.
 *
 * The log is this program's own path with its last three letters
 * changed to TXT. A run adds its lines to the end, and flushes each one,
 * so the last line says how far it got. The program changes no setting:
 * each mixerSetControlDetails call writes back the value read before
 * it. Case C8's mixer stays open until the program ends.
 *
 * Built with Open Watcom 2.0 beta (2026-10-01):
 *   wcl386 -q -bt=nt -l=nt_win -fe=MIXHND.EXE win98se-mixer-object.c
 *       winmm.lib
 */
#include <stdarg.h>
#include <windows.h>
#include <mmsystem.h>

static HANDLE log_file = INVALID_HANDLE_VALUE;
static char line[1024];

/* Writes `line` and a line end to the log, and flushes it. */
static void put(void)
{
    DWORD written;

    lstrcatA(line, "\r\n");
    WriteFile(log_file, line, lstrlenA(line), &written, NULL);
    FlushFileBuffers(log_file);
}

/* Formats a whole line and writes it. */
static void say(const char *format, ...)
{
    va_list args;

    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    put();
}

/* Opens the log beside the program. */
static int open_log(void)
{
    char path[MAX_PATH];
    DWORD n = GetModuleFileNameA(NULL, path, MAX_PATH);

    if (n < 4 || n >= MAX_PATH)
        return 0;
    lstrcpyA(path + n - 3, "TXT");
    log_file = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        return 0;
    SetFilePointer(log_file, 0, NULL, FILE_END);
    return 1;
}

/* mixerOpen with the handle preset to a mark, so the log shows whether
 * a failed call writes it. */
static HMIXER try_open(const char *name, UINT id, DWORD flags)
{
    HMIXER h = (HMIXER)0xDEADBEEF;
    MMRESULT r = mixerOpen(&h, id, 0, 0, flags);

    say("open %s: id %08lX flags %08lX: result %u handle %08lX", name,
        (DWORD)id, flags, r, (DWORD)h);
    return r == MMSYSERR_NOERROR ? h : 0;
}

/* mixerGetLineInfoA for the CD audio source, by component type. */
static DWORD cd_line(const char *name, DWORD object, DWORD flags)
{
    MIXERLINEA l;
    MMRESULT r;

    ZeroMemory(&l, sizeof l);
    l.cbStruct = sizeof l;
    l.dwComponentType = MIXERLINE_COMPONENTTYPE_SRC_COMPACTDISC;
    r = mixerGetLineInfoA((HMIXEROBJ)object, &l, flags);
    say("lineinfo %s: object %08lX flags %08lX: result %u id %08lX "
        "component %lX name \"%s\"", name, object, flags, r, l.dwLineID,
        l.dwComponentType, l.szName);
    return r == MMSYSERR_NOERROR ? l.dwLineID : 0xFFFFFFFF;
}

/* mixerGetLineControlsA for a line's volume, by type. */
static DWORD volume_of(const char *name, DWORD object, DWORD line_id,
                       DWORD flags)
{
    MIXERLINECONTROLSA lc;
    MIXERCONTROLA c;
    MMRESULT r;

    ZeroMemory(&lc, sizeof lc);
    ZeroMemory(&c, sizeof c);
    lc.cbStruct = sizeof lc;
    lc.dwLineID = line_id;
    lc.dwControlType = MIXERCONTROL_CONTROLTYPE_VOLUME;
    lc.cControls = 1;
    lc.cbmxctrl = sizeof c;
    lc.pamxctrl = &c;
    r = mixerGetLineControlsA((HMIXEROBJ)object, &lc, flags);
    say("controls %s: object %08lX line %08lX flags %08lX: result %u "
        "control %08lX type %08lX name \"%s\"", name, object, line_id,
        flags, r, c.dwControlID, c.dwControlType, c.szName);
    return r == MMSYSERR_NOERROR ? c.dwControlID : 0xFFFFFFFF;
}

/* mixerGetControlDetailsA of one channel, as the game asks for it, and
 * mixerSetControlDetails with the value read, if the read worked. */
static void details(const char *name, DWORD object, DWORD control,
                    DWORD flags, int set)
{
    MIXERCONTROLDETAILS d;
    DWORD value = 0xDEADBEEF;
    MMRESULT r;

    ZeroMemory(&d, sizeof d);
    d.cbStruct = sizeof d;
    d.dwControlID = control;
    d.cChannels = 1;
    d.cbDetails = sizeof value;
    d.paDetails = &value;
    r = mixerGetControlDetailsA((HMIXEROBJ)object, &d, flags);
    say("get %s: object %08lX control %08lX flags %08lX: result %u "
        "value %08lX", name, object, control, flags, r, value);
    if (!set || r != MMSYSERR_NOERROR)
        return;
    r = mixerSetControlDetails((HMIXEROBJ)object, &d, flags);
    say("set %s: object %08lX control %08lX flags %08lX: result %u", name,
        object, control, flags, r);
}

/* mixerGetID and mixerGetDevCapsA of an object. */
static void ids(const char *name, DWORD object, DWORD flags)
{
    UINT id = 0xDEADBEEF;
    MIXERCAPSA caps;
    MMRESULT r = mixerGetID((HMIXEROBJ)object, &id, flags);

    say("getid %s: object %08lX flags %08lX: result %u id %08lX", name,
        object, flags, r, (DWORD)id);
    ZeroMemory(&caps, sizeof caps);
    r = mixerGetDevCapsA((UINT)object, &caps, sizeof caps);
    say("caps %s: id %08lX: result %u name \"%s\"", name, object, r,
        caps.szPname);
}

/* The game's calls, in its order, on what mixerOpen gave it. */
static void game_calls(const char *name, HMIXER h)
{
    DWORD l, c;

    l = cd_line(name, (DWORD)h, MIXER_GETLINEINFOF_COMPONENTTYPE);
    if (l == 0xFFFFFFFF)
        return;
    c = volume_of(name, (DWORD)h, l, MIXER_GETLINECONTROLSF_ONEBYTYPE);
    if (c == 0xFFFFFFFF)
        return;
    details(name, (DWORD)h, c,
            MIXER_GETCONTROLDETAILSF_VALUE | MIXER_OBJECTF_HMIXER, 1);
}

static void probe(void)
{
    MIXERCAPSA caps;
    HMIXER game, plain, other;
    DWORD l, c;
    MMRESULT r;

    say("mixerGetNumDevs %u", mixerGetNumDevs());
    ZeroMemory(&caps, sizeof caps);
    r = mixerGetDevCapsA(0, &caps, 0x30);
    say("caps 0 size 30h: result %u name \"%s\" destinations %lu", r,
        caps.szPname, caps.cDestinations);

    say("== A: the game's calls");
    game = try_open("A", 0, MIXER_OBJECTF_HMIXER);
    if (game)
        game_calls("A", game);

    say("== B: the same with MIXER_OBJECTF_MIXER");
    plain = try_open("B", 0, MIXER_OBJECTF_MIXER);
    if (plain)
        game_calls("B", plain);

    say("== C: other ids and handles in mixerOpen");
    try_open("C1 id 1 mixer", 1, MIXER_OBJECTF_MIXER);
    try_open("C2 id 1 hmixer", 1, MIXER_OBJECTF_HMIXER);
    try_open("C3 bogus hmixer", 0x1234, MIXER_OBJECTF_HMIXER);
    try_open("C4 bogus mixer", 0x1234, MIXER_OBJECTF_MIXER);
    try_open("C5 -1 hmixer", 0xFFFFFFFF, MIXER_OBJECTF_HMIXER);
    if (plain) {
        other = try_open("C6 open handle as hmixer", (UINT)plain,
                         MIXER_OBJECTF_HMIXER);
        if (other)
            say("close C6: result %u", mixerClose(other));
        other = try_open("C7 open handle as mixer id", (UINT)plain,
                         MIXER_OBJECTF_MIXER);
        if (other)
            say("close C7: result %u", mixerClose(other));
    }
    try_open("C8 id 0 waveout", 0, MIXER_OBJECTF_WAVEOUT);
    try_open("C9 handle 0 hwaveout", 0, MIXER_OBJECTF_HWAVEOUT);
    try_open("C10 handle 0 hmidiout", 0, MIXER_OBJECTF_HMIDIOUT);
    try_open("C11 id 0 aux", 0, MIXER_OBJECTF_AUX);

    say("== D: handle 0 and handles in the other functions");
    l = cd_line("D1 handle 0 hmixer", 0,
                MIXER_GETLINEINFOF_COMPONENTTYPE | MIXER_OBJECTF_HMIXER);
    cd_line("D2 id 0 mixer", 0, MIXER_GETLINEINFOF_COMPONENTTYPE);
    cd_line("D3 bogus hmixer", 0x1234,
            MIXER_GETLINEINFOF_COMPONENTTYPE | MIXER_OBJECTF_HMIXER);
    cd_line("D4 bogus mixer", 0x1234, MIXER_GETLINEINFOF_COMPONENTTYPE);
    cd_line("D5 id 1 mixer", 1, MIXER_GETLINEINFOF_COMPONENTTYPE);
    if (plain) {
        l = cd_line("D6 handle hmixer", (DWORD)plain,
                    MIXER_GETLINEINFOF_COMPONENTTYPE
                    | MIXER_OBJECTF_HMIXER);
        c = volume_of("D7 handle 0 hmixer", 0, l,
                      MIXER_GETLINECONTROLSF_ONEBYTYPE
                      | MIXER_OBJECTF_HMIXER);
        c = volume_of("D8 handle hmixer", (DWORD)plain, l,
                      MIXER_GETLINECONTROLSF_ONEBYTYPE
                      | MIXER_OBJECTF_HMIXER);
        details("D9 handle 0 hmixer", 0, c,
                MIXER_GETCONTROLDETAILSF_VALUE | MIXER_OBJECTF_HMIXER, 0);
        details("D10 id 0 mixer", 0, c,
                MIXER_GETCONTROLDETAILSF_VALUE | MIXER_OBJECTF_MIXER, 0);
        details("D11 handle as mixer id", (DWORD)plain, c,
                MIXER_GETCONTROLDETAILSF_VALUE | MIXER_OBJECTF_MIXER, 0);
        ids("D12 handle hmixer", (DWORD)plain, MIXER_OBJECTF_HMIXER);
        ids("D13 handle as mixer id", (DWORD)plain, MIXER_OBJECTF_MIXER);
    }
    ids("D14 handle 0 hmixer", 0, MIXER_OBJECTF_HMIXER);
    ids("D15 id 0 mixer", 0, MIXER_OBJECTF_MIXER);
    ids("D16 bogus", 0x1234, MIXER_OBJECTF_HMIXER);

    say("== E: closes");
    say("close 0: result %u", mixerClose(0));
    say("close bogus: result %u", mixerClose((HMIXER)0x1234));
    if (game)
        say("close A: result %u", mixerClose(game));
    if (plain)
        say("close B: result %u", mixerClose(plain));
    if (plain)
        say("close B again: result %u", mixerClose(plain));
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    OSVERSIONINFOA version;

    (void)instance;
    (void)previous;
    (void)command;
    (void)show;
    if (!open_log())
        return 1;
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionExA(&version);
    say("== start: Windows %lu.%lu build %lu platform %lu",
        version.dwMajorVersion, version.dwMinorVersion,
        version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    probe();
    say("== done");
    CloseHandle(log_file);
    return 0;
}
