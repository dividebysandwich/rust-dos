/* Which device ids WINMM takes for the mapper and for device 0: what the
   functions that take an id return. README.md says how to run it. */
#include <windows.h>
#include <mmsystem.h>

static char line[600];

static void put(LPCSTR text) {
    HFILE out = _lopen("C:\\PRB\\MAPPER.TXT", OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlenA(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

/* The last two are a wave and a MIDI out handle that were closed. */
static DWORD ids[] = {0, 1, 0x1234, 0xFFFF, 0x10000, 0x1FFFF, 0x12340000, 0xFFFF0000, 0xFFFFFFFF, 0, 0};
enum { IDS = sizeof ids / sizeof ids[0] };

static char name[40];
static WAVEFORMATEX format = {WAVE_FORMAT_PCM, 1, 11025, 11025, 1, 8, 0};

static UINT call(int f, DWORD id) {
    UINT r = 999;
    DWORD volume;
    name[0] = 0;
    switch (f) {
    case 0: { WAVEOUTCAPSA c; r = waveOutGetDevCapsA(id, &c, sizeof c); if (!r) lstrcpynA(name, c.szPname, 32); break; }
    case 1: { WAVEINCAPSA c; r = waveInGetDevCapsA(id, &c, sizeof c); if (!r) lstrcpynA(name, c.szPname, 32); break; }
    case 2: { MIDIOUTCAPSA c; r = midiOutGetDevCapsA(id, &c, sizeof c); if (!r) lstrcpynA(name, c.szPname, 32); break; }
    case 3: { MIDIINCAPSA c; r = midiInGetDevCapsA(id, &c, sizeof c); if (!r) lstrcpynA(name, c.szPname, 32); break; }
    case 4: { AUXCAPSA c; r = auxGetDevCapsA(id, &c, sizeof c); if (!r) lstrcpynA(name, c.szPname, 32); break; }
    case 5: r = waveOutOpen(NULL, id, &format, 0, 0, WAVE_FORMAT_QUERY); break;
    case 6: { HWAVEOUT h = NULL; r = waveOutOpen(&h, id, &format, 0, 0, 0); if (!r) waveOutClose(h); break; }
    case 7: r = waveInOpen(NULL, id, &format, 0, 0, WAVE_FORMAT_QUERY); break;
    case 8: { HWAVEIN h = NULL; r = waveInOpen(&h, id, &format, 0, 0, 0); if (!r) waveInClose(h); break; }
    case 9: { HMIDIOUT h = NULL; UINT got = 77; r = midiOutOpen(&h, id, 0, 0, 0);
              if (!r) { midiOutGetID(h, &got); wsprintfA(name, "id %X", got); midiOutClose(h); } break; }
    case 10: { HMIDIIN h = NULL; r = midiInOpen(&h, id, 0, 0, 0); if (!r) midiInClose(h); break; }
    case 11: r = waveOutGetVolume((HWAVEOUT)id, &volume); break;
    case 12: r = midiOutGetVolume((HMIDIOUT)id, &volume); break;
    case 15: r = waveOutSetVolume((HWAVEOUT)id, 0xFFFFFFFF); break;
    case 16: r = midiOutSetVolume((HMIDIOUT)id, 0xFFFFFFFF); break;
    case 17: r = auxSetVolume(id, 0xFFFFFFFF); break;
    case 13: r = auxGetVolume(id, &volume); break;
    case 14: { HWAVEOUT h = NULL; UINT got = 77; r = waveOutOpen(&h, id, &format, 0, 0, 0);
               if (!r) { waveOutGetID(h, &got); wsprintfA(name, "id %X", got); waveOutClose(h); } break; }
    case 18: r = waveOutMessage((HWAVEOUT)id, 0x7FF0, 0, 0); break;
    case 19: r = midiOutMessage((HMIDIOUT)id, 0x7FF0, 0, 0); break;
    case 20: r = auxOutMessage(id, 0x7FF0, 0, 0); break;
    case 21: case 22: case 23: {
        static const DWORD objects[] = {MIXER_OBJECTF_WAVEOUT, MIXER_OBJECTF_MIDIOUT, MIXER_OBJECTF_AUX};
        UINT got = 77;
        r = mixerGetID((HMIXEROBJ)id, &got, objects[f - 21]);
        wsprintfA(name, "id %X", got);
        break;
    }
    }
    return r;
}

static void add(LPCSTR what, UINT result) {
    wsprintfA(line + lstrlenA(line), " %s=%u", what, result);
}

/* What the functions make of the handle of an open device. */
static void open_wave(LPCSTR how, UINT device, DWORD flags) {
    HWAVEOUT h = NULL;
    WAVEOUTCAPSA c;
    UINT got = 77;
    DWORD volume = 0;
    wsprintfA(line, "open wave, %s:", how);
    add("open", waveOutOpen(&h, device, &format, 0, 0, flags));
    if (h) {
        wsprintfA(line + lstrlenA(line), " handle %s", (DWORD)h > 0xFFFF ? "above FFFFh" : "below 10000h");
        add("waveOutGetID", waveOutGetID(h, &got));
        wsprintfA(line + lstrlenA(line), " (%X)", got);
        c.szPname[0] = 0;
        add("waveOutGetDevCaps", waveOutGetDevCapsA((UINT)h, &c, sizeof c));
        wsprintfA(line + lstrlenA(line), " (%s)", c.szPname);
        add("waveOutGetVolume", waveOutGetVolume(h, &volume));
        add("waveOutSetVolume", waveOutSetVolume(h, volume));
        add("message 7FF0h", waveOutMessage(h, 0x7FF0, 0, 0));
        add("get volume message", waveOutMessage(h, 16, (DWORD)&volume, 0));
        waveOutClose(h);
    }
    put(line);
}

static void open_midi(LPCSTR how, UINT device) {
    HMIDIOUT h = NULL;
    MIDIOUTCAPSA c;
    UINT got = 77;
    DWORD volume = 0;
    wsprintfA(line, "open MIDI, %s:", how);
    add("open", midiOutOpen(&h, device, 0, 0, 0));
    if (h) {
        wsprintfA(line + lstrlenA(line), " handle %s", (DWORD)h > 0xFFFF ? "above FFFFh" : "below 10000h");
        add("midiOutGetID", midiOutGetID(h, &got));
        wsprintfA(line + lstrlenA(line), " (%X)", got);
        c.szPname[0] = 0;
        add("midiOutGetDevCaps", midiOutGetDevCapsA((UINT)h, &c, sizeof c));
        wsprintfA(line + lstrlenA(line), " (%s)", c.szPname);
        add("midiOutGetVolume", midiOutGetVolume(h, &volume));
        add("midiOutSetVolume", midiOutSetVolume(h, volume));
        add("message 7FF0h", midiOutMessage(h, 0x7FF0, 0, 0));
        add("get volume message", midiOutMessage(h, 10, (DWORD)&volume, 0));
        midiOutClose(h);
    }
    put(line);
}

/* The functions that give an answer, with no place for it: the errors for
   each id, for closed handles and for those of open devices. */
static void nowhere(void) {
    static LPCSTR names[] = {"waveOutGetDevCaps", "midiOutGetDevCaps", "auxGetDevCaps", "waveInGetDevCaps",
        "midiInGetDevCaps", "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume"};
    HWAVEOUT wave = NULL;
    HMIDIOUT midi = NULL;
    int f, i;
    waveOutOpen(&wave, 0, &format, 0, 0, 0);
    midiOutOpen(&midi, 0, 0, 0, 0);
    for (f = 0; f < 8; f++) {
        wsprintfA(line, "no place for the answer, %s:", names[f]);
        for (i = 0; i < IDS + 2; i++) {
            DWORD id = i < IDS ? ids[i] : i == IDS ? (DWORD)wave : (DWORD)midi;
            UINT r = 999;
            switch (f) {
            case 0: r = waveOutGetDevCapsA(id, NULL, sizeof(WAVEOUTCAPSA)); break;
            case 1: r = midiOutGetDevCapsA(id, NULL, sizeof(MIDIOUTCAPSA)); break;
            case 2: r = auxGetDevCapsA(id, NULL, sizeof(AUXCAPSA)); break;
            case 3: r = waveInGetDevCapsA(id, NULL, sizeof(WAVEINCAPSA)); break;
            case 4: r = midiInGetDevCapsA(id, NULL, sizeof(MIDIINCAPSA)); break;
            case 5: r = waveOutGetVolume((HWAVEOUT)id, NULL); break;
            case 6: r = midiOutGetVolume((HMIDIOUT)id, NULL); break;
            case 7: r = auxGetVolume(id, NULL); break;
            }
            if (i < IDS - 2) wsprintfA(line + lstrlenA(line), " %lX=%u", id, r);
            else add(i == IDS - 2 ? "closed wave" : i == IDS - 1 ? "closed MIDI" : i == IDS ? "open wave" : "open MIDI", r);
        }
        put(line);
    }
    waveOutClose(wave);
    midiOutClose(midi);
}

/* The rest: open handles, streams, the volume messages by id, and which
   device's volume a set one is. */
static void more(void) {
    static const DWORD some[] = {0, 1, 0x1234, 0xFFFF, 0x10000, 0x1FFFF, 0xFFFFFFFF};
    DWORD v, w;
    int i;
    open_wave("device 0", 0, 0);
    open_wave("the mapper", WAVE_MAPPER, 0);
    open_wave("device 0 with WAVE_MAPPED", 0, WAVE_MAPPED);
    open_wave("the mapper with WAVE_FORMAT_DIRECT", WAVE_MAPPER, WAVE_FORMAT_DIRECT);
    open_midi("device 0", 0);
    open_midi("device 1", 1);
    open_midi("the mapper", MIDI_MAPPER);
    lstrcpyA(line, "midiStreamOpen:");
    for (i = 0; i < 7; i++) {
        HMIDISTRM h = NULL;
        UINT id = some[i], got = 77, r = midiStreamOpen(&h, &id, 1, 0, 0, 0);
        wsprintfA(line + lstrlenA(line), " %lX=%u", some[i], r);
        if (!r) {
            midiOutGetID((HMIDIOUT)h, &got);
            wsprintfA(line + lstrlenA(line), " (id %X)", got);
            midiStreamClose(h);
        }
    }
    put(line);
    lstrcpyA(line, "get volume messages, wave MIDI aux:");
    for (i = 0; i < 7; i++)
        wsprintfA(line + lstrlenA(line), " %lX=%u %u %u", some[i], waveOutMessage((HWAVEOUT)some[i], 16, (DWORD)&v, 0),
                  midiOutMessage((HMIDIOUT)some[i], 10, (DWORD)&v, 0), auxOutMessage(some[i], 5, (DWORD)&v, 0));
    put(line);
    lstrcpyA(line, "no place for the answer, waveOutGetDevCaps midiOutGetDevCaps auxGetVolume:");
    for (i = 0; i < 7; i++)
        wsprintfA(line + lstrlenA(line), " %lX=%u %u %u", some[i], waveOutGetDevCapsA(some[i], NULL, 52),
                  midiOutGetDevCapsA(some[i], NULL, 52), auxGetVolume(some[i], NULL));
    put(line);
    waveOutSetVolume((HWAVEOUT)0, 0x40004000);
    waveOutGetVolume((HWAVEOUT)0, &v);
    waveOutSetVolume((HWAVEOUT)0xFFFF, 0x80008000);
    waveOutGetVolume((HWAVEOUT)0, &w);
    wsprintfA(line, "wave volume of device 0: %lX, once the mapper's is set %lX,", v, w);
    waveOutGetVolume((HWAVEOUT)0xFFFF, &w);
    wsprintfA(line + lstrlenA(line), " the mapper's %lX", w);
    put(line);
    waveOutSetVolume((HWAVEOUT)0, 0xFFFFFFFF);
    auxSetVolume(0, 0x40004000);
    auxGetVolume(0, &v);
    auxSetVolume(0x10000, 0x80008000);
    auxGetVolume(0, &w);
    wsprintfA(line, "aux volume of device 0: %lX, once 10000h's is set %lX", v, w);
    put(line);
    auxSetVolume(0, 0xFFFFFFFF);
}

/* What each function makes of the handle of an open device, also of a kind
   it isn't for, with a place for the answer and without. One device is open
   at a time. */
static void open_handles(void) {
    static LPCSTR kinds[] = {"wave out", "MIDI out", "MIDI stream", "mixer", "wave in", "MIDI in"};
    static LPCSTR names[] = {"waveOutGetDevCaps", "waveInGetDevCaps", "midiOutGetDevCaps", "midiInGetDevCaps",
        "auxGetDevCaps", "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume", "waveOutGetID", "midiOutGetID",
        "waveOutSetVolume", "midiOutSetVolume", "auxSetVolume", "waveOutMessage", "midiOutMessage", "auxOutMessage"};
    static DWORD answer[64];
    int kind, place, f;
    for (kind = 0; kind < 6; kind++) {
        DWORD h = 0;
        UINT id = 0, r = 999;
        switch (kind) {
        case 0: r = waveOutOpen((HWAVEOUT *)&h, 0, &format, 0, 0, 0); break;
        case 1: r = midiOutOpen((HMIDIOUT *)&h, 0, 0, 0, 0); break;
        case 2: r = midiStreamOpen((HMIDISTRM *)&h, &id, 1, 0, 0, 0); break;
        case 3: r = mixerOpen((HMIXER *)&h, 0, 0, 0, 0); break;
        case 4: r = waveInOpen((HWAVEIN *)&h, 0, &format, 0, 0, 0); break;
        case 5: r = midiInOpen((HMIDIIN *)&h, 0, 0, 0, 0); break;
        }
        wsprintfA(line, "an open %s handle: open=%u", kinds[kind], r);
        put(line);
        if (r) continue;
        for (place = 1; place >= 0; place--) {
            DWORD *to = place ? answer : NULL;
            wsprintfA(line, "an open %s handle, %s for the answer:", kinds[kind], place ? "a place" : "no place");
            /* The last six have no answer to write. */
            for (f = 0; f < (place ? 16 : 10); f++) {
                switch (f) {
                case 0: r = waveOutGetDevCapsA(h, (LPWAVEOUTCAPSA)to, sizeof(WAVEOUTCAPSA)); break;
                case 1: r = waveInGetDevCapsA(h, (LPWAVEINCAPSA)to, sizeof(WAVEINCAPSA)); break;
                case 2: r = midiOutGetDevCapsA(h, (LPMIDIOUTCAPSA)to, sizeof(MIDIOUTCAPSA)); break;
                case 3: r = midiInGetDevCapsA(h, (LPMIDIINCAPSA)to, sizeof(MIDIINCAPSA)); break;
                case 4: r = auxGetDevCapsA(h, (LPAUXCAPSA)to, sizeof(AUXCAPSA)); break;
                case 5: r = waveOutGetVolume((HWAVEOUT)h, to); break;
                case 6: r = midiOutGetVolume((HMIDIOUT)h, to); break;
                case 7: r = auxGetVolume(h, to); break;
                case 8: r = waveOutGetID((HWAVEOUT)h, (LPUINT)to); break;
                case 9: r = midiOutGetID((HMIDIOUT)h, (LPUINT)to); break;
                case 10: r = waveOutSetVolume((HWAVEOUT)h, 0xFFFFFFFF); break;
                case 11: r = midiOutSetVolume((HMIDIOUT)h, 0xFFFFFFFF); break;
                case 12: r = auxSetVolume(h, 0xFFFFFFFF); break;
                case 13: r = waveOutMessage((HWAVEOUT)h, 0x7FF0, 0, 0); break;
                case 14: r = midiOutMessage((HMIDIOUT)h, 0x7FF0, 0, 0); break;
                case 15: r = auxOutMessage(h, 0x7FF0, 0, 0); break;
                }
                add(names[f], r);
            }
            put(line);
        }
        switch (kind) {
        case 0: waveOutClose((HWAVEOUT)h); break;
        case 1: midiOutClose((HMIDIOUT)h); break;
        case 2: midiStreamClose((HMIDISTRM)h); break;
        case 3: mixerClose((HMIXER)h); break;
        case 4: waveInClose((HWAVEIN)h); break;
        case 5: midiInClose((HMIDIIN)h); break;
        }
    }
}

void start(void) {
    static LPCSTR names[] = {"waveOutGetDevCapsA", "waveInGetDevCapsA", "midiOutGetDevCapsA",
        "midiInGetDevCapsA", "auxGetDevCapsA", "waveOutOpen query", "waveOutOpen", "waveInOpen query",
        "waveInOpen", "midiOutOpen", "midiInOpen", "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume",
        "waveOutOpen, waveOutGetID",
        "waveOutSetVolume", "midiOutSetVolume", "auxSetVolume",
        "waveOutMessage", "midiOutMessage", "auxOutMessage",
        "mixerGetID of a wave out", "mixerGetID of a MIDI out", "mixerGetID of an aux"};
    HWAVEOUT wave;
    HMIDIOUT midi;
    int f, i;
    _lclose(_lcreat("C:\\PRB\\MAPPER.TXT", 0));
    wsprintfA(line, "devices: wave out %u, wave in %u, MIDI out %u, MIDI in %u, aux %u", waveOutGetNumDevs(),
              waveInGetNumDevs(), midiOutGetNumDevs(), midiInGetNumDevs(), auxGetNumDevs());
    put(line);
    waveOutOpen(&wave, 0, &format, 0, 0, 0);
    ids[IDS - 2] = (DWORD)wave;
    waveOutClose(wave);
    midiOutOpen(&midi, 0, 0, 0, 0);
    ids[IDS - 1] = (DWORD)midi;
    midiOutClose(midi);
    for (f = 0; f < 24; f++) {
        wsprintfA(line, "%s:", names[f]);
        for (i = 0; i < IDS; i++) {
            UINT r = call(f, ids[i]);
            wsprintfA(line + lstrlenA(line), i < IDS - 2 ? " %lX=%u" : i == IDS - 2 ? " closed wave=%u"
                      : " closed MIDI=%u", i < IDS - 2 ? ids[i] : r, r);
            if (name[0]) wsprintfA(line + lstrlenA(line), " (%s)", name);
        }
        put(line);
    }
    more();
    nowhere();
    open_handles();
    put("done");
    ExitProcess(0);
}
