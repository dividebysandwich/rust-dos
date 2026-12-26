/* Asks Windows 98 for the CD's track list two more ways: the cdaudio MCI
   device (tracks, their type, start and length), and a SCSI READ TOC
   sent to the drive through WNASPI32 (formats 0 in MSF and in LBA, and
   1, the session info). Writes C:\PRB\PRB.TXT. */
#include <windows.h>
#include <mmsystem.h>

#pragma function(memset)
void *__cdecl memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static HANDLE out;
static void say(const char *fmt, ...)
{
    char b[512];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    n = wvsprintfA(b, fmt, a);
    va_end(a);
    WriteFile(out, b, n, &n, 0);
}

#pragma pack(push, 1)
typedef struct {
    BYTE cmd, status, ha, flags;
    DWORD hdr;
    BYTE target, lun, type, rsvd;
} DEVTYPE;
typedef struct {
    BYTE cmd, status, ha, flags;
    DWORD hdr;
    BYTE target, lun;
    WORD rsvd1;
    DWORD buflen;
    BYTE *buf;
    BYTE senselen, cdblen, hastat, targstat;
    void *post;
    BYTE rsvd2[20];
    BYTE cdb[16];
    BYTE sense[18];
} EXEC;
#pragma pack(pop)

typedef DWORD(__cdecl *INFO)(void);
typedef DWORD(__cdecl *SEND)(void *);

static void mode(MCIDEVICEID id, const char *what)
{
    MCI_STATUS_PARMS st;
    DWORD m, p;
    st.dwItem = MCI_STATUS_MODE;
    mciSendCommandA(id, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&st);
    m = (DWORD)st.dwReturn;
    st.dwItem = MCI_STATUS_POSITION;
    mciSendCommandA(id, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&st);
    p = (DWORD)st.dwReturn;
    say("  %s mode %lu pos %08lX\r\n", what, m, p);
}

/* Plays and seeks around the tracks: TMSF from each track with no end,
   track 2 to track 3, MSF to the end, a seek to the end and to track 4. */
static void plays(MCIDEVICEID id)
{
    MCI_SET_PARMS s;
    MCI_PLAY_PARMS p;
    MCI_SEEK_PARMS k;
    DWORD e, t;
    s.dwTimeFormat = MCI_FORMAT_TMSF;
    mciSendCommandA(id, MCI_SET, MCI_SET_TIME_FORMAT, (DWORD_PTR)&s);
    for (t = 1; t <= 4; t++) {
        mciSendCommandA(id, MCI_STOP, 0, 0);
        p.dwFrom = t;
        e = mciSendCommandA(id, MCI_PLAY, MCI_FROM, (DWORD_PTR)&p);
        say("play from track %lu: %lu\r\n", t, e);
        Sleep(500);
        mode(id, "after");
    }
    mciSendCommandA(id, MCI_STOP, 0, 0);
    p.dwFrom = 2;
    p.dwTo = 3;
    e = mciSendCommandA(id, MCI_PLAY, MCI_FROM | MCI_TO, (DWORD_PTR)&p);
    say("play track 2 to 3: %lu\r\n", e);
    Sleep(500);
    mode(id, "after");
    mciSendCommandA(id, MCI_STOP, 0, 0);
    e = mciSendCommandA(id, MCI_SEEK, MCI_SEEK_TO_END, (DWORD_PTR)&k);
    say("seek to end: %lu\r\n", e);
    mode(id, "after");
    k.dwTo = 4;
    e = mciSendCommandA(id, MCI_SEEK, MCI_TO, (DWORD_PTR)&k);
    say("seek to track 4: %lu\r\n", e);
    s.dwTimeFormat = MCI_FORMAT_MSF;
    mciSendCommandA(id, MCI_SET, MCI_SET_TIME_FORMAT, (DWORD_PTR)&s);
    k.dwTo = MCI_MAKE_MSF(62, 30, 0);
    e = mciSendCommandA(id, MCI_SEEK, MCI_TO, (DWORD_PTR)&k);
    say("seek to 62:30:00: %lu\r\n", e);
    mode(id, "after");
    p.dwFrom = MCI_MAKE_MSF(62, 18, 38);
    e = mciSendCommandA(id, MCI_PLAY, MCI_FROM, (DWORD_PTR)&p);
    say("play from 62:18:38: %lu\r\n", e);
    Sleep(500);
    mode(id, "after");
    mciSendCommandA(id, MCI_STOP, 0, 0);
}

static void mci(void)
{
    MCI_OPEN_PARMSA o;
    MCI_SET_PARMS s;
    MCI_STATUS_PARMS st;
    DWORD e, n, t;
    ZeroMemory(&o, sizeof o);
    o.lpstrDeviceType = (LPCSTR)MCI_DEVTYPE_CD_AUDIO;
    e = mciSendCommandA(0, MCI_OPEN, MCI_OPEN_TYPE | MCI_OPEN_TYPE_ID, (DWORD_PTR)&o);
    say("mci open %lu\r\n", e);
    if (e)
        return;
    s.dwTimeFormat = MCI_FORMAT_MSF;
    mciSendCommandA(o.wDeviceID, MCI_SET, MCI_SET_TIME_FORMAT, (DWORD_PTR)&s);
    st.dwItem = MCI_STATUS_NUMBER_OF_TRACKS;
    e = mciSendCommandA(o.wDeviceID, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&st);
    n = (DWORD)st.dwReturn;
    say("mci tracks %lu ret %lu\r\n", n, e);
    st.dwItem = MCI_STATUS_LENGTH;
    e = mciSendCommandA(o.wDeviceID, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&st);
    say("mci length %08lX ret %lu\r\n", (DWORD)st.dwReturn, e);
    for (t = 1; t <= n + 1; t++) {
        DWORD ty, pos, len, e1, e2, e3;
        st.dwTrack = t;
        st.dwItem = MCI_CDA_STATUS_TYPE_TRACK;
        e1 = mciSendCommandA(o.wDeviceID, MCI_STATUS, MCI_STATUS_ITEM | MCI_TRACK, (DWORD_PTR)&st);
        ty = (DWORD)st.dwReturn;
        st.dwItem = MCI_STATUS_POSITION;
        e2 = mciSendCommandA(o.wDeviceID, MCI_STATUS, MCI_STATUS_ITEM | MCI_TRACK, (DWORD_PTR)&st);
        pos = (DWORD)st.dwReturn;
        st.dwItem = MCI_STATUS_LENGTH;
        e3 = mciSendCommandA(o.wDeviceID, MCI_STATUS, MCI_STATUS_ITEM | MCI_TRACK, (DWORD_PTR)&st);
        len = (DWORD)st.dwReturn;
        say("mci track %lu type %lu/%lu pos %06lX/%lu len %06lX/%lu\r\n", t, ty, e1, pos, e2, len, e3);
    }
    plays(o.wDeviceID);
    mciSendCommandA(o.wDeviceID, MCI_CLOSE, 0, 0);
}

static void toc(SEND send, BYTE ha, BYTE target, BYTE format, BYTE msf)
{
    static BYTE buf[804];
    EXEC x;
    DWORD i, n, w;
    ZeroMemory(&x, sizeof x);
    FillMemory(buf, sizeof buf, 0xEE);
    x.cmd = 2;
    x.ha = ha;
    x.flags = 0x08;
    x.target = target;
    x.buflen = sizeof buf;
    x.buf = buf;
    x.senselen = 14;
    x.cdblen = 10;
    x.cdb[0] = 0x43;
    x.cdb[1] = msf ? 2 : 0;
    x.cdb[2] = format;
    x.cdb[7] = sizeof buf >> 8;
    x.cdb[8] = sizeof buf & 0xFF;
    send(&x);
    for (w = 0; x.status == 0 && w < 500; w++)
        Sleep(10);
    n = (buf[0] << 8 | buf[1]) + 2;
    if (n > 100)
        n = 100;
    say("toc format %u msf %u status %u ha %u targ %u: ", format, msf, x.status, x.hastat, x.targstat);
    for (i = 0; i < n; i++)
        say("%02X", buf[i]);
    say("\r\n");
}

static void aspi(void)
{
    HMODULE m = LoadLibraryA("WNASPI32.DLL");
    INFO info;
    SEND send;
    DWORD r;
    BYTE ha, t, n;
    if (!m) {
        say("aspi no dll\r\n");
        return;
    }
    info = (INFO)GetProcAddress(m, "GetASPI32SupportInfo");
    send = (SEND)GetProcAddress(m, "SendASPI32Command");
    r = info();
    n = (BYTE)r;
    say("aspi info %08lX\r\n", r);
    for (ha = 0; ha < n; ha++)
        for (t = 0; t < 8; t++) {
            DEVTYPE d;
            ZeroMemory(&d, sizeof d);
            d.cmd = 1;
            d.ha = ha;
            d.target = t;
            send(&d);
            if (d.status == 1 && d.type == 5) {
                say("aspi cd at ha %u target %u\r\n", ha, t);
                toc(send, ha, t, 0, 1);
                toc(send, ha, t, 0, 0);
                toc(send, ha, t, 1, 0);
            }
        }
}

void start(void)
{
    CreateDirectoryA("C:\\PRB", 0);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    say("version %08lX\r\n", GetVersion());
    mci();
    aspi();
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
