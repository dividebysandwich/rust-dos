#include <windows.h>
#include <commctrl.h>
/* CDialog::OnInitDialog and the data that it gives a dialog's controls.
   See README.md. */
#define HELP_BUTTON 0xE146
static HMODULE mfc;
static HANDLE file;
static DWORD app[256], appvt[64], dlg[64], dlgvt[64], window[64], windowvt[64],
    plain[64];

static void note(char *format, ...) {
  char text[400];
  DWORD n;
  va_list ap;
  va_start(ap, format);
  wvsprintfA(text, format, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD n) {
  DWORD at = (DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(n));
  if (!at) {
    note("no ordinal %d", n);
    ExitProcess(3);
  }
  return at;
}
/* Calls a thiscall method and checks that it pops its arguments. */
static DWORD call(DWORD target, void *self, int argc, DWORD a, DWORD b,
                  DWORD c, DWORD d) {
  DWORD v[4], before, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
  __asm {
    mov before, esp
    mov ecx, argc
  next:
    test ecx, ecx
    jz go
    dec ecx
    push dword ptr v[ecx * 4]
    jmp next
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, before
  }
  if (before != after) note("unbalanced call");
  return result;
}
#define p(x) ((DWORD)(x))

/* What the case does: answers -1 to an added string, has a handler for
   ID_HELP in the application, or in the main window. */
static int fails, app_helps, window_helps, exchange_fails, ends;
static WNDPROC old[8];
static HWND kids[8];
static int kid_count;

static LRESULT CALLBACK watch(HWND h, UINT msg, WPARAM w, LPARAM l) {
  int i, id = GetDlgCtrlID(h);
  LRESULT r;
  for (i = 0; kids[i] != h; i++)
    ;
  if (msg == WM_USER + 1 && l) {
    /* CBEM_INSERTITEMA */
    COMBOBOXEXITEMA *item = (COMBOBOXEXITEMA *)l;
    note("  %x gets %x %x mask=%x item=%d \"%s\"", id, msg, w, item->mask,
         item->iItem, item->pszText);
    r = CallWindowProcA(old[i], h, msg, w, l);
    note("  =%d", r);
    return r;
  }
  if (msg == CB_ADDSTRING || msg == LB_ADDSTRING || msg == 0x401 || msg == 0x403) {
    r = CallWindowProcA(old[i], h, msg, w, l);
    note("  %x gets %x %x \"%s\"=%d", id, msg, w, l ? (char *)l : "", r);
    return fails ? -1 : r;
  }
  if (msg == 0x364 || msg == 0x1234 || msg == WM_SETTEXT)
    note("  %x gets %x %x %x", id, msg, w, l);
  if (msg == WM_SHOWWINDOW) note("  %x gets WM_SHOWWINDOW %d", id, w);
  return CallWindowProcA(old[i], h, msg, w, l);
}
static void watch_all(HWND top) {
  HWND h = GetWindow(top, GW_CHILD);
  for (kid_count = 0; h; h = GetWindow(h, GW_HWNDNEXT)) {
    kids[kid_count] = h;
    old[kid_count++] = (WNDPROC)SetWindowLongA(h, GWL_WNDPROC, p(watch));
  }
}
static void contents(HWND h) {
  char text[40];
  int i, n = SendDlgItemMessageA(h, 10, CB_GETCOUNT, 0, 0);
  for (i = 0; i < n; i++) {
    SendDlgItemMessageA(h, 10, CB_GETLBTEXT, i, p(text));
    note("  combo %d \"%s\"", i, text);
  }
  if (GetDlgItem(h, 13))
    note("  extended combo has %d", SendDlgItemMessageA(h, 13, CB_GETCOUNT, 0, 0));
  n = SendDlgItemMessageA(h, 11, LB_GETCOUNT, 0, 0);
  for (i = 0; i < n; i++) {
    SendDlgItemMessageA(h, 11, LB_GETTEXT, i, p(text));
    note("  list %d \"%s\"", i, text);
  }
}
static DWORD __fastcall OnInitDialog(DWORD *self) {
  HWND h = (HWND)self[8], help = GetDlgItem(h, HELP_BUTTON);
  DWORD r;
  watch_all(h);
  r = call(fn(4710), self, 0, 0, 0, 0, 0);
  note("  OnInitDialog=%d flags=%x result=%d", r, self[10], self[12]);
  if (help) note("  help shown=%d", (GetWindowLongA(help, GWL_STYLE) & WS_VISIBLE) != 0);
  contents(h);
  if (ends) call(fn(2645), self, 1, 5, 0, 0, 0);
  return r;
}
/* What comes before and after the message's own handler. */
static DWORD __fastcall OnWndMsg(DWORD *self, DWORD unused, UINT msg, WPARAM w,
                                 LPARAM l, LRESULT *res) {
  DWORD r;
  if (msg != WM_INITDIALOG) return call(fn(5163), self, 4, msg, w, l, p(res));
  note("  WM_INITDIALOG, combo has %d",
       SendDlgItemMessageA((HWND)self[8], 10, CB_GETCOUNT, 0, 0));
  r = call(fn(5163), self, 4, msg, w, l, p(res));
  note("  WM_INITDIALOG handled=%d", r);
  return r;
}
static DWORD __stdcall init_handler(WPARAM w, LPARAM l) {
  note("  the map's handler, combo has %d",
       SendDlgItemMessageA((HWND)dlg[8], 10, CB_GETCOUNT, 0, 0));
  return call(fn(2379), dlg, 0, 0, 0, 0, 0);
}
static DWORD __stdcall dlg_base_map(void) { return call(fn(3361), dlg, 0, 0, 0, 0, 0); }
static DWORD dlg_map[2] = {(DWORD)dlg_base_map}, dlg_entries[2][6] = {
    {WM_INITDIALOG, 0, 0, 0, 10, (DWORD)init_handler}};
static DWORD __fastcall dlg_get_map(DWORD *self) { return p(dlg_map); }
static void __fastcall DoDataExchange(DWORD *self, DWORD unused, DWORD *dx) {
  note("  DoDataExchange save=%d combo has %d", dx[0],
       SendDlgItemMessageA((HWND)self[8], 10, CB_GETCOUNT, 0, 0));
  /* CDataExchange::Fail */
  if (exchange_fails) call(fn(2737), dx, 0, 0, 0, 0, 0);
}
static void __stdcall help_handler(void) { note("help handler"); }
static DWORD __stdcall app_base_map(void) { return call(fn(3402), app, 0, 0, 0, 0, 0); }
static DWORD app_map[2] = {(DWORD)app_base_map}, app_entries[2][6] = {
    {WM_COMMAND, 0, HELP_BUTTON, HELP_BUTTON, 12, (DWORD)help_handler}};
static DWORD __fastcall app_get_map(DWORD *self) {
  return app_helps ? p(app_map) : call(fn(3402), self, 0, 0, 0, 0, 0);
}
static DWORD __fastcall app_command(DWORD *self, DWORD unused, UINT id,
                                    int code, void *extra, DWORD *info) {
  DWORD r = call(fn(4424), self, 4, id, code, p(extra), p(info));
  if (id == HELP_BUTTON)
    note("  application OnCmdMsg code=%d extra=%x info=%d: %d", code, extra, info != 0, r);
  return r;
}
static DWORD __fastcall window_command(DWORD *self, DWORD unused, UINT id,
                                       int code, void *extra, DWORD *info) {
  if (id == HELP_BUTTON)
    note("  main window OnCmdMsg code=%d extra=%x info=%d", code, extra, info != 0);
  return window_helps;
}

static void modal(char *name, int template) {
  note("== %s", name);
  dlg[16] = dlg[17] = template;
  note("DoModal=%d", call(fn(2514), dlg, 0, 0, 0, 0, 0));
}
static BYTE own_data[] = {10, 0, 3, 4, 4, 0, 0, 0, 'O', 'w', 'n', 0, 0, 0};
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  HWND h;
  call(fn(567), window, 0, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) windowvt[i] = ((DWORD *)window[0])[i];
  windowvt[5] = p(window_command);
  window[0] = p(windowvt);
  h = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 50, 50, NULL, NULL,
                      GetModuleHandleA(NULL), NULL);
  window[8] = p(h);
  call(fn(324), dlg, 2, 101, 0, 0, 0);
  for (i = 0; i < 54; i++) dlgvt[i] = ((DWORD *)dlg[0])[i];
  dlgvt[35] = p(DoDataExchange);
  dlgvt[41] = p(OnWndMsg);
  dlgvt[49] = p(OnInitDialog);
  dlg[0] = p(dlgvt);
  call(fn(324), plain, 2, 101, 0, 0, 0);
  ends = 1;
  modal("a resource", 101);
  modal("no resource", 102);
  modal("sorted and extended", 103);
  modal("1234h for another control", 104);
  dlg_map[1] = p(dlg_entries);
  dlgvt[12] = p(dlg_get_map);
  modal("a handler of WM_INITDIALOG in the map", 101);
  dlgvt[12] = ((DWORD *)plain[0])[12];
  fails = 1;
  modal("the controls answer -1", 101);
  fails = 0;
  dlg[20] = p(own_data);
  modal("the object's own data", 101);
  dlg[20] = 0;
  exchange_fails = 1;
  modal("the exchange fails", 101);
  exchange_fails = 0;
  app_helps = 1;
  modal("the application has help", 101);
  app_helps = 0;
  self[8] = p(window);
  modal("a main window without help", 101);
  window_helps = 1;
  modal("a main window with help", 101);
  window_helps = 0;
  self[8] = 0;
  note("== ExecuteDlgInit of a window");
  window[8] = p(CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 99, 99, NULL,
                                NULL, GetModuleHandleA(NULL), NULL));
  CreateWindowExA(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST, 0, 0, 50, 50,
                  (HWND)window[8], (HMENU)10, GetModuleHandleA(NULL), NULL);
  h = CreateWindowExA(0, "STATIC", "", WS_CHILD, 0, 0, 50, 50, (HWND)window[8],
                      (HMENU)20, GetModuleHandleA(NULL), NULL);
  CreateWindowExA(0, "STATIC", "", WS_CHILD, 0, 0, 50, 50, h, (HMENU)21,
                  GetModuleHandleA(NULL), NULL);
  watch_all((HWND)window[8]);
  kids[kid_count] = GetWindow(h, GW_CHILD);
  old[kid_count] = (WNDPROC)SetWindowLongA(kids[kid_count], GWL_WNDPROC, p(watch));
  note("data=%d", call(fn(2718), window, 1, p(own_data), 0, 0, 0));
  note("no data=%d", call(fn(2718), window, 1, 0, 0, 0, 0));
  note("resource 101=%d", call(fn(2719), window, 1, 101, 0, 0, 0));
  note("resource 102=%d", call(fn(2719), window, 1, 102, 0, 0, 0));
  note("no name=%d", call(fn(2719), window, 1, 0, 0, 0, 0));
  fails = 1;
  note("data that fails=%d", call(fn(2718), window, 1, p(own_data), 0, 0, 0));
  contents((HWND)window[8]);
  note("done");
  return FALSE;
}
void start(void) {
  DWORD i;
  char cmd[] = "prb", path[MAX_PATH];
  struct { DWORD size, classes; } common = {8, 0x200};
  HMODULE comctl = LoadLibraryA("COMCTL32.DLL");
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  note("%s", path);
  /* ICC_USEREX_CLASSES */
  note("extended class=%d",
       ((BOOL(WINAPI *)(void *))GetProcAddress(comctl, "InitCommonControlsEx"))(&common));
  call(fn(561), app, 1, 0, 0, 0, 0);
  for (i = 0; i < 41; i++) appvt[i] = ((DWORD *)app[0])[i];
  app_map[1] = p(app_entries);
  appvt[5] = p(app_command);
  appvt[12] = p(app_get_map);
  appvt[22] = p(init);
  app[0] = p(appvt);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(GetModuleHandleA(NULL), 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
