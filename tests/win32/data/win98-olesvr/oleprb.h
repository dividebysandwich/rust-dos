/* Shared by the second probe's program (oleprb.c, oledde.c, oletest.c)
 * and its handler DLL (hndlrprb.c): the control block and the log.
 */
#ifndef OLEPRB_H
#define OLEPRB_H

#include <windows.h>

#define LOG_FILE "D:\\OLEPRB.TXT"
#define WAIT_MS 10000

/* The control block, shared by the probe's processes through a mapping,
 * which 98 has at the same address in all of them.
 */
struct control {
    DWORD seq;      /* the case's number, which every log line has */
    HWND peer;      /* the window that gets the commands and DDE messages */
    DWORD handle;   /* a block's handle, its locked address, its size, */
    DWORD address;  /* where its pattern starts, and its pattern */
    DWORD size;
    DWORD offset;
    DWORD pattern;
    DWORD reply;    /* what the peer answers a DDE message with: REPLY_* */
    DWORD flags;    /* the first word of the peer's DDEDATA */
    DWORD got;      /* the handle the receiver of a DDE message got */
    DWORD replied;  /* the number of replies the poster got */
    HWND server;    /* the OLE server's window */
    DWORD mode;     /* what the OLE server's callbacks do: MODE_* */
    DWORD share;    /* GMEM_* flags of the blocks on the clipboard */
    DWORD server_pid; /* the OLE server's process, 0 when it has ended */
};

#define REPLY_YES 1
#define REPLY_NO 0

#define MODE_OK 0
#define MODE_BUSY 1

static struct control *ctl;

/* Opens the control block. Its handle and view stay until the process
 * ends.
 */
static struct control *open_control(void)
{
    HANDLE map = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL,
                                    PAGE_READWRITE, 0, 4096, "OlePrbCtl");
    return (struct control *)MapViewOfFile(map, FILE_MAP_ALL_ACCESS,
                                           0, 0, 0);
}

/* Adds a line to the log, with the case and the process and thread ids.
 * Every line is written at once and the file closed, so it stays when a
 * process faults. The mutex keeps two processes' lines apart. The last
 * error is kept.
 */
static void put(const char *text)
{
    char line[1200];
    DWORD n, error = GetLastError();
    HANDLE f, m = CreateMutexA(NULL, FALSE, "OlePrbLog");
    WaitForSingleObject(m, 5000);
    n = wsprintfA(line, "%02lu pid %08lX tid %08lX ", ctl ? ctl->seq : 0,
                  GetCurrentProcessId(), GetCurrentThreadId());
    lstrcpynA(line + n, text, 1100);
    lstrcatA(line, "\r\n");
    n = lstrlenA(line);
    f = CreateFileA(LOG_FILE, GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        SetFilePointer(f, 0, NULL, FILE_END);
        WriteFile(f, line, n, &n, NULL);
        CloseHandle(f);
    }
    ReleaseMutex(m);
    CloseHandle(m);
    SetLastError(error);
}

/* As put, for text with up to four values (a string is cast to DWORD).
 * The text has to stay under wsprintfA's 1024 bytes.
 */
static void say(const char *f, DWORD a, DWORD b, DWORD c, DWORD d)
{
    char text[1100];
    DWORD error = GetLastError();
    wsprintfA(text, f, a, b, c, d);
    SetLastError(error);
    put(text);
}

#endif
