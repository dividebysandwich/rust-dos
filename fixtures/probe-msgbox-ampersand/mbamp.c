/* How MessageBoxA sizes a text with an ampersand in it on Windows 98:
   the text control's style and size, and the height DrawTextA needs for
   the text in that control's width with the control's font, with and
   without DT_NOPREFIX. A thread timer runs inside the box's modal loop,
   measures, and ends the box. The log is C:\MBAMP\MBAMP.TXT; its last
   line is "done". */
#include <windows.h>

static HANDLE out;

/* Each line opens the log, appends and closes it, so a call that ends
   the program leaves the lines before it on the disk. */
static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\MBAMP\\MBAMP.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

/* The text Read, Write & Type! shows when the display has more than
   256 colours, and a shorter one whose ampersand comes before a letter. */
static const char *texts[] = {
    "Your display must be set to 256 colors in order to run\n"
    "Read, Write & Type! For information on changing your\n"
    "display, see your video card installation manual and\n"
    "your Windows documentation.",
    "Save &Load and Save &As are on the File menu, next to\n"
    "Print, which prints the page with its margins.",
};

static const char *caption = "MBAMP probe";
static int which;

static HWND found;

/* The box's text control: its ID is 0xFFFF on the Windows NT line and
   in Wine; take the static control with the longest text otherwise. */
static BOOL CALLBACK child(HWND h, LPARAM best)
{
    char cls[16];
    int len = GetWindowTextLengthA(h);
    GetClassNameA(h, cls, sizeof cls);
    if (lstrcmpiA(cls, "Static") == 0 && len > *(int *)best) {
        *(int *)best = len;
        found = h;
    }
    return TRUE;
}

static int height(HDC dc, const char *s, int width, UINT flags)
{
    RECT r;
    r.left = 0;
    r.top = 0;
    r.right = width;
    r.bottom = 0;
    DrawTextA(dc, s, -1, &r, flags | DT_CALCRECT | DT_WORDBREAK |
              DT_EXPANDTABS);
    return r.bottom;
}

static void CALLBACK tick(HWND hwnd, UINT msg, UINT_PTR id, DWORD time)
{
    char line[300];
    char got[400];
    HWND box, text;
    RECT client;
    LONG style;
    HDC dc;
    HFONT font, old;
    int w, with, without, len;

    KillTimer(NULL, id);
    box = FindWindowA("#32770", caption);
    text = box ? GetDlgItem(box, 0xFFFF) : NULL;
    if (box && !text) {
        int best = 0;
        found = NULL;
        EnumChildWindows(box, child, (LPARAM)&best);
        text = found;
    }
    if (!text) {
        wsprintfA(line, "text %d: no box %08lX or text control\r\n", which,
                  (DWORD)box);
        put(line);
        if (box)
            EndDialog(box, IDOK);
        return;
    }
    style = GetWindowLongA(text, GWL_STYLE);
    GetClientRect(text, &client);
    w = client.right - client.left;
    len = GetWindowTextA(text, got, sizeof got);
    dc = GetDC(text);
    font = (HFONT)SendMessageA(text, WM_GETFONT, 0, 0);
    old = (HFONT)SelectObject(dc, font);
    with = height(dc, texts[which], w, DT_NOPREFIX);
    without = height(dc, texts[which], w, 0);
    SelectObject(dc, old);
    ReleaseDC(text, dc);
    wsprintfA(line, "text %d: control ID %X, SS_NOPREFIX %d, text %s, "
              "client %d x %d, DrawText height %d with DT_NOPREFIX, "
              "%d without\r\n",
              which, GetDlgCtrlID(text), (style & SS_NOPREFIX) != 0,
              lstrcmpA(got, texts[which]) == 0 ? "same" : "differs",
              w, client.bottom - client.top, with, without);
    put(line);
    wsprintfA(line, "text %d: the control %s the text's height with "
              "DT_NOPREFIX\r\n", which,
              client.bottom - client.top >= with ? "holds" : "cuts");
    put(line);
    (void)len;
    EndDialog(box, IDOK);
}

void start(void)
{
    char line[100];
    int r;
    for (which = 0; which < 2; which++) {
        SetTimer(NULL, 0, 500, tick);
        r = MessageBoxA(NULL, texts[which], caption, MB_OK | MB_ICONHAND);
        wsprintfA(line, "text %d: MessageBoxA = %d\r\n", which, r);
        put(line);
    }
    put("done\r\n");
    ExitProcess(0);
}
