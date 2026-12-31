#include <windows.h>
/* CStringList, CPtrList's AddTail, CArchive's counts and blocks, and the
   other MFC42 calls that README.md lists. */
static HANDLE file;
static HMODULE mfc;
static void line(char *fmt, ...) {
  char text[600];
  DWORD wrote;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &wrote, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
/* A call with ECX = self and last error 4242 before it. `last` has the
   one after it. */
static DWORD last;
static DWORD at(DWORD target, void *self, int argc, DWORD a, DWORD b, DWORD c,
                DWORD d) {
  DWORD v[4], saved, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
  SetLastError(4242);
  __asm {
    mov saved, esp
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
    mov esp, saved
  }
  last = GetLastError();
  if (after != saved) line("unbalanced call");
  return result;
}
#define ptr(x) ((DWORD)(x))
#define call(ord, obj, argc, a, b, c, d) \
  at(fn(ord), obj, argc, ptr(a), ptr(b), ptr(c), ptr(d))
#define zero(ord, obj) call(ord, obj, 0, 0, 0, 0, 0)
#define one(ord, obj, x) call(ord, obj, 1, x, 0, 0, 0)
#define two(ord, obj, x, y) call(ord, obj, 2, x, y, 0, 0)
static void fill(DWORD *p, int words) {
  while (words--) *p++ = 0x75757575;
}

/* ---- runtime classes ---- */
static int ordinal_of(DWORD address) {
  int i;
  for (i = 1; i < 7000; i++)
    if (fn((WORD)i) == address) return i;
  return 0;
}
static void class_chain(char *tag, DWORD *c) {
  line("class %s", tag);
  while (c) {
    line("  %s size=%d schema=%x create=%d ordinal=%d", (char *)c[0], c[1],
         c[2], c[3] != 0, ordinal_of(ptr(c)));
    c = c[4] ? (DWORD *)((DWORD(WINAPI *)(void))c[4])() : NULL;
  }
}
static void create(char *tag, DWORD *c) {
  DWORD *o, i;
  if (!c[3]) return;
  o = (DWORD *)((DWORD(__cdecl *)(void))c[3])();
  line("created %s class=%d", tag, at(*(DWORD *)o[0], o, 0, 0, 0, 0, 0) == ptr(c));
  for (i = 1; i < c[1] / 4; i++) line("  %d %x", i * 4, o[i]);
  at(((DWORD *)o[0])[1], o, 1, 1, 0, 0, 0);
}
static void classes(void) {
  static WORD ords[] = {3584, 3693, 3702, 3706};
  int i;
  char tag[20];
  for (i = 0; i < 4; i++) {
    DWORD *c = (DWORD *)zero(ords[i], NULL);
    wsprintfA(tag, "%d", ords[i]);
    class_chain(tag, c);
    create(tag, c);
  }
}

/* The class of a CPen that MFC's constructor made. */
static void pen(void) {
  static DWORD pen[8];
  call(472, pen, 3, PS_SOLID, 1, 0, 0);
  line("made CPen class=%d",
       at(*(DWORD *)pen[0], pen, 0, 0, 0, 0, 0) == zero(3693, NULL));
  zero(2414, pen);
}

/* The serial classes in the list of MFC's own library, the last one of the
   chain in the module's state. */
static void serial_classes(void) {
  DWORD *node = *(DWORD **)(((DWORD(WINAPI *)(void))fn(1168))() + 4168);
  DWORD *c;
  while (node[15]) node = (DWORD *)node[15];
  line("serial classes");
  for (c = (DWORD *)node[8 + 2]; c; c = (DWORD *)c[5])
    line("  %s schema=%x", (char *)c[0], c[2]);
}

/* ---- lists ---- */
static int node_of(DWORD *list, DWORD node, DWORD *blocks, int count) {
  int i;
  if (!node) return -1;
  for (i = 0; i < count; i++) {
    DWORD base = blocks[i] + 4;
    if (node >= base && node < base + 12 * list[6])
      return i * 100 + (int)(node - base) / 12;
  }
  return -2;
}
/* The nodes are named by block (in order of their making) and place. */
static DWORD blocks[8];
static int made;
static void note_block(DWORD *list) {
  if (list[5] && (!made || blocks[made - 1] != list[5]) && made < 8)
    blocks[made++] = list[5];
}
static void show(char *tag, DWORD *list, int strings) {
  DWORD node, n = 0;
  note_block(list);
  line("%s: head=%d tail=%d count=%d free=%d blocks=%d size=%d", tag,
       node_of(list, list[1], blocks, made),
       node_of(list, list[2], blocks, made), list[3],
       node_of(list, list[4], blocks, made), list[5] != 0, list[6]);
  for (node = list[1]; node && n < 8; node = *(DWORD *)node, n++) {
    DWORD *p = (DWORD *)node;
    if (strings)
      line("  %d prev=%d refs=%d length=%d room=%d %.20s",
           node_of(list, node, blocks, made),
           node_of(list, p[1], blocks, made), ((DWORD *)p[2])[-3],
           ((DWORD *)p[2])[-2], ((DWORD *)p[2])[-1], (char *)p[2]);
    else
      line("  %d prev=%d data=%x", node_of(list, node, blocks, made),
           node_of(list, p[1], blocks, made), p[2]);
  }
}
static void strings(void) {
  static DWORD list[16], other[16];
  char text[] = "first";
  DWORD r, table;
  int i;
  made = 0;
  fill(list, 16);
  r = one(542, list, 2);
  line("CStringList returns=%d last=%d after=%x", r == ptr(list), last, list[7]);
  table = list[0];
  class_chain("CStringList", (DWORD *)at(*(DWORD *)table, list, 0, 0, 0, 0, 0));
  create("CStringList", (DWORD *)at(*(DWORD *)table, list, 0, 0, 0, 0, 0));
  show("new", list, 1);
  r = one(1085, list, text);
  line("AddTail returns=%d last=%d", r == list[2], last);
  text[0] = 'X';
  show("one", list, 1);
  one(1085, list, "");
  one(1085, list, NULL);
  one(1085, list, "a text longer than the sixty-four bytes that CString "
                  "gives a short one of its own");
  show("four", list, 1);
  zero(5601, list);
  line("RemoveAll last=%d table=%d", last, list[0] == table);
  made = 0;
  show("removed", list, 1);
  one(1085, list, "again");
  show("again", list, 1);
  r = zero(802, list);
  line("~CStringList last=%d table changed=%d fields=%x %x %x %x %x %x", last,
       list[0] != table, list[1], list[2], list[3], list[4], list[5], list[6]);
  one(501, other, 10);
  zero(773, other);
  line("same table as ~CPtrList=%d", list[0] == other[0]);
  zero(5601, list);
  for (i = 0; i < 2; i++) {
    one(542, list, i ? 10 : 1);
    zero(802, list);
  }
}
static void pointers(void) {
  static DWORD list[16];
  DWORD r;
  made = 0;
  one(501, list, 3);
  r = one(1083, list, 0x11);
  line("CPtrList AddTail returns=%d last=%d", r == list[2], last);
  show("one", list, 0);
  one(998, list, 0x22);
  one(1083, list, 0x33);
  one(1083, list, 0);
  show("four", list, 0);
  zero(5600, list);
  line("RemoveAll last=%d", last);
  made = 0;
  show("removed", list, 0);
  one(1083, list, 0x44);
  show("again", list, 0);
  zero(773, list);
}

/* ---- archives ---- */
static DWORD mem[64], ar[64], disk[32];
static BYTE data[70000], back[70000];
static DWORD where(void) {
  return SetFilePointer((HANDLE)disk[1], 0, NULL, FILE_CURRENT);
}
static void window(char *tag) {
  line("%s: used=%d space=%d position=%d length=%d room=%d", tag,
       ar[9] - ar[11], ar[10] - ar[9], mem[5], mem[7], mem[6]);
}
static void store_start(DWORD size) {
  fill(mem, 64);
  fill(ar, 64);
  one(403, mem, 1024);
  call(273, ar, 4, mem, 0, size, 0);
}
/* Close the archive, compare what it wrote and keep it in C:\CALLS.BIN. */
static DWORD store_end(BYTE *expected, DWORD length) {
  BYTE *p;
  DWORD n, i, wrong = 0;
  zero(1969, ar);
  zero(603, ar);
  n = zero(3318, mem);
  p = (BYTE *)zero(2454, mem);
  for (i = 0; expected && i < n && i < length; i++) wrong += p[i] != expected[i];
  if (expected) line("stored=%d expected=%d wrong=%d", n, length, wrong);
  two(353, disk, "C:\\CALLS.BIN", 0x1001);
  two(6385, disk, p, n);
  zero(665, disk);
  zero(703, mem);
  ((void(__cdecl *)(void *))fn(825))(p);
  return n;
}
static void counts(void) {
  static DWORD n[] = {0, 1, 0xfffe, 0xffff, 0x10000, 0xffffffff};
  int i;
  BYTE *p;
  store_start(128);
  for (i = 0; i < 6; i++) {
    one(6394, ar, n[i]);
    line("WriteCount %x last=%d", n[i], last);
    window("  after");
  }
  zero(2801, ar);
  p = (BYTE *)mem[8];
  for (i = 0; i < (int)mem[5]; i += 6)
    line("  %02x %02x %02x %02x %02x %02x", p[i], p[i + 1], p[i + 2], p[i + 3],
         p[i + 4], p[i + 5]);
  store_end(NULL, 0);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, 128, 0);
  for (i = 0; i < 6; i++) {
    DWORD r = zero(5450, ar);
    line("ReadCount %x last=%d used=%d space=%d", r, last, ar[9] - ar[11],
         ar[10] - ar[9]);
  }
  zero(603, ar);
  zero(665, disk);
}
static void write_blocks(DWORD size) {
  /* Those after the 3 end where a window does. */
  static DWORD n[] = {0, 5, 122, 1, 127, 128, 300, 4096, 10000, 3, 66, 128,
                      256, 1152, 4096, 8192, 1};
  DWORD i, total = 0;
  line("Write, window %d", size);
  store_start(size);
  for (i = 0; i < 17; i++) {
    two(6383, ar, data + total, n[i]);
    total += n[i];
    line("Write %d last=%d", n[i], last);
    window("  after");
  }
  store_end(data, total);
}
static void read_blocks(DWORD size) {
  static DWORD n[] = {0, 5, 122, 1, 127, 128, 300, 4096, 10000, 3, 66, 128,
                      256, 1152, 4096, 5000, 5000, 7, 0};
  DWORD i, r, j, wrong, total = 0;
  line("Read, window %d", size);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, size, 0);
  for (i = 0; i < 19; i++) {
    for (j = 0; j < sizeof back; j++) back[j] = 0xee;
    r = two(5440, ar, back, n[i]);
    for (j = wrong = 0; j < r; j++) wrong += back[j] != data[total + j];
    total += r;
    line("Read %d returns=%d last=%d wrong=%d beyond=%x used=%d space=%d "
         "file=%d", n[i], r, last, wrong, back[r], ar[9] - ar[11],
         ar[10] - ar[9], where());
  }
  zero(603, ar);
  zero(665, disk);
}

/* A count whose parts don't fit in the rest of the window. */
static void split_counts(void) {
  DWORD i, rest, text;
  /* A string that ends where the window does, for comparison. */
  store_start(128);
  two(536, &text, 'K', 127);
  two(882, NULL, ar, &text);
  window("string of 127");
  zero(800, &text);
  store_end(NULL, 0);
  line("counts at a window's end");
  store_start(128);
  two(6383, ar, data, 127);
  one(6394, ar, 5);
  window("  5 after 127");
  two(6383, ar, data + 129, 123);
  window("  123 more");
  one(6394, ar, 0x12345);
  window("  12345");
  rest = 127 - (ar[9] - ar[11]);
  two(6383, ar, data + 258, rest);
  one(6394, ar, 6);
  window("  6");
  two(6383, ar, "\x77", 1);
  i = store_end(NULL, 0);
  line("stored=%d", i);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, 128, 0);
  two(5440, ar, back, 127);
  i = zero(5450, ar);
  line("ReadCount %x used=%d space=%d file=%d", i, ar[9] - ar[11],
       ar[10] - ar[9], where());
  two(5440, ar, back, 123);
  i = zero(5450, ar);
  line("ReadCount %x used=%d space=%d file=%d", i, ar[9] - ar[11],
       ar[10] - ar[9], where());
  two(5440, ar, back, rest);
  i = zero(5450, ar);
  line("ReadCount %x used=%d space=%d file=%d", i, ar[9] - ar[11],
       ar[10] - ar[9], where());
  zero(603, ar);
  zero(665, disk);
}
/* A count that fits exactly in the rest of the window. */
static void exact_counts(void) {
  static DWORD n[] = {5, 0x12345};
  int i;
  for (i = 0; i < 2; i++) {
    store_start(128);
    two(6383, ar, data, i ? 122 : 126);
    one(6394, ar, n[i]);
    line("WriteCount %x at the end", n[i]);
    window("  after");
    store_end(NULL, 0);
  }
}
/* A Read of more than the file has left, into a buffer with room for what
   there is. The page after the buffer isn't there. */
static void short_buffer(void) {
  BYTE *pages = VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
  DWORD r, i, wrong = 0;
  VirtualAlloc(pages, 0x1000, MEM_COMMIT, PAGE_READWRITE);
  two(353, disk, "C:\\CALLS.BIN", 0x1001);
  two(6385, disk, data, 178);
  zero(665, disk);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, 128, 0);
  two(5440, ar, back, 128);
  r = two(5440, ar, pages + 0x1000 - 60, 100);
  for (i = 0; i < r; i++)
    wrong += pages[0x1000 - 60 + i] != data[128 + i];
  line("Read 100 with 50 left and room for 60 returns=%d last=%d wrong=%d "
       "used=%d space=%d", r, last, wrong, ar[9] - ar[11], ar[10] - ar[9]);
  zero(603, ar);
  zero(665, disk);
}
/* The last case: a count with one byte left throws. */
static int child_run;
static LONG WINAPI failed(EXCEPTION_POINTERS *ep) {
  EXCEPTION_RECORD *r = ep->ExceptionRecord;
  line("exception=%x count=%u", r->ExceptionCode, r->NumberParameters);
  if (r->ExceptionCode == 0xe06d7363 && r->NumberParameters == 3) {
    DWORD *e = *(DWORD **)r->ExceptionInformation[1];
    DWORD *types = (DWORD *)((DWORD *)r->ExceptionInformation[2])[3];
    line("type=%s cause=%d used=%d space=%d",
         (char *)((DWORD *)types[1])[1] + 8, e[2], ar[9] - ar[11],
         ar[10] - ar[9]);
  }
  if (!child_run) line("done");
  CloseHandle(file);
  ExitProcess(0);
  return EXCEPTION_EXECUTE_HANDLER;
}
/* In a process of its own: the file ends after FFFFh and two bytes of the
   four. */
static void half_count(void) {
  line("ReadCount with half a double word");
  two(353, disk, "C:\\CALLS.BIN", 0x1001);
  two(6385, disk, "\xff\xff\x01\x02", 4);
  zero(665, disk);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, 128, 0);
  SetUnhandledExceptionFilter(failed);
  line("ReadCount=%x", zero(5450, ar));
}
static void count_at_end(void) {
  line("ReadCount with a byte left");
  two(353, disk, "C:\\CALLS.BIN", 0x1001);
  two(6385, disk, "\x05\0\x07", 3);
  zero(665, disk);
  two(353, disk, "C:\\CALLS.BIN", 0);
  call(273, ar, 4, disk, 1, 128, 0);
  line("ReadCount=%x", zero(5450, ar));
  SetUnhandledExceptionFilter(failed);
  line("ReadCount=%x", zero(5450, ar));
}

/* ---- CDC::DeleteDC ---- */
static void contexts(void) {
  static DWORD dc[8];
  HDC h = CreateCompatibleDC(NULL);
  DWORD r, *found;
  zero(323, dc);
  r = zero(2405, dc);
  line("DeleteDC without a DC=%d last=%d", r, last);
  one(1640, dc, h);
  line("attached=%d type=%d", dc[1] == ptr(h), GetObjectType(h));
  r = zero(2405, dc);
  line("DeleteDC=%d last=%d fields=%x %x %x type=%d", r, last, dc[1], dc[2],
       dc[3], GetObjectType(h));
  r = zero(2405, dc);
  line("again=%d last=%d", r, last);
  h = CreateCompatibleDC(NULL);
  one(1640, dc, h);
  DeleteDC(h);
  r = zero(2405, dc);
  line("deleted before=%d last=%d fields=%x %x", r, last, dc[1], dc[2]);
  h = CreateCompatibleDC(NULL);
  one(1640, dc, h);
  zero(2405, dc);
  found = (DWORD *)at(fn(2859), NULL, 1, ptr(h), 0, 0, 0);
  line("still mapped=%d", found == dc);
  zero(640, dc);
}

/* ---- CWnd::MessageBox and CListBox::Create ---- */
/* 1000 and 1001 end the box with EndDialog and with WM_QUIT. */
#define BY_END 1000
#define BY_QUIT 1001
static DWORD answer;
static HWND top, child;
static char *name_of(HWND h) {
  char cls[40];
  if (!h) return "none";
  if (h == top) return "top";
  if (h == child) return "child";
  GetClassNameA(h, cls, sizeof cls);
  return lstrcmpA(cls, "#32770") ? "other" : "box";
}
/* The box's own message loop gives `top` the message that was posted before
   the box came up. It looks at the box and posts the click that ends it. */
static LRESULT CALLBACK top_proc(HWND w, UINT m, WPARAM wp, LPARAM lp) {
  char text[80], cls[40];
  if (m == WM_APP) {
    HWND h = GetLastActivePopup(top), k;
    if (h == top) h = GetActiveWindow();
    GetWindowTextA(h, text, sizeof text);
    line("  box title=%s owner=%s top enabled=%d", text,
         name_of(GetWindow(h, GW_OWNER)), IsWindowEnabled(top));
    line("  active=%s foreground=%s", name_of(GetActiveWindow()),
         name_of(GetForegroundWindow()));
    for (k = GetWindow(h, GW_CHILD); k; k = GetWindow(k, GW_HWNDNEXT)) {
      GetClassNameA(k, cls, sizeof cls);
      GetWindowTextA(k, text, sizeof text);
      line("  %s %d %s", cls, GetDlgCtrlID(k), text);
    }
    if (answer >= BY_END) {
      if (answer == BY_END) EndDialog(h, 5);
      else PostQuitMessage(9);
      SetLastError(4343);
      return 0;
    }
    /* The only button of a box has the ID 2 by now, but returns 1. */
    k = GetDlgItem(h, answer);
    PostMessageA(k ? k : GetWindow(h, GW_CHILD), BM_CLICK, 0, 0);
    SetLastError(4343);
    return 0;
  }
  return DefWindowProcA(w, m, wp, lp);
}
static void box(char *tag, DWORD *wnd, char *text, char *title, DWORD type,
                DWORD reply) {
  DWORD r;
  MSG m;
  line("MessageBox %s", tag);
  answer = reply;
  if (reply) PostMessageA(top, WM_APP, 0, 0);
  r = call(4224, wnd, 3, text, title, type, 0);
  line("  returns=%d last=%d", r, last);
  while (PeekMessageA(&m, NULL, WM_QUIT, WM_QUIT, PM_REMOVE))
    line("  WM_QUIT with %d", m.wParam);
  /* USER32's own, with the same arguments. */
  if (reply) PostMessageA(top, WM_APP, 0, 0);
  SetLastError(4242);
  r = MessageBoxA((HWND)wnd[8], text, title ? title : "USER", type);
  last = GetLastError();
  line("  USER32 returns=%d last=%d", r, last);
  while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
    if (m.message == WM_QUIT) line("  WM_QUIT with %d", m.wParam);
    else if (m.message == WM_APP) line("  left over");
    else DispatchMessageA(&m);
}
/* The virtual Create, slot 23, in place of CWnd's. */
static DWORD __fastcall own_create(DWORD *self, DWORD edx, char *cls,
                                   char *name, DWORD style, RECT *rc,
                                   DWORD *parent, DWORD id, void *context) {
  line("virtual Create class=%s name=%s style=%x left=%d parent=%d id=%d "
       "context=%d", cls, name ? name : "(null)", style, rc->left,
       parent != NULL, id, context != NULL);
  return 5;
}
/* CWnd's own virtual Create, through its table: seven arguments. */
static DWORD create_wnd(DWORD *self, char *cls, DWORD style, RECT *rc,
                        DWORD *parent) {
  DWORD target = ((DWORD *)self[0])[23], result;
  SetLastError(4242);
  __asm {
    push 0
    push 77
    push parent
    push rc
    push style
    push 0
    push cls
    mov ecx, self
    call target
    mov result, eax
  }
  last = GetLastError();
  return result;
}
static void windows(void) {
  static DWORD wnd[32], kid[32], list[32], gone[32], lv[64];
  extern DWORD app[];
  WNDCLASSA wc = {0};
  DWORD own;
  RECT rc = {10, 20, 110, 90}, now;
  char cls[40];
  DWORD r, i;
  HWND h;
  wc.lpfnWndProc = top_proc;
  wc.hInstance = GetModuleHandleA(NULL);
  wc.lpszClassName = "Top";
  RegisterClassA(&wc);
  top = CreateWindowA("Top", "top", WS_OVERLAPPED | WS_VISIBLE, 0, 0, 300,
                      200, NULL, NULL, GetModuleHandleA(NULL), NULL);
  child = CreateWindowA("STATIC", "child", WS_CHILD | WS_VISIBLE, 0, 0, 50, 50,
                        top, NULL, GetModuleHandleA(NULL), NULL);
  zero(567, wnd);
  zero(567, kid);
  one(1651, wnd, top);
  one(1651, kid, child);
  zero(567, gone);
  gone[8] = 0xbad0;
  box("without a title", wnd, "Some text", NULL, 0, IDOK);
  box("with a title", wnd, "Some text", "A title", MB_YESNO, IDNO);
  box("empty title", wnd, "Some text", "", MB_OKCANCEL, IDCANCEL);
  box("of a child", kid, "Some text", "A title", 0, IDOK);
  box("of a window that isn't there", gone, "Some text", "A title", 0, 0);
  gone[8] = 0;
  box("without an owner", gone, "Some text", "A title", MB_YESNO, IDNO);
  box("ended by EndDialog", wnd, "Some text", "A title", MB_YESNO, BY_END);
  box("without an owner, ended by EndDialog", gone, "Some text", "A title", 0,
      BY_END);
  box("ended by WM_QUIT", wnd, "Some text", "A title", MB_YESNO, BY_QUIT);
  own = app[31];
  app[31] = ptr("Another name");
  box("after another name at 124", wnd, "Some text", NULL, 0, IDOK);
  app[31] = own;
  zero(2463, kid);

  zero(567, list);
  r = call(2099, list, 4, WS_CHILD | WS_VISIBLE | LBS_NOTIFY | WS_VSCROLL, &rc,
           wnd, 77);
  h = (HWND)list[8];
  line("CListBox::Create=%d last=%d attached=%d", r, last, h != NULL);
  if (h) {
    GetClassNameA(h, cls, sizeof cls);
    GetWindowRect(h, &now);
    MapWindowPoints(NULL, top, (POINT *)&now, 2);
    line("class=%s id=%d style=%x ex=%x parent=%s", cls, GetDlgCtrlID(h),
         GetWindowLongA(h, GWL_STYLE), GetWindowLongA(h, GWL_EXSTYLE),
         name_of(GetParent(h)));
    line("rect=%d %d %d %d", now.left, now.top, now.right, now.bottom);
    GetWindowTextA(h, cls, sizeof cls);
    line("text=%s items=%d", cls, SendMessageA(h, LB_ADDSTRING, 0, ptr("a")));
    zero(2446, list);
  }
  r = call(2099, list, 4, WS_CHILD, &rc, NULL, 77);
  line("without a parent=%d last=%d attached=%d", r, last, list[8] != 0);
  /* The calls below it, and others that make a child. */
  SetLastError(4242);
  h = CreateWindowExA(0, "LISTBOX", NULL, WS_CHILD, 0, 0, 50, 50, NULL, NULL,
                      GetModuleHandleA(NULL), NULL);
  last = GetLastError();
  line("CreateWindowEx without a parent=%d last=%d", h != NULL, last);
  SetLastError(4242);
  h = CreateWindowExA(0, "No such class", NULL, WS_CHILD, 0, 0, 50, 50, top,
                      NULL, GetModuleHandleA(NULL), NULL);
  last = GetLastError();
  line("CreateWindowEx without a class=%d last=%d", h != NULL, last);
  r = create_wnd(list, "LISTBOX", WS_CHILD, &rc, NULL);
  line("CWnd::Create without a parent=%d last=%d", r, last);
  r = create_wnd(list, "No such class", WS_CHILD, &rc, wnd);
  line("CWnd::Create without a class=%d last=%d", r, last);
  for (i = 0; i < 64; i++) lv[i] = ((DWORD *)list[0])[i];
  lv[23] = ptr(own_create);
  i = list[0];
  list[0] = ptr(lv);
  r = call(2099, list, 4, WS_CHILD | LBS_SORT, &rc, wnd, 78);
  line("CListBox::Create=%d", r);
  list[0] = i;
  zero(818, list);
  zero(2463, wnd);
  DestroyWindow(top);
}

DWORD app[256];
static DWORD av[41];
/* Run `command` to its end, which writes on in the same log. */
static void run(char *command) {
  static STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  si.cb = sizeof si;
  if (CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, "C:\\", &si,
                     &pi))
    WaitForSingleObject(pi.hProcess, INFINITE);
  SetFilePointer(file, 0, NULL, FILE_END);
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  for (i = 0; i < sizeof data; i++) data[i] = (BYTE)(i * 7 + i / 251);
  if (child_run) {
    half_count();
    return FALSE;
  }
  classes();
  pen();
  serial_classes();
  strings();
  pointers();
  counts();
  split_counts();
  exact_counts();
  write_blocks(128);
  read_blocks(128);
  write_blocks(4096);
  read_blocks(4096);
  contexts();
  windows();
  short_buffer();
  run("C:\\CALLS.EXE /half");
  count_at_end();
  return FALSE;
}
void start(void) {
  HMODULE exe = GetModuleHandleA(NULL);
  char *p = GetCommandLineA();
  int i;
  for (; *p; p++)
    if (*p == '/') child_run = 1;
  file = CreateFileA("C:\\CALLS.TXT", GENERIC_WRITE,
                     FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                     child_run ? OPEN_EXISTING : CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  SetFilePointer(file, 0, NULL, FILE_END);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  one(561, app, 0);
  for (i = 0; i < 41; i++) av[i] = ((DWORD *)app[0])[i];
  av[22] = ptr(init);
  app[0] = ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, "", 1);
  zero(815, app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
