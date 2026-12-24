/* Which device ids WINMM takes for the mapper and for device 0: what the
   functions that take an id return. README.md says how to run it. */
#include <windows.h>
#include <mmsystem.h>

static char line[500];

static void put(LPCSTR text) {
    HFILE out = _lopen("C:\\PRB\\MAPPER.TXT", OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlenA(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static const DWORD ids[] = {0, 1, 0xFFFF, 0x10000, 0x1FFFF, 0x12340000, 0xFFFF0000, 0xFFFFFFFF};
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
    }
    return r;
}

void start(void) {
    static LPCSTR names[] = {"waveOutGetDevCapsA", "waveInGetDevCapsA", "midiOutGetDevCapsA",
        "midiInGetDevCapsA", "auxGetDevCapsA", "waveOutOpen query", "waveOutOpen", "waveInOpen query",
        "waveInOpen", "midiOutOpen", "midiInOpen", "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume",
        "waveOutOpen, waveOutGetID",
        "waveOutSetVolume", "midiOutSetVolume", "auxSetVolume"};
    int f, i;
    _lclose(_lcreat("C:\\PRB\\MAPPER.TXT", 0));
    wsprintfA(line, "devices: wave out %u, wave in %u, MIDI out %u, MIDI in %u, aux %u", waveOutGetNumDevs(),
              waveInGetNumDevs(), midiOutGetNumDevs(), midiInGetNumDevs(), auxGetNumDevs());
    put(line);
    for (f = 0; f < 18; f++) {
        wsprintfA(line, "%s:", names[f]);
        for (i = 0; i < IDS; i++) {
            UINT r = call(f, ids[i]);
            wsprintfA(line + lstrlenA(line), " %lX=%u", ids[i], r);
            if (name[0]) wsprintfA(line + lstrlenA(line), " (%s)", name);
        }
        put(line);
    }
    put("done");
    ExitProcess(0);
}
