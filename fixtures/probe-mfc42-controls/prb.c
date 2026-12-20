#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static int imbalance;
static DWORD app[256], dlg[64], av[41], dv[55];
static void line(char *fmt, ...) {
  char text[512];
  DWORD wrote;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static void copy_words(DWORD *dest, DWORD *source, DWORD size) {
  while (size) {
    *dest++ = *source++;
    size -= 4;
  }
}
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD invoke(DWORD target, void *self, DWORD a, DWORD b, DWORD c) {
  DWORD saved, result, after;
  int argc = target == fn(1783) ? 3 :
             target == fn(1779) || target == fn(324) ? 2 :
             target == fn(561) || target == fn(5214) || target == fn(3092)
             || target == fn(4055)
             || target == fn(2642) || target == fn(6199) ? 1 : 0;

  __asm {
        mov saved, esp
        cmp argc, 3
        jne two
        push c
  two:  cmp argc, 2
        jl one
        push b
  one:  cmp argc, 1
        jl go
        push a
  go:
        mov ecx, self
        call target
        mov result, eax
        mov after, esp
        mov esp, saved
  }
  if (after != saved) imbalance++;
  return result;
}
static DWORD info[32];
static void __fastcall observe(DWORD *self, DWORD unused, char *param,
                               BOOL flag, BOOL last) {
  line("param=%s flag=%d last=%d self=%d", param, flag, last, self == info);
}
static void show(char *tag) {
  line("%s splash=%d embedded=%d automated=%d action=%d [%s|%s|%s|%s]",
       tag, info[1], info[2], info[3], info[4], info[5], info[6], info[7],
       info[8]);
}
static char *cases[][8] = {
  {"PRB"},
  {"PRB", "abc.txt", "extra"},
  {"PRB", "/p", "abc.txt"},
  {"PRB", "-pt", "abc.txt", "prn", "drv", "port"},
  {"PRB", "/dde"},
  {"PRB", "/Embedding", "abc.txt"},
  {"PRB", "/AUTOMATION"},
  {"PRB", "/P", "abc.txt"},
  {"PRB", "/other", "abc.txt"},
  {"PRB", "/UnregServer"},
  {"PRB", "/pt", "abc.txt", "prn", "drv", "port", "extra"},
  {"PRB", "/embedding", "-automation"},
  {"PRB", "/PT", "abc.txt"},
  {"PRB", "-DDE"},
  {"PRB", "-embedded"},
  {"PRB", "abc.txt", "-p"},
  {"PRB", "/unregserver"},
  {"PRB", "-Unregister"},
  {"PRB", "-regserver"},
  {"PRB", "/Register"},
  {"PRB", "/nologo"},
  {"PRB", "/Dde"},
  {"PRB", "/dde", "a"},
  {"PRB", "-P", "b", "c"},
  {"PRB", "/p", "/pt", "f", "b"},
  {"PRB", "-", "abc"},
  {"PRB", "/embedding", "/automation", "file"},
};
static void parse(void) {
  HMODULE crt = GetModuleHandleA("MSVCRT.DLL");
  int *argc = ((int *(__cdecl *)(void))GetProcAddress(crt, "__p___argc"))();
  char ***argv =
    ((char ***(__cdecl *)(void))GetProcAddress(crt, "__p___argv"))();
  int n = *argc;
  char **v = *argv;
  DWORD i;
  for (i = 0; i < sizeof(cases) / sizeof(*cases); i++) {
    *argv = cases[i];
    for (*argc = 0; (*argv)[*argc]; (*argc)++) {}
    invoke(fn(296), info, 0, 0, 0);
    if (!i) {
      DWORD slot, ord;
      DWORD *table = (DWORD *)info[0];
      for (slot = 0; slot < 6; ++slot)
        for (ord = 5214; ord <= 5240; ++ord)
          if (table[slot] && table[slot] == fn((WORD)ord))
            line("parse slot=%u ordinal=%u", slot, ord);
      show("initial");
      line("has table=%d", !!info[0]);
    }
    invoke(fn(5214), app, (DWORD)info, 0, 0);
    show(cases[i][1] ? cases[i][1] : "none");
    invoke(fn(617), info, 0, 0, 0);
  }
  {
    DWORD table[6], original;
    *argv = cases[3];
    for (*argc = 0; (*argv)[*argc]; (*argc)++) {}
    invoke(fn(296), info, 0, 0, 0);
    original = info[0];
    for (i = 0; i < 6; ++i) table[i] = ((DWORD *)original)[i];
    table[5] = (DWORD)observe;
    info[0] = (DWORD)table;
    invoke(fn(5214), app, (DWORD)info, 0, 0);
    show("override");
    info[0] = original;
    invoke(fn(617), info, 0, 0, 0);
  }
  *argc = n;
  *argv = v;
}
static DWORD original_map, map[2], clicks;
static void __fastcall clicked(DWORD *self) {
  ++clicks;
  line("clicked self=%d checked=%d", self == dlg,
       invoke(fn(4055), self, 101, 0, 0));
}
static DWORD entries[][6] = {
  {WM_COMMAND, BN_CLICKED, 101, 101, 12, (DWORD)clicked},
  {0}
};
static DWORD parent_map[2], blank[6];
static DWORD WINAPI parent(void) { return (DWORD)parent_map; }
static DWORD WINAPI base(void) { return original_map; }
static DWORD __fastcall get_map(DWORD *self) { return (DWORD)map; }

static void check_order(DWORD *self) {
  typedef BOOL (__fastcall *Position)(DWORD *, DWORD, DWORD *, int, int,
                                      int, int, UINT);
  Position position = (Position)fn(6197);
  DWORD ord;
  RECT r;
  for (ord = 6377; ord <= 6380; ++ord) {
    DWORD *wrapper = (DWORD *)fn((WORD)ord);
    int ok;
    if (!wrapper) {
      line("missing order %u", ord);
      continue;
    }
    ok = position(self, 0, wrapper, 0, 0, 280, 150, SWP_NOMOVE);
    GetWindowRect((HWND)self[8], &r);
    line("order %u handle=%d table=%d success=%d size=%dx%d", ord,
         wrapper[8], !!wrapper[0], !!ok, r.right - r.left, r.bottom - r.top);
  }
  line("named=%d", !!GetProcAddress(mfc, "CWnd_wndTop"));
}

static DWORD __fastcall init_dialog(DWORD *self) {
  HWND window = (HWND)self[8], button = GetDlgItem(window, 101);
  DWORD *control, a, b;
  char text[32];
  invoke(fn(4710), self, 0, 0, 0);
  check_order(self);
  control = (DWORD *)invoke(fn(3092), self, 101, 0, 0);
  line("handle=%d reuse=%d missing=%d", control[8] == (DWORD)button,
       (DWORD)control == invoke(fn(3092), self, 101, 0, 0),
       !invoke(fn(3092), self, 999, 0, 0));
  a = invoke(fn(2642), control, FALSE, 0, 0);
  line("disable=%d enabled=%d", a, IsWindowEnabled(button));
  b = invoke(fn(2642), control, TRUE, 0, 0);
  line("enable=%d enabled=%d", b, IsWindowEnabled(button));
  line("direct disable=%d", EnableWindow(button, FALSE));
  line("direct disable again=%d", EnableWindow(button, FALSE));
  line("direct enable=%d", EnableWindow(button, TRUE));
  line("direct enable again=%d", EnableWindow(button, TRUE));
  line("MFC disable=%d", invoke(fn(2642), control, FALSE, 0, 0));
  line("MFC disable again=%d", invoke(fn(2642), control, FALSE, 0, 0));
  line("MFC enable=%d", invoke(fn(2642), control, TRUE, 0, 0));
  line("MFC enable again=%d", invoke(fn(2642), control, TRUE, 0, 0));
  invoke(fn(6199), control, (DWORD)"Updated", 0, 0);
  GetWindowTextA(button, text, sizeof(text));
  line("text=%d", !lstrcmpA(text, "Updated"));
  invoke(fn(1779), self, 101, 1, 0);
  line("check=%d", IsDlgButtonChecked(window, 101));
  invoke(fn(1779), self, 101, 0, 0);
  line("clear=%d", IsDlgButtonChecked(window, 101));
  invoke(fn(1783), self, 102, 103, 102);
  invoke(fn(1783), self, 102, 103, 103);
  line("radio=%d,%d", IsDlgButtonChecked(window, 102),
       IsDlgButtonChecked(window, 103));
  line("getter radio=%d,%d missing=%d", invoke(fn(4055), self, 102, 0, 0),
       invoke(fn(4055), self, 103, 0, 0), invoke(fn(4055), self, 999, 0, 0));
  original_map = invoke(dv[12], self, 0, 0, 0);
  map[0] = (DWORD)base;
  map[1] = (DWORD)entries;
  dv[12] = (DWORD)get_map;
  SendMessageA(button, BM_CLICK, 0, 0);
  SendMessageA(window, WM_COMMAND, MAKEWPARAM(101, BN_DOUBLECLICKED),
               (LPARAM)button);
  SendMessageA(button, BM_CLICK, 0, 0);
  line("click count=%u", clicks);
  parent_map[0] = (DWORD)base;
  parent_map[1] = (DWORD)entries;
  map[0] = (DWORD)parent;
  map[1] = (DWORD)blank;
  SendMessageA(button, BM_CLICK, 0, 0);
  line("inherited count=%u", clicks);
  PostMessageA(window, WM_COMMAND, IDCANCEL, 0);
  return TRUE;
}
static DWORD __fastcall init_instance(DWORD *self) {
  parse();
  invoke(fn(324), dlg, 105, 0, 0);
  copy_words(dv, (void *)dlg[0], sizeof dv);
  dv[49] = (DWORD)init_dialog;
  dlg[0] = (DWORD)dv;
  app[8] = (DWORD)dlg;
  line("modal=%d", invoke(fn(2514), dlg, 0, 0, 0));
  invoke(fn(641), dlg, 0, 0, 0);
  return FALSE;
}
void start(void) {
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(1);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(2);
  invoke(fn(561), app, 0, 0, 0);
  copy_words(av, (void *)app[0], sizeof av);
  av[22] = (DWORD)init_instance;
  app[0] = (DWORD)av;
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  invoke(fn(815), app, 0, 0, 0);
  line("unbalanced=%d", imbalance);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
