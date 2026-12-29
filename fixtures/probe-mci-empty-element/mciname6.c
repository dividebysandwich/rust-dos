/* The 16-bit mciSendCommand and mciSendString with an empty element,
   device names and "device!file", and the wDeviceID a failed open
   leaves. The log is C:\MCINAMES\MCINAME6.TXT. */
#include <windows.h>
#include <mmsystem.h>

#define TE (MCI_OPEN_TYPE | MCI_OPEN_ELEMENT)

static HFILE out;
static char line[300];

static void put(const char *text) {
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
}

static void open(const char *type, const char *element, DWORD flags) {
    MCI_OPEN_PARMS p;
    DWORD e;
    p.dwCallback = 0;
    p.wDeviceID = 0x7777;
    p.lpstrDeviceType = type;
    p.lpstrElementName = element;
    p.lpstrAlias = NULL;
    e = mciSendCommand(0, MCI_OPEN, flags | MCI_WAIT, (DWORD)(LPVOID)&p);
    wsprintf(line, "  type %s, element \"%s\": %lu, id %u", type ? (LPSTR)type : (LPSTR)"none",
             element ? (LPSTR)element : (LPSTR)"(none)", e, p.wDeviceID);
    put(line);
    if (!e) mciSendCommand(p.wDeviceID, MCI_CLOSE, 0, 0);
}

static void say(const char *command) {
    DWORD e = mciSendString(command, NULL, 0, NULL);
    wsprintf(line, "  %s: %lu", (LPSTR)command, e);
    put(line);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static const char *types[] = {"sequencer", "waveaudio", "avivideo", "mpegvideo", "cdaudio"};
    static const char *names[] = {"", "sequencer", "waveaudio", "cdaudio", "sequencer!",
                                  "C:\\MCINAMES\\TONE.WAV", "C:\\MCINAMES\\TO!NE.WAV",
                                  "waveaudio!C:\\MCINAMES\\TONE.WAV", "C:\\MCINAMES\\TONE.XYZ",
                                  "nodevice"};
    int i;
    out = _lcreat("C:\\MCINAMES\\MCINAME6.TXT", 0);
    wsprintf(line, "GetVersion %08lX", GetVersion());
    put(line);
    for (i = 0; i < 5; i++) {
        open(types[i], "", TE);
        open(types[i], "C:\\MCINAMES\\NOFILE.MID", TE);
    }
    for (i = 0; i < 10; i++) open(NULL, names[i], MCI_OPEN_ELEMENT);
    say("open \"\" type sequencer alias a");
    say("open new type sequencer alias a");
    say("open sequencer alias a");
    say("close a");
    say("open sequencer! alias a");
    say("open waveaudio!C:\\MCINAMES\\TONE.WAV alias a");
    say("close a");
    say("open C:\\MCINAMES\\TO!NE.WAV alias a");
    say("close a");
    put("done");
    _lclose(out);
    return 0;
}
