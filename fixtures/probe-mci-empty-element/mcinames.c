/* How MCI reads the names it opens: "device!file", a "!" in a file's own
   name, device types by number, and the ID a failed open leaves while
   another device is open; then the same names in MCIWnd, and "" in
   DirectShow's RenderFile. The current folder is C:\MCINAMES, and so is
   the log's. */
#include <windows.h>
#include <mmsystem.h>
#include <objbase.h>

#define TE (MCI_OPEN_TYPE | MCI_OPEN_ELEMENT)

static HANDLE out;
static char line[600];

static void put(const char *text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
    FlushFileBuffers(out);
}

/* An open by command. The device it opens is closed, unless `keep`. */
static void open(const char *type, DWORD number, const char *element, const char *alias,
                 DWORD flags, int keep) {
    MCI_OPEN_PARMSA p;
    MCIERROR e;
    ZeroMemory(&p, sizeof p);
    p.wDeviceID = 0x7777;
    p.lpstrDeviceType = flags & MCI_OPEN_TYPE_ID ? (LPCSTR)number : type;
    p.lpstrElementName = element;
    p.lpstrAlias = alias;
    if (alias) flags |= MCI_OPEN_ALIAS;
    e = mciSendCommandA(0, MCI_OPEN, flags | MCI_WAIT, (DWORD_PTR)&p);
    wsprintfA(line, "  type %s %lu, element \"%s\", alias %s: %lu, id %lu", type ? type : "none",
              number, element ? element : "(none)", alias ? alias : "none", e,
              (DWORD)p.wDeviceID);
    put(line);
    if (!e && !keep) mciSendCommandA(p.wDeviceID, MCI_CLOSE, 0, 0);
}

static void say(const char *command) {
    char text[200];
    MCIERROR e;
    text[0] = 0;
    e = mciSendStringA(command, text, sizeof text, NULL);
    wsprintfA(line, "  %s: %lu, \"%s\"", command, e, text);
    put(line);
}

static void write(const char *name, const void *data, DWORD size) {
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD n;
    WriteFile(f, data, size, &n, NULL);
    CloseHandle(f);
}

/* MCIWNDM_OPENA, and the device and the error it leaves. */
static void window(void) {
    static const char *names[] = {"", "sequencer", "waveaudio", "sequencer!", "waveaudio!TONE.WAV",
                                  "waveaudio!C:\\MCINAMES\\TONE.WAV", "TO!NE.WAV", "TONE.WAV",
                                  "nodevice", "NOFILE.WAV", "TONE.XYZ"};
    typedef HWND(__cdecl * CREATE)(HWND, HINSTANCE, DWORD, LPCSTR);
    HMODULE dll = LoadLibraryA("MSVFW32.DLL");
    CREATE create = (CREATE)GetProcAddress(dll, "MCIWndCreateA");
    HWND w;
    int i;
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        char text[100];
        LRESULT r, id, e;
        /* MCIWNDF_NOERRORDLG */
        w = create(NULL, GetModuleHandleA(NULL), WS_OVERLAPPEDWINDOW | 0x4000, NULL);
        text[0] = 0;
        r = SendMessageA(w, WM_USER + 153, 0, (LPARAM)names[i]);
        id = SendMessageA(w, WM_USER + 100, 0, 0);
        e = SendMessageA(w, WM_USER + 128, sizeof text, (LPARAM)text);
        wsprintfA(line, "  \"%s\": %ld, device %ld, error %ld", names[i], r, id, e);
        put(line);
        DestroyWindow(w);
    }
    w = create(NULL, GetModuleHandleA(NULL), WS_OVERLAPPEDWINDOW | 0x4000, NULL);
    SendMessageA(w, WM_USER + 153, 0, (LPARAM)"TONE.WAV");
    i = SendMessageA(w, WM_USER + 153, 0, (LPARAM)"");
    wsprintfA(line, "  \"\" after TONE.WAV: %d, device %ld", i,
              (LONG)SendMessageA(w, WM_USER + 100, 0, 0));
    put(line);
    DestroyWindow(w);
}

static void graph(void) {
    static const GUID clsid = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
    static const GUID iid = {0x56a868a9, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
    typedef HRESULT(WINAPI * RENDER)(void *, LPCWSTR, LPCWSTR);
    void **g = NULL;
    HRESULT r;
    CoInitialize(NULL);
    r = CoCreateInstance(&clsid, NULL, 1, &iid, (void **)&g);
    wsprintfA(line, "  FilterGraph: %08lX", r);
    put(line);
    if (r) return;
    r = ((RENDER)((void **)*g)[13])(g, L"", NULL);
    wsprintfA(line, "  RenderFile \"\": %08lX", r);
    put(line);
    r = ((RENDER)((void **)*g)[13])(g, L"C:\\MCINAMES\\NOFILE.AVI", NULL);
    wsprintfA(line, "  RenderFile a missing file: %08lX", r);
    put(line);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static BYTE wave[444] = {'R', 'I', 'F', 'F', 0xB4, 1, 0, 0, 'W', 'A', 'V', 'E',
                             'f', 'm', 't', ' ', 16, 0, 0, 0, 1, 0, 1, 0, 0x11, 0x2B, 0, 0,
                             0x11, 0x2B, 0, 0, 1, 0, 8, 0, 'd', 'a', 't', 'a', 0x90, 1, 0, 0};
    static const char *names[] = {"TONE.WAV", "TO!NE.WAV", "waveaudio!TONE.WAV",
                                  "waveaudio!TO!NE.WAV", "waveaudio!C:\\MCINAMES\\TONE.WAV",
                                  "nodevice!TONE.WAV", "nodevice!C:\\MCINAMES\\TONE.WAV",
                                  "waveaudio!NOFILE.WAV", "NO!FILE.WAV", "sequencer!TONE.WAV"};
    static const DWORD ids[] = {MCI_DEVTYPE_SEQUENCER, MCI_DEVTYPE_WAVEFORM_AUDIO,
                                MCI_DEVTYPE_DIGITAL_VIDEO, MCI_DEVTYPE_CD_AUDIO};
    int i;
    SetCurrentDirectoryA("C:\\MCINAMES");
    out = CreateFileA("C:\\MCINAMES\\MCINAMES.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    wsprintfA(line, "GetVersion %08lX", GetVersion());
    put(line);
    for (i = 44; i < 444; i++) wave[i] = 128;
    write("TONE.WAV", wave, sizeof wave);
    write("TO!NE.WAV", wave, sizeof wave);
    write("TONE.XYZ", wave, sizeof wave);
    CreateDirectoryA("SUB", NULL);
    write("SUB\\TO!NE.WAV", wave, sizeof wave);
    put("elements without a type");
    for (i = 0; i < sizeof names / sizeof *names; i++)
        open(NULL, 0, names[i], NULL, MCI_OPEN_ELEMENT, 0);
    put("the same names in command strings");
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        char command[100];
        wsprintfA(command, "open %s alias a wait", names[i]);
        say(command);
        say("close a");
    }
    say("open TO!NE.WAV alias a style child parent 0 wait");
    say("close a");
    say("open \"\" alias a style child wait");
    say("open \"\"");
    say("open \"\" alias a wait");
    say("open \"\" type nodevice alias a wait");
    say("status sequencer! mode");
    say("status waveaudio!TONE.WAV mode");
    say("close all");
    put("types by number");
    for (i = 0; i < 4; i++)
        open("number", ids[i], "", NULL, TE | MCI_OPEN_TYPE_ID, 0);
    put("while a device is open");
    open("waveaudio", 0, "TONE.WAV", "first", TE, 1);
    open("sequencer", 0, "", NULL, TE, 0);
    open("avivideo", 0, "", NULL, TE, 0);
    open("mpegvideo", 0, "", NULL, TE, 0);
    open("sequencer", 0, "NOFILE.MID", NULL, TE, 0);
    open("cdaudio", 0, "", NULL, TE, 0);
    open("waveaudio", 0, "TO!NE.WAV", "first", TE, 0);
    say("close all");
    put("a name that is taken");
    open("sequencer", 0, NULL, NULL, MCI_OPEN_TYPE, 1);
    open("sequencer", 0, "", NULL, TE, 0);
    open("sequencer", 0, NULL, NULL, MCI_OPEN_TYPE, 0);
    say("close all");
    open("waveaudio", 0, "TONE.WAV", NULL, TE, 1);
    open("waveaudio", 0, "TONE.WAV", NULL, TE, 0);
    say("close all");
    put("the name of a device opened with \"\"");
    open("waveaudio", 0, "", NULL, TE, 1);
    open("waveaudio", 0, "", NULL, TE, 0);
    say("status waveaudio ready");
    say("status \"\" ready");
    say("close waveaudio");
    say("close all");
    open("waveaudio", 0, "", NULL, TE, 1);
    wsprintfA(line, "  mciGetDeviceID \"\": %u", mciGetDeviceIDA(""));
    put(line);
    open("sequencer", 0, "", NULL, TE, 0);
    open("avivideo", 0, "", NULL, TE, 0);
    open("cdaudio", 0, "", NULL, TE, 0);
    open("waveaudio", 0, "TONE.WAV", NULL, TE, 0);
    say("close all");
    open("cdaudio", 0, "", NULL, TE, 1);
    say("status cdaudio mode");
    say("close cdaudio");
    say("close all");
    put("paths before a \"!\"");
    for (i = 0; i < 4; i++) {
        static const char *paths[] = {"SUB\\TO!NE.WAV", "SUB/TO!NE.WAV", "C:TO!NE.WAV",
                                      "\\MCINAMES\\TO!NE.WAV"};
        char command[100];
        open(NULL, 0, paths[i], NULL, MCI_OPEN_ELEMENT, 0);
        wsprintfA(command, "open %s alias a wait", paths[i]);
        say(command);
        say("close a");
    }
    put("an empty name in other commands");
    say("close \"\"");
    say("play \"\"");
    say("sysinfo \"\" quantity");
    say("capability \"\" can play");
    say("sound \"\"");
    put("MCIWnd");
    window();
    put("DirectShow");
    graph();
    put("done");
    CloseHandle(out);
    return 0;
}
