/* What MMSYSTEM's functions that give an answer return for a device's id or
   handle, with a place for the answer and without. The Win16 program:
   README.md says how to run it. */
#include <windows.h>
#include <mmsystem.h>

#define LOG "C:\\PRB\\MAPPER16.TXT"

static char line[400];
static PCMWAVEFORMAT format = {{WAVE_FORMAT_PCM, 1, 11025, 11025, 1}, 8};

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static UINT call(int f, UINT id, BOOL place) {
    static union {
        WAVEOUTCAPS wave;
        MIDIOUTCAPS midi;
        AUXCAPS aux;
        WAVEINCAPS wave_in;
        MIDIINCAPS midi_in;
    } caps;
    static DWORD volume;
    /* A far null: the near one becomes DS:0. */
    void FAR *to = !place ? (void FAR *)0L : f < 5 ? (void FAR *)&caps : (void FAR *)&volume;
    switch (f) {
    case 0: return waveOutGetDevCaps(id, to, sizeof(WAVEOUTCAPS));
    case 1: return midiOutGetDevCaps(id, to, sizeof(MIDIOUTCAPS));
    case 2: return auxGetDevCaps(id, to, sizeof(AUXCAPS));
    case 3: return waveInGetDevCaps(id, to, sizeof(WAVEINCAPS));
    case 4: return midiInGetDevCaps(id, to, sizeof(MIDIINCAPS));
    case 5: return waveOutGetVolume(id, (LPDWORD)to);
    case 6: return midiOutGetVolume(id, (LPDWORD)to);
    }
    return auxGetVolume(id, (LPDWORD)to);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int how) {
    static LPCSTR names[] = {"waveOutGetDevCaps", "midiOutGetDevCaps", "auxGetDevCaps", "waveInGetDevCaps",
        "midiInGetDevCaps", "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume"};
    static LPCSTR handles[] = {"closed wave", "closed MIDI", "open wave", "open MIDI"};
    UINT ids[8] = {0, 1, 0x1234, 0xFFFF};
    HWAVEOUT wave = 0;
    HMIDIOUT midi = 0;
    int f, i, place;
    _lclose(_lcreat(LOG, 0));
    waveOutOpen(&wave, 0, (LPWAVEFORMAT)&format, 0, 0, 0);
    midiOutOpen(&midi, 0, 0, 0, 0);
    ids[4] = (UINT)wave;
    ids[5] = (UINT)midi;
    waveOutClose(wave);
    midiOutClose(midi);
    waveOutOpen(&wave, 0, (LPWAVEFORMAT)&format, 0, 0, 0);
    midiOutOpen(&midi, 0, 0, 0, 0);
    ids[6] = (UINT)wave;
    ids[7] = (UINT)midi;
    wsprintf(line, "the closed handles are the open ones again: wave %d MIDI %d", ids[4] == ids[6], ids[5] == ids[7]);
    put(line);
    for (place = 1; place >= 0; place--)
        for (f = 0; f < 8; f++) {
            wsprintf(line, "%s for the answer, %s:", (LPSTR)(place ? "a place" : "no place"), names[f]);
            for (i = 0; i < 8; i++) {
                UINT r = call(f, ids[i], place);
                if (i < 4) wsprintf(line + lstrlen(line), " %X=%u", ids[i], r);
                else wsprintf(line + lstrlen(line), " %s=%u", handles[i - 4], r);
            }
            put(line);
        }
    waveOutClose(wave);
    midiOutClose(midi);
    /* The closed ones, with no device open. */
    for (place = 1; place >= 0; place--)
        for (f = 0; f < 8; f++) {
            wsprintf(line, "%s for the answer, all closed, %s: wave=%u MIDI=%u", (LPSTR)(place ? "a place" : "no place"),
                     names[f], call(f, (UINT)wave, place), call(f, (UINT)midi, place));
            put(line);
        }
    put("done");
    return 0;
}
