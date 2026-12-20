#include <windows.h>
static HANDLE file;
static HMODULE mfc;
static int imbalance, trace_error;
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
             || target == fn(4055) || target == fn(6242)
             || target == fn(2642) || target == fn(6199) ? 1 : 0;

  if (trace_error) SetLastError(6789);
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
static void __fastcall forward(DWORD *self, DWORD unused, char *param,
                               BOOL flag, BOOL last) {
  typedef void (__fastcall *Parse)(DWORD *, DWORD, char *, BOOL, BOOL);
  show("before");
  ((Parse)fn(5220))(self, 0, param, flag, last);
  show(param);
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
  {
    char *args[] = {"PRB", "/Embedding", "/Automation", "/p", "/pt",
                    "file", "/dde", "extra", NULL};
    DWORD table[6], original;
    *argv = args;
    *argc = 8;
    invoke(fn(296), info, 0, 0, 0);
    original = info[0];
    copy_words(table, (void *)original, sizeof table);
    table[5] = (DWORD)forward;
    info[0] = (DWORD)table;
    line("forwarded stock");
    invoke(fn(5214), app, (DWORD)info, 0, 0);
    info[0] = original;
    invoke(fn(617), info, 0, 0, 0);
    args[1] = "abc.txt";
    args[2] = "extra";
    args[3] = NULL;
    *argc = 3;
    invoke(fn(296), info, 0, 0, 0);
    info[0] = (DWORD)table;
    line("forwarded file");
    invoke(fn(5214), app, (DWORD)info, 0, 0);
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
static DWORD original_get_map, derived, stock_exchange, ok;
static void __fastcall override_click(DWORD *self) { ++derived; }
static DWORD direct[][6] = {
  {WM_COMMAND, BN_CLICKED, 101, 101, 12, (DWORD)override_click},
  {WM_COMMAND, BN_CLICKED, IDCANCEL, IDCANCEL, 12, (DWORD)override_click},
  {0}
};
static void __fastcall exchange(DWORD *self, DWORD unused, DWORD *dx) {
  typedef void (__fastcall *Exchange)(DWORD *, DWORD, DWORD *);
  line("exchange self=%d save=%u dlg=%d", self == dlg, dx[0],
       dx[1] == (DWORD)dlg);
  ((Exchange)stock_exchange)(self, 0, dx);
  line("returned save=%u", dx[0]);
}
static DWORD parent_map[2], blank[6];
static DWORD WINAPI parent(void) { return (DWORD)parent_map; }
static DWORD WINAPI base(void) { return original_map; }
static DWORD __fastcall get_map(DWORD *self) { return (DWORD)map; }

static int above(HWND target, HWND peer) {
  HWND cursor;
  for (cursor = GetWindow(target, GW_HWNDNEXT); cursor;
       cursor = GetWindow(cursor, GW_HWNDNEXT))
    if (cursor == peer) return 1;
  return 0;
}
static void __fastcall menu(DWORD *self) { line("custom command"); }
static int next_id = 119;
static void __fastcall marker(DWORD *self) { line("test ID %d", next_id++); }
static void __fastcall range(DWORD *self) { line("range command"); }
static void __fastcall cancel_map(DWORD *self) {
  line("map Cancel");
  invoke(fn(4376), self, 0, 0, 0);
}
static void __fastcall cancel_virtual(DWORD *self) { line("virtual Cancel"); }
static void __fastcall ok_virtual(DWORD *self) { line("virtual OK"); }
static void __fastcall finish(DWORD *self) {
  line("finished commands");
}
static DWORD commands[][6] = {
  {WM_COMMAND, 0, IDCANCEL, IDCANCEL, 12, (DWORD)cancel_map},
  {WM_COMMAND, 0, 111, 111, 12, (DWORD)menu},
  {WM_COMMAND, 0, 120, 122, 12, (DWORD)range},
  {WM_COMMAND, 0, 129, 129, 12, (DWORD)marker},
  {WM_COMMAND, 0, 130, 130, 12, (DWORD)finish},
  {0}
};
static void check_order(DWORD *self) {
  typedef BOOL (__fastcall *Position)(DWORD *, DWORD, DWORD *, int, int,
                                      int, int, UINT);
  Position position = (Position)fn(6197);
  DWORD ord;
  HWND target = (HWND)self[8];
  HWND peer = CreateWindowA("STATIC", "Peer", WS_POPUP, 0, 0, 90, 90,
                            NULL, NULL, GetModuleHandleA(NULL), NULL);
  RECT r;
  for (ord = 6377; ord <= 6380; ++ord) {
    DWORD *wrapper = (DWORD *)fn((WORD)ord);
    int ok;
    if (!wrapper) {
      line("missing order %u", ord);
      continue;
    }
    int i = ord - 6377;
    if (ord == 6378)
      SetWindowPos(target, HWND_TOPMOST, 0, 0, 0, 0,
                   SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetWindowPos(peer, HWND_TOP, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
    if (ord == 6377)
      SetWindowPos(target, HWND_TOP, 0, 0, 0, 0,
                   SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    line("before %u above=%d topmost=%d", ord, above(target, peer),
         !!(GetWindowLongA(target, GWL_EXSTYLE) & WS_EX_TOPMOST));
    ok = position(self, 0, wrapper, 20 + i, 40 + i, 280 + i, 150 + i,
                  SWP_NOACTIVATE);
    GetWindowRect(target, &r);
    line("peer=%d above=%d topmost=%d xy=%d,%d", !!peer, above(target, peer),
         !!(GetWindowLongA(target, GWL_EXSTYLE) & WS_EX_TOPMOST),
         r.left, r.top);

    line("order %u handle=%d table=%d success=%d size=%dx%d", ord,
         wrapper[8], !!wrapper[0], !!ok, r.right - r.left, r.bottom - r.top);
  }
  position(self, 0, (DWORD *)fn(6379), 0, 0, 280, 150, SWP_NOMOVE);
  GetWindowRect(target, &r);
  line("nomove xy=%d,%d size=%dx%d", r.left, r.top, r.right - r.left,
       r.bottom - r.top);
  DestroyWindow(peer);
  line("named=%d", !!GetProcAddress(mfc, "CWnd_wndTop"));
}

static DWORD __fastcall init_dialog(DWORD *self) {
  HWND window = (HWND)self[8], button = GetDlgItem(window, 101);
  DWORD *control, a, b;
  char text[32];
  invoke(fn(4710), self, 0, 0, 0);
  if (ok == 3) {
    original_map = invoke(dv[12], self, 0, 0, 0);
    map[0] = (DWORD)base;
    map[1] = (DWORD)commands;
    dv[12] = (DWORD)get_map;
    dv[51] = (DWORD)ok_virtual;
    dv[52] = (DWORD)cancel_virtual;
    line("nonclick OK Cancel");
    SendMessageA(window, WM_COMMAND, MAKEWPARAM(IDOK, BN_DOUBLECLICKED),
                 (LPARAM)GetDlgItem(window, IDOK));
    SendMessageA(window, WM_COMMAND, MAKEWPARAM(IDCANCEL, BN_DOUBLECLICKED),
                 (LPARAM)GetDlgItem(window, IDCANCEL));
    line("posting commands");
    PostMessageA(window, WM_COMMAND, 111, 0);
    PostMessageA(window, WM_COMMAND, 129, 0);
    PostMessageA(window, WM_COMMAND, 119, 0);
    PostMessageA(window, WM_COMMAND, 129, 0);
    PostMessageA(window, WM_COMMAND, 120, 0);
    PostMessageA(window, WM_COMMAND, 129, 0);
    PostMessageA(window, WM_COMMAND, 121, 0);
    PostMessageA(window, WM_COMMAND, 129, 0);
    PostMessageA(window, WM_COMMAND, 122, 0);
    PostMessageA(window, WM_COMMAND, 129, 0);
    PostMessageA(window, WM_COMMAND, 123, 0);
    PostMessageA(window, WM_CLOSE, 0, 0);
    PostMessageA(window, WM_COMMAND, 130, 0);
    return TRUE;
  }
  if (ok == 2) {
    original_map = invoke(dv[12], self, 0, 0, 0);
    map[0] = (DWORD)base;
    map[1] = (DWORD)direct;
    dv[12] = (DWORD)get_map;
    SendMessageA(GetDlgItem(window, IDCANCEL), BM_CLICK, 0, 0);
    line("cancel override=%u", derived);
    dv[12] = (DWORD)original_get_map;
    PostMessageA(window, WM_COMMAND, IDCANCEL, 0);
    return TRUE;
  }
  if (ok) {
    PostMessageA(window, WM_COMMAND, IDOK, 0);
    return TRUE;
  }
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
  line("first radio=%d,%d", invoke(fn(4055), self, 102, 0, 0),
       invoke(fn(4055), self, 103, 0, 0));
  invoke(fn(1783), self, 102, 103, 103);
  line("radio=%d,%d", IsDlgButtonChecked(window, 102),
       IsDlgButtonChecked(window, 103));
  line("getter radio=%d,%d missing=%d", invoke(fn(4055), self, 102, 0, 0),
       invoke(fn(4055), self, 103, 0, 0), invoke(fn(4055), self, 999, 0, 0));
  {
    DWORD detached[64];
    invoke(fn(567), detached, 0, 0, 0);
    trace_error = 1;
    invoke(fn(1779), self, 999, 1, 0);
    line("missing check error=%u", GetLastError());
    invoke(fn(1783), self, 990, 999, 999);
    line("missing radio error=%u", GetLastError());
    a = invoke(fn(2642), detached, FALSE, 0, 0);
    line("detached enable=%u error=%u", a, GetLastError());
    invoke(fn(6199), detached, (DWORD)"Detached", 0, 0);
    line("detached text error=%u", GetLastError());
    trace_error = 0;
    invoke(fn(692), detached, 0, 0, 0);
    GetWindowTextA(button, text, sizeof(text));
    line("unchanged text=%d enabled=%d checks=%u,%u,%u",
         !lstrcmpA(text, "Updated"), IsWindowEnabled(button),
         IsDlgButtonChecked(window, 101), IsDlgButtonChecked(window, 102),
         IsDlgButtonChecked(window, 103));
  }
  original_map = invoke(dv[12], self, 0, 0, 0);
  {
    DWORD *stock = (DWORD *)original_map;
    DWORD *item = stock ? (DWORD *)stock[1] : NULL;
    line("stock map=%d base=%d entries=%d", !!stock, stock && !!stock[0],
         !!item);
    line("stock map is 4234=%d", original_map == fn(4234));
    if (stock && stock[0]) {
      DWORD *ancestor = ((DWORD *(WINAPI *)(void))stock[0])();
      int depth;
      line("parent present=%d distinct=%d", !!ancestor, ancestor != stock);
      for (depth = 1; ancestor && depth <= 8; ++depth) {
        DWORD *e = (DWORD *)ancestor[1];
        int buttons = 0, close = 0;
        while (e && e[4]) {
          if (e[0] == WM_COMMAND && e[1] == 0) ++buttons;
          if (e[0] == WM_CLOSE) ++close;
          e += 6;
        }
        line("ancestor %d commands=%d close=%d base=%d", depth, buttons,
             close, !!ancestor[0]);
        if (!ancestor[0]) break;
        ancestor = ((DWORD *(WINAPI *)(void))ancestor[0])();
      }
    }
    while (item && item[4]) {
      if (item[0] == WM_COMMAND)
        line("command code=%u id=%u end=%u sig=%u", item[1], item[2],
             item[3], item[4]);
      if (item[0] == WM_COMMAND && (item[2] == 1 || item[2] == 2))
        line("direct=%d virtual=%d",
             item[5] == fn(item[2] == 1 ? 4853 : 4376),
             item[5] == dv[item[2] == 1 ? 51 : 52]);
      item += 6;
    }
  }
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
  map[1] = (DWORD)direct;
  SendMessageA(button, BM_CLICK, 0, 0);
  line("precedence derived=%u inherited=%u", derived, clicks);
  SendMessageA(GetDlgItem(window, 102), BM_CLICK, 0, 0);
  line("unmatched derived=%u inherited=%u", derived, clicks);
  {
    DWORD permanent[64];
    invoke(fn(567), permanent, 0, 0, 0);
    a = invoke(fn(6242), permanent, (DWORD)button, 0, 0);
    line("subclass=%d permanent=%d", !!a,
         invoke(fn(3092), self, 101, 0, 0) == (DWORD)permanent);
    if (a) invoke(fn(6320), permanent, 0, 0, 0);
    invoke(fn(692), permanent, 0, 0, 0);
  }
  map[1] = (DWORD)blank;
  PostMessageA(window, WM_COMMAND, IDCANCEL, 0);
  return TRUE;
}
static DWORD __fastcall init_instance(DWORD *self) {
  parse();
  for (ok = 0; ok <= 3; ++ok) {
    invoke(fn(324), dlg, 105, 0, 0);
    copy_words(dv, (void *)dlg[0], sizeof dv);
    original_get_map = dv[12];
    stock_exchange = dv[35];
    dv[35] = (DWORD)exchange;
    dv[49] = (DWORD)init_dialog;
    dlg[0] = (DWORD)dv;
    app[8] = (DWORD)dlg;
    line("modal=%d", invoke(fn(2514), dlg, 0, 0, 0));
    invoke(fn(641), dlg, 0, 0, 0);
  }
  return FALSE;
}
void start(void) {
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(1);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(2);
  {
    static char data[16384];
    char path[MAX_PATH];
    VS_FIXEDFILEINFO *v;
    UINT size;
    GetModuleFileNameA(mfc, path, sizeof path);
    if (GetFileVersionInfoA(path, 0, sizeof data, data)
        && VerQueryValueA(data, "\\", (void **)&v, &size))
      line("version=%u.%u.%u.%u", HIWORD(v->dwFileVersionMS),
           LOWORD(v->dwFileVersionMS), HIWORD(v->dwFileVersionLS),
           LOWORD(v->dwFileVersionLS));
  }
  {
    WORD ord;
    DWORD *stock = (DWORD *)fn(4234);
    DWORD *item = stock ? (DWORD *)stock[1] : NULL;
    int count = 0;
    while (item && item[4]) {
      if (item[0] == WM_COMMAND && item[1] == 0) {
        line("early command %u end=%u sig=%u", item[2], item[3], item[4]);
        ++count;
      }
      item += 6;
    }
    line("early 4234 base=%d commands=%d", stock && !!stock[0], count);
    for (ord = 6377; ord <= 6380; ++ord) {
      DWORD *wrapper = (DWORD *)fn(ord);
      if (wrapper)
        line("early %u handle=%d table=%d", ord, wrapper[8], !!wrapper[0]);
    }
  }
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
