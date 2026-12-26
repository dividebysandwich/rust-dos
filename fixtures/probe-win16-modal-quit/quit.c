/* What WM_QUIT does to a dialog and a message box that are open or about to
   open: their result, whether the message is still there, and whether the
   owner is enabled. Writes C:\QUIT.TXT. See README.md. */
#include <windows.h>

#if defined(__NT__)
#define EXPORT
#else
#define EXPORT _export
#endif

enum { NEVER, BEFORE, DURING, POSTED };
static HINSTANCE app;
static HWND owner;
static int when;

static void put(LPSTR s) {
  OFSTRUCT of;
  HFILE out = OpenFile("C:\\QUIT.TXT", &of, OF_WRITE);
  _llseek(out, 0, 2);
  _lwrite(out, s, lstrlen(s));
  _lclose(out);
}
/* Ends what is still open after a second. */
void CALLBACK EXPORT timer(HWND h, UINT msg, UINT id, DWORD time) {
  HWND box = FindWindow("#32770", "Quit");
  KillTimer(NULL, id);
  if (when >= DURING) {
    int posted = when == POSTED;
    when = NEVER;
    SetTimer(NULL, 0, 700, (TIMERPROC)MakeProcInstance((FARPROC)timer, app));
    put("  quit\r\n");
    if (posted)
      PostMessage(box, WM_QUIT, 4, 0);
    else
      PostQuitMessage(4);
  } else if (box) {
    put("  still there\r\n");
    EndDialog(box, 9);
  }
}
BOOL CALLBACK EXPORT dialog(HWND h, UINT msg, WPARAM w, LPARAM l) {
  return msg == WM_INITDIALOG;
}
/* Destroys itself, and quits as it goes. */
BOOL CALLBACK EXPORT leaving(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_INITDIALOG) PostMessage(h, WM_CLOSE, 0, 0);
  if (msg == WM_CLOSE) DestroyWindow(h);
  if (msg == WM_DESTROY) PostQuitMessage(6);
  return msg == WM_INITDIALOG || msg == WM_CLOSE;
}
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
  static char *kinds[] = {"DialogBox, default 5", "DialogBox, no button",
                          "MessageBox, default No"};
  static char *whens[] = {"never", "before", "during", "posted to it"};
  OFSTRUCT of;
  MSG m;
  char line[120];
  int i, r, quit;
  app = inst;
  _lclose(OpenFile("C:\\QUIT.TXT", &of, OF_CREATE | OF_WRITE));
  for (i = 0; i < 12; i++) {
    owner = CreateWindow("STATIC", "Owner", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100,
                         NULL, NULL, inst, NULL);
    when = i % 4;
    wsprintf(line, "%s, WM_QUIT %s\r\n", (LPSTR)kinds[i / 4], (LPSTR)whens[when]);
    put(line);
    SetTimer(NULL, 0, when >= DURING ? 300 : 1000,
             (TIMERPROC)MakeProcInstance((FARPROC)timer, inst));
    if (when == BEFORE) PostQuitMessage(3);
    r = i < 8 ? DialogBox(inst, MAKEINTRESOURCE(i / 4 + 1), owner,
                          (DLGPROC)MakeProcInstance((FARPROC)dialog, inst))
              : MessageBox(owner, "Text", "Quit", MB_YESNO | MB_DEFBUTTON2);
    quit = PeekMessage(&m, NULL, WM_QUIT, WM_QUIT, PM_REMOVE);
    wsprintf(line, "  result=%d quit=%d code=%d owner enabled=%d\r\n", r, quit != 0,
             quit ? (int)m.wParam : 0, IsWindowEnabled(owner) != 0);
    put(line);
    DestroyWindow(owner);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&m);
  }
  put("DialogBox that destroys itself and quits, then another\r\n");
  when = NEVER;
  r = DialogBox(inst, MAKEINTRESOURCE(1), NULL,
                (DLGPROC)MakeProcInstance((FARPROC)leaving, inst));
  wsprintf(line, "  result=%d\r\n", r);
  put(line);
  SetTimer(NULL, 0, 1000, (TIMERPROC)MakeProcInstance((FARPROC)timer, inst));
  r = DialogBox(inst, MAKEINTRESOURCE(1), NULL,
                (DLGPROC)MakeProcInstance((FARPROC)dialog, inst));
  quit = PeekMessage(&m, NULL, WM_QUIT, WM_QUIT, PM_REMOVE);
  wsprintf(line, "  result=%d quit=%d code=%d\r\n", r, quit != 0,
           quit ? (int)m.wParam : 0);
  put(line);
  put("done\r\n");
  return 0;
}
