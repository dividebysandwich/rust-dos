/* What MMSYSTEM's functions return for a device's id or handle, with a
   place for the answer and without. The Win16 program: README.md says how
   to run it. midiInGetDevCaps isn't asked: the program doesn't come back
   from it on the machine without a MIDI in device. */
#include <windows.h>
#include <mmsystem.h>

#define LOG "C:\\PRB\\MAPPER16.TXT"
#define COUNT 13

static char line[200];
static PCMWAVEFORMAT format = {{WAVE_FORMAT_PCM, 1, 11025, 11025, 1}, 8};

/* Each piece goes to the file at once, so that a call that doesn't come
   back shows. */
static void text(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lclose(out);
}

/* An unknown message by the function of that name, 9999 without it:
   rust-dos's MMSYSTEM has none. */
static UINT message(LPCSTR name, UINT id) {
    DWORD(WINAPI *send)(UINT, UINT, DWORD, DWORD);
    send = (void FAR *)GetProcAddress(GetModuleHandle("MMSYSTEM"), name);
    return send ? (UINT)send(id, 0x7FF0, 0, 0) : 9999;
}

static UINT call(int f, UINT id, BOOL place) {
    static union {
        WAVEOUTCAPS wave;
        MIDIOUTCAPS midi;
        AUXCAPS aux;
        WAVEINCAPS wave_in;
    } caps;
    static DWORD answer;
    /* A far null: the near one becomes DS:0. */
    void FAR *to = !place ? (void FAR *)0L : f < 4 ? (void FAR *)&caps : (void FAR *)&answer;
    switch (f) {
    case 0: return waveOutGetDevCaps(id, to, sizeof(WAVEOUTCAPS));
    case 1: return midiOutGetDevCaps(id, to, sizeof(MIDIOUTCAPS));
    case 2: return auxGetDevCaps(id, to, sizeof(AUXCAPS));
    case 3: return waveInGetDevCaps(id, to, sizeof(WAVEINCAPS));
    case 4: return waveOutGetVolume(id, (LPDWORD)to);
    case 5: return midiOutGetVolume(id, (LPDWORD)to);
    case 6: return auxGetVolume(id, (LPDWORD)to);
    case 7: return waveOutGetID((HWAVEOUT)id, (UINT FAR *)to);
    case 8: return midiOutGetID((HMIDIOUT)id, (UINT FAR *)to);
    /* These have no answer to write: a volume, and an unknown message. */
    case 9: return waveOutSetVolume(id, 0x80008000L);
    case 10: return midiOutSetVolume(id, 0x80008000L);
    case 11: return message("waveOutMessage", id);
    }
    return message("midiOutMessage", id);
}

static LPCSTR names[COUNT] = {"waveOutGetDevCaps", "midiOutGetDevCaps", "auxGetDevCaps", "waveInGetDevCaps",
    "waveOutGetVolume", "midiOutGetVolume", "auxGetVolume", "waveOutGetID", "midiOutGetID", "waveOutSetVolume",
    "midiOutSetVolume", "waveOutMessage", "midiOutMessage"};

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int how) {
    static LPCSTR handles[] = {"closed wave", "closed MIDI", "open wave", "open MIDI"};
    UINT ids[8] = {0, 1, 0x1234, 0xFFFF};
    HWAVEOUT wave = 0;
    HMIDIOUT midi = 0;
    UINT opened, id, got;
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
    wsprintf(line, "the closed handles are the open ones again: wave %d MIDI %d\r\n", ids[4] == ids[6], ids[5] == ids[7]);
    text(line);
    for (place = 1; place >= 0; place--)
        for (f = 0; f < (place ? COUNT : 9); f++) {
            wsprintf(line, "%s for the answer, %s:", (LPSTR)(place ? "a place" : "no place"), names[f]);
            text(line);
            for (i = 0; i < 8; i++) {
                UINT r = call(f, ids[i], place);
                if (i < 4) wsprintf(line, " %X=%u", ids[i], r);
                else wsprintf(line, " %s=%u", handles[i - 4], r);
                text(line);
            }
            text("\r\n");
        }
    waveOutClose(wave);
    midiOutClose(midi);
    /* The closed ones, with no device open. */
    for (place = 1; place >= 0; place--)
        for (f = 0; f < (place ? COUNT : 9); f++) {
            wsprintf(line, "%s for the answer, all closed, %s:", (LPSTR)(place ? "a place" : "no place"), names[f]);
            text(line);
            wsprintf(line, " wave=%u", call(f, (UINT)wave, place));
            text(line);
            wsprintf(line, " MIDI=%u\r\n", call(f, (UINT)midi, place));
            text(line);
        }
    /* What a device opened as the mapper has for an id. */
    id = 0x5555;
    opened = waveOutOpen(&wave, (UINT)WAVE_MAPPER, (LPWAVEFORMAT)&format, 0, 0, 0);
    got = waveOutGetID(wave, &id);
    wsprintf(line, "the wave mapper: waveOutOpen %u, waveOutGetID %u, id %X\r\n", opened, got, id);
    text(line);
    waveOutClose(wave);
    id = 0x5555;
    opened = midiOutOpen(&midi, (UINT)MIDI_MAPPER, 0, 0, 0);
    got = midiOutGetID(midi, &id);
    wsprintf(line, "the MIDI mapper: midiOutOpen %u, midiOutGetID %u, id %X\r\n", opened, got, id);
    text(line);
    midiOutClose(midi);
    text("done\r\n");
    return 0;
}
