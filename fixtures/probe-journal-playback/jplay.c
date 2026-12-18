/* What Windows does with a journal playback hook (WH_JOURNALPLAYBACK),
 * set with SetWindowsHook as Visual Basic 3's SendKeys sets one: when
 * it calls the hook and with which codes, what it does with the time
 * the hook returns, and the key and mouse messages its events become.
 * Writes JPLAY.TXT in its own folder. It looks for no particular
 * result.
 *
 * The hook plays these events, one after the other:
 *  0. WM_KEYDOWN 'A' (scan 1Eh), asked to wait 200 ms the first time
 *     the hook gives it;
 *  1. WM_KEYUP 'A';
 *  2. WM_KEYDOWN VK_LEFT, scan 4Bh, paramH 8001h (extended);
 *  3. WM_KEYUP VK_LEFT, the same;
 *  4. WM_LBUTTONDOWN at the window's client point (30, 20), in screen
 *     coordinates;
 *  5. WM_LBUTTONUP there.
 * After the HC_SKIP of the last, it takes itself off with
 * UnhookWindowsHook. If that hasn't happened 10 s after the hook was
 * set, the log says so and ends. The window logs the messages it gets, with their
 * wParam and lParam, the time GetMessageTime gives, and the key state.
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#define EVENTS 6

static char log_name[260];
static char buf[16000];
static int used;
static HWND win;
static HOOKPROC hook_proc;
static int next_event;
static int asked_first;
static int hooked;
static DWORD start;
static POINT click;

static void add(const char *text)
{
    int n = strlen(text);
    if (used + n < (int)sizeof(buf) - 1) {
        memcpy(buf + used, text, n);
        used += n;
        buf[used] = 0;
    }
}

static void flush(void)
{
    FILE *f = fopen(log_name, "w");
    if (f) {
        fputs(buf, f);
        fclose(f);
    }
}

static void event_of(int i, EVENTMSG FAR *e)
{
    switch (i) {
    case 0:
        e->message = WM_KEYDOWN;
        e->paramL = 0x1E41;
        e->paramH = 1;
        break;
    case 1:
        e->message = WM_KEYUP;
        e->paramL = 0x1E41;
        e->paramH = 1;
        break;
    case 2:
        e->message = WM_KEYDOWN;
        e->paramL = 0x4B25;
        e->paramH = 0x8001;
        break;
    case 3:
        e->message = WM_KEYUP;
        e->paramL = 0x4B25;
        e->paramH = 0x8001;
        break;
    case 4:
        e->message = WM_LBUTTONDOWN;
        e->paramL = click.x;
        e->paramH = click.y;
        break;
    default:
        e->message = WM_LBUTTONUP;
        e->paramL = click.x;
        e->paramH = click.y;
        break;
    }
    e->time = GetTickCount();
}

DWORD FAR PASCAL __export Playback(int code, WORD wp, LONG lp)
{
    char line[160];
    DWORD wait = 0;
    EVENTMSG FAR *e = (EVENTMSG FAR *)lp;
    if (code == HC_GETNEXT) {
        if (next_event < EVENTS) {
            event_of(next_event, e);
            if (next_event == 0 && !asked_first) {
                asked_first = 1;
                wait = 200;
            }
        }
        sprintf(line, "hook GETNEXT event %d wParam %04X, returns %lu\r\n", next_event,
                wp, wait);
        add(line);
        return wait;
    }
    if (code == HC_SKIP) {
        sprintf(line, "hook SKIP event %d wParam %04X\r\n", next_event, wp);
        add(line);
        next_event++;
        if (next_event >= EVENTS && hooked) {
            hooked = 0;
            sprintf(line, "UnhookWindowsHook %d\r\n",
                    UnhookWindowsHook(WH_JOURNALPLAYBACK, hook_proc));
            add(line);
            SetTimer(win, 1, 500, NULL);
        }
        return 0;
    }
    sprintf(line, "hook code %d wParam %04X lParam %08lX\r\n", code, wp, lp);
    add(line);
    return 0;
}

static const char *name_of(UINT msg)
{
    switch (msg) {
    case WM_KEYDOWN: return "WM_KEYDOWN";
    case WM_KEYUP: return "WM_KEYUP";
    case WM_SYSKEYDOWN: return "WM_SYSKEYDOWN";
    case WM_SYSKEYUP: return "WM_SYSKEYUP";
    case WM_CHAR: return "WM_CHAR";
    case WM_LBUTTONDOWN: return "WM_LBUTTONDOWN";
    case WM_LBUTTONUP: return "WM_LBUTTONUP";
    case WM_MOUSEMOVE: return "WM_MOUSEMOVE";
    }
    return NULL;
}

LRESULT FAR PASCAL __export WndProc(HWND h, UINT msg, WPARAM wp, LPARAM lp)
{
    char line[200];
    const char *name = name_of(msg);
    if (name) {
        sprintf(line, "%s wParam %04X lParam %08lX, after %ld ms, key A %04X Left %04X "
                "LButton %04X\r\n", name, wp, lp, (long)(GetMessageTime() - start),
                GetKeyState('A'), GetKeyState(VK_LEFT), GetKeyState(VK_LBUTTON));
        add(line);
        return 0;
    }
    if (msg == WM_TIMER) {
        KillTimer(h, 1);
        KillTimer(h, 2);
        if (wp == 2)
            add("no end of playback in 10 s\r\n");
        add("done\r\n");
        flush();
        DestroyWindow(h);
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProc(h, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    MSG m;
    char *slash;
    char line[120];
    (void)cmd;
    (void)show;

    GetModuleFileName(inst, log_name, sizeof(log_name));
    slash = strrchr(log_name, '\\');
    strcpy(slash ? slash + 1 : log_name, "JPLAY.TXT");

    if (!prev) {
        memset(&wc, 0, sizeof(wc));
        wc.lpfnWndProc = WndProc;
        wc.hInstance = inst;
        wc.hCursor = LoadCursor(NULL, IDC_ARROW);
        wc.hbrBackground = GetStockObject(WHITE_BRUSH);
        wc.lpszClassName = "JPlay";
        RegisterClass(&wc);
    }
    win = CreateWindow("JPlay", "JPlay", WS_OVERLAPPEDWINDOW, 50, 50, 300, 200, NULL, NULL,
                       inst, NULL);
    ShowWindow(win, SW_SHOWNORMAL);
    UpdateWindow(win);
    SetActiveWindow(win);
    SetFocus(win);
    click.x = 30;
    click.y = 20;
    ClientToScreen(win, &click);
    sprintf(line, "window %04X, focus %04X, click at %d,%d on the screen\r\n", win, GetFocus(),
            click.x, click.y);
    add(line);

    hook_proc = (HOOKPROC)MakeProcInstance((FARPROC)Playback, inst);
    start = GetTickCount();
    SetWindowsHook(WH_JOURNALPLAYBACK, hook_proc);
    hooked = 1;
    add("hook set\r\n");
    SetTimer(win, 2, 10000, NULL);

    while (GetMessage(&m, NULL, 0, 0)) {
        TranslateMessage(&m);
        DispatchMessage(&m);
    }
    return 0;
}
