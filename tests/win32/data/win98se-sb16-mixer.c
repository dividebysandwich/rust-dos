/* MIXPRB: the lines, controls and answers of the mixer that Windows 98
 * SE's Sound Blaster 16 driver has, to compare the built-in mixer with
 * (src/win32/winmm/mixer.rs, whose test reads the log).
 *
 * The log (win98se-sb16-mixer.txt) is from one run on Windows 98 SE
 * (4.10.2222 A), booted in rust-dos with sbtype=sb16 at 220h, IRQ 7,
 * DMA 1 and 5. Its driver is Creative's "SB16 Mixer [220]", 4.25. The
 * values of the volumes are those that image had saved.
 *
 * It lists the mixer's caps, each destination with its sources, every
 * line's controls with their values and item names, the answer of
 * mixerGetLineInfoA to each component type (the destinations' 0 to 8,
 * the sources' 1000h to 100Ah), and the auxiliary devices. It changes no
 * setting.
 *
 * The log is this program's own path with its last three letters changed
 * to TXT. A run adds its lines to the end, and flushes each one, so the
 * last line says how far it got. The program writes nothing else.
 *
 * Built with Open Watcom 2.0 beta (2026-10-01):
 *   wcl386 -q -bt=nt -l=nt_win -fe=MIXPRB.EXE win98se-sb16-mixer.c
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

/* Adds text to `line`. */
static void add(const char *format, ...)
{
    va_list args;

    va_start(args, format);
    wvsprintfA(line + lstrlenA(line), format, args);
    va_end(args);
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

/* Adds a MIXERLINEA's fields to `line`. */
static void add_line(const MIXERLINEA *l)
{
    add("dest %lu source %lu id %08lX flags %08lX user %08lX "
        "component %lX channels %lu connections %lu controls %lu "
        "short \"%s\" name \"%s\" target %lu device %lu mid %u pid %u "
        "version %04X tname \"%s\"",
        l->dwDestination, l->dwSource, l->dwLineID, l->fdwLine,
        l->dwUser, l->dwComponentType, l->cChannels, l->cConnections,
        l->cControls, l->szShortName, l->szName, l->Target.dwType,
        l->Target.dwDeviceID, l->Target.wMid, l->Target.wPid,
        l->Target.vDriverVersion, l->Target.szPname);
}

/* Logs a control's value, for each channel and item, and its items'
 * names. */
static void log_details(HMIXER mixer, const MIXERLINEA *l,
                        const MIXERCONTROLA *c)
{
    static DWORD values[256];
    static MIXERCONTROLDETAILS_LISTTEXTA texts[64];
    MIXERCONTROLDETAILS d;
    DWORD channels, items, k;
    MMRESULT r;

    channels = c->fdwControl & MIXERCONTROL_CONTROLF_UNIFORM
        ? 1 : l->cChannels;
    items = c->fdwControl & MIXERCONTROL_CONTROLF_MULTIPLE
        ? c->cMultipleItems : 0;
    if (channels * (items ? items : 1) > 256 || items > 64) {
        wsprintfA(line, "  details: too many values");
        put();
        return;
    }
    ZeroMemory(&d, sizeof d);
    d.cbStruct = sizeof d;
    d.dwControlID = c->dwControlID;
    d.cChannels = channels;
    d.cMultipleItems = items;
    d.cbDetails = sizeof(DWORD);
    d.paDetails = values;
    r = mixerGetControlDetailsA((HMIXEROBJ)mixer, &d,
                                MIXER_GETCONTROLDETAILSF_VALUE
                                | MIXER_OBJECTF_HMIXER);
    wsprintfA(line, "  value: result %u channels %lu items %lu:", r,
              channels, items);
    if (r == MMSYSERR_NOERROR)
        for (k = 0; k < channels * (items ? items : 1); k++)
            add(" %08lX", values[k]);
    put();
    if (!items)
        return;
    d.cChannels = 1;
    d.cbDetails = sizeof texts[0];
    d.paDetails = texts;
    r = mixerGetControlDetailsA((HMIXEROBJ)mixer, &d,
                                MIXER_GETCONTROLDETAILSF_LISTTEXT
                                | MIXER_OBJECTF_HMIXER);
    wsprintfA(line, "  items: result %u", r);
    put();
    if (r != MMSYSERR_NOERROR)
        return;
    for (k = 0; k < items; k++) {
        wsprintfA(line, "  item %lu: param1 %08lX param2 %08lX name \"%s\"",
                  k, texts[k].dwParam1, texts[k].dwParam2, texts[k].szName);
        put();
    }
}

/* Logs a line's controls. */
static void log_controls(HMIXER mixer, const MIXERLINEA *l)
{
    static MIXERCONTROLA controls[32];
    MIXERLINECONTROLSA lc;
    MMRESULT r;
    DWORD k;

    if (l->cControls == 0 || l->cControls > 32)
        return;
    ZeroMemory(&lc, sizeof lc);
    lc.cbStruct = sizeof lc;
    lc.dwLineID = l->dwLineID;
    lc.cControls = l->cControls;
    lc.cbmxctrl = sizeof controls[0];
    lc.pamxctrl = controls;
    r = mixerGetLineControlsA((HMIXEROBJ)mixer, &lc,
                              MIXER_GETLINECONTROLSF_ALL
                              | MIXER_OBJECTF_HMIXER);
    wsprintfA(line, " controls of %08lX: result %u", l->dwLineID, r);
    put();
    if (r != MMSYSERR_NOERROR)
        return;
    for (k = 0; k < l->cControls; k++) {
        const MIXERCONTROLA *c = &controls[k];

        wsprintfA(line, " control %lu: id %08lX type %08lX flags %08lX "
                  "items %lu short \"%s\" name \"%s\" min %08lX max %08lX "
                  "steps %lu",
                  k, c->dwControlID, c->dwControlType, c->fdwControl,
                  c->cMultipleItems, c->szShortName, c->szName,
                  c->Bounds.dwMinimum, c->Bounds.dwMaximum,
                  c->Metrics.cSteps);
        put();
        log_details(mixer, l, c);
    }
}

/* Logs the line a query of `flags` finds from `l`, and its controls. */
static int log_query(HMIXER mixer, MIXERLINEA *l, DWORD flags,
                     const char *what, int controls)
{
    MMRESULT r;

    l->cbStruct = sizeof *l;
    r = mixerGetLineInfoA((HMIXEROBJ)mixer, l, flags | MIXER_OBJECTF_HMIXER);
    wsprintfA(line, "%s: result %u", what, r);
    if (r == MMSYSERR_NOERROR) {
        add(" ");
        add_line(l);
    }
    put();
    if (r == MMSYSERR_NOERROR && controls)
        log_controls(mixer, l);
    return r == MMSYSERR_NOERROR;
}

static void log_mixer(void)
{
    MIXERCAPSA caps;
    HMIXER mixer;
    MIXERLINEA l, s;
    MMRESULT r;
    DWORD d, k, type;
    char what[64];

    wsprintfA(line, "mixerGetNumDevs %u", mixerGetNumDevs());
    put();
    r = mixerGetDevCapsA(0, &caps, sizeof caps);
    wsprintfA(line, "caps: result %u", r);
    if (r == MMSYSERR_NOERROR)
        add(" mid %u pid %u version %04X name \"%s\" support %08lX "
            "destinations %lu", caps.wMid, caps.wPid, caps.vDriverVersion,
            caps.szPname, caps.fdwSupport, caps.cDestinations);
    put();
    r = mixerOpen(&mixer, 0, 0, 0, MIXER_OBJECTF_MIXER);
    wsprintfA(line, "mixerOpen: result %u", r);
    put();
    if (r != MMSYSERR_NOERROR)
        return;
    for (d = 0; d < caps.cDestinations; d++) {
        ZeroMemory(&l, sizeof l);
        l.dwDestination = d;
        wsprintfA(what, "destination %lu", d);
        if (!log_query(mixer, &l, MIXER_GETLINEINFOF_DESTINATION, what, 1))
            continue;
        for (k = 0; k < l.cConnections; k++) {
            ZeroMemory(&s, sizeof s);
            s.dwDestination = d;
            s.dwSource = k;
            wsprintfA(what, "source %lu of %lu", k, d);
            log_query(mixer, &s, MIXER_GETLINEINFOF_SOURCE, what, 1);
        }
    }
    for (type = 0; type <= 0x100A; type++) {
        if (type == 9)
            type = 0x1000;
        ZeroMemory(&l, sizeof l);
        l.dwComponentType = type;
        wsprintfA(what, "component %lX", type);
        log_query(mixer, &l, MIXER_GETLINEINFOF_COMPONENTTYPE, what, 0);
    }
    r = mixerClose(mixer);
    wsprintfA(line, "mixerClose: result %u", r);
    put();
}

static void log_aux(void)
{
    AUXCAPSA caps;
    UINT n = auxGetNumDevs(), k, id;
    DWORD volume;
    MMRESULT r;

    wsprintfA(line, "auxGetNumDevs %u", n);
    put();
    for (k = 0; k < n; k++) {
        r = auxGetDevCapsA(k, &caps, sizeof caps);
        wsprintfA(line, "aux %u: result %u", k, r);
        if (r == MMSYSERR_NOERROR)
            add(" mid %u pid %u version %04X name \"%s\" technology %u "
                "support %08lX", caps.wMid, caps.wPid, caps.vDriverVersion,
                caps.szPname, caps.wTechnology, caps.dwSupport);
        volume = 0;
        r = auxGetVolume(k, &volume);
        add(" volume: result %u %08lX", r, volume);
        id = 0x12345678;
        r = mixerGetID((HMIXEROBJ)k, &id, MIXER_OBJECTF_AUX);
        add(" mixer: result %u %08X", r, id);
        put();
    }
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
    wsprintfA(line, "== start: Windows %lu.%lu build %lu platform %lu",
              version.dwMajorVersion, version.dwMinorVersion,
              version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    put();
    log_mixer();
    log_aux();
    wsprintfA(line, "== done");
    put();
    CloseHandle(log_file);
    return 0;
}
