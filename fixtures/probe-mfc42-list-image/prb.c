#include <windows.h>
#include <commctrl.h>
/* CImageList and CListCtrl methods. See README.md for the cases. */
static HMODULE mfc, app;
static HANDLE file;
static HWND top;
static DWORD object[256], methods[41];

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
  DWORD p = (DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(n));
  if (!p) {
    note("no ordinal %d", n);
    ExitProcess(3);
  }
  return p;
}
static DWORD last;
/* Calls a method with last error 4242, notes the error it leaves, and
   checks that it pops its arguments. */
static DWORD call(DWORD target, void *self, int argc, DWORD *v) {
  DWORD before, after, result;
  SetLastError(4242);
  __asm {
    mov before, esp
    mov ecx, argc
    mov edx, v
  next:
    test ecx, ecx
    jz go
    dec ecx
    push dword ptr [edx + ecx * 4]
    jmp next
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, before
  }
  last = GetLastError();
  if (before != after) note("unbalanced call");
  return result;
}
static DWORD call0(DWORD target, void *self) {
  return call(target, self, 0, NULL);
}
static DWORD call1(DWORD target, void *self, DWORD a) {
  return call(target, self, 1, &a);
}
#define p(x) ((DWORD)(x))
static HIMAGELIST make_list(int images) {
  HIMAGELIST h = ImageList_Create(16, 16, ILC_COLOR, images, 1);
  ImageList_SetImageCount(h, images);
  return h;
}
/* The dynamic class of an object, through its first virtual method. */
static DWORD *class_of(DWORD *self) {
  return (DWORD *)call0(((DWORD *)self[0])[0], self);
}
static void describe(char *name, DWORD *self) {
  DWORD *class = class_of(self), *base = 0;
  if (class[4]) base = (DWORD *)((DWORD(WINAPI *)(void))class[4])();
  note("%s: class=%s size=%d schema=%x factory=%d base=%s", name,
       (char *)class[0], class[1], class[2], class[3] != 0,
       base ? (char *)base[0] : "none");
}
static DWORD *from(HIMAGELIST h) {
  return (DWORD *)((DWORD(WINAPI *)(DWORD))fn(2862))(p(h));
}

static void images(void) {
  static DWORD one[8], two[8], twice[8], mark[8];
  DWORD *temp, *made, *class, r, v;
  HIMAGELIST a = make_list(3), b = make_list(5), c, d;
  int i;
  note("== image list object");
  for (i = 0; i < 8; i++) one[i] = two[i] = 0xa5a5a5a5;
  r = call0(fn(384), one);
  note("ctor self=%d handle=%x next=%x last=%d", r == p(one), one[1], one[2],
       last);
  call0(fn(384), two);
  describe("stock", one);
  class = class_of(one);
  note("exported class=%d accessor=%d", p(class) == fn(1846),
       ((DWORD *)one[0])[0] == fn(3634));
  made = (DWORD *)((DWORD(WINAPI *)(void))class[3])();
  note("created handle=%x same table=%d", made[1], made[0] == one[0]);
  r = call1(((DWORD *)made[0])[1], made, 1);
  note("deleted self=%d last=%d", r == p(made), last);

  note("== attach");
  r = call1(fn(1642), one, 0);
  note("null=%d handle=%x last=%d", r, one[1], last);
  r = call1(fn(1642), one, p(a));
  note("a=%d handle=%d last=%d", r, one[1] == p(a), last);
  temp = from(a);
  note("from a is one=%d", temp == one);
  r = call1(fn(1642), two, p(a));
  note("a again=%d handle=%d from is two=%d last=%d", r, two[1] == p(a),
       from(a) == two, last);
  r = call1(fn(1642), one, p(b));
  note("b over a=%d handle=%d from a is two=%d from b is one=%d last=%d", r,
       one[1] == p(b), from(a) == two, from(b) == one, last);
  r = call1(fn(1642), one, 0);
  note("null over b=%d handle=%d from b is one=%d last=%d", r, one[1] == p(b),
       from(b) == one, last);
  /* A handle that no other object has, and then another one. */
  call0(fn(384), twice);
  c = make_list(6);
  d = make_list(7);
  call1(fn(1642), twice, p(c));
  call1(fn(1642), twice, p(d));
  temp = from(c);
  note("two handles: from the first is it=%d has the first=%d second=%d",
       temp == twice, twice[1] == p(c), twice[1] == p(d));
  temp = from(d);
  note(" from the second is it=%d has the second=%d", temp == twice,
       twice[1] == p(d));
  call0(fn(686), twice);
  note(" destroyed: images %d and %d, from the first is it=%d",
       ImageList_GetImageCount(c), ImageList_GetImageCount(d),
       from(c) == twice);
  call0(fn(384), twice);
  call1(fn(1642), twice, 0x5678);
  call0(fn(686), twice);
  note("destroying no image list: last=%d handle=%x", last, twice[1]);

  note("== dtor");
  call0(fn(686), one);
  note("owned: images a=%d b=%d last=%d handle=%x", ImageList_GetImageCount(a),
       ImageList_GetImageCount(b), last, one[1]);
  describe("after", one);
  temp = from(b);
  note("from b is one=%d null=%d", temp == one, temp == 0);
  one[1] = 0;
  call0(fn(384), one);
  call0(fn(686), one);
  note("empty: last=%d handle=%x", last, one[1]);
  /* The newer of two wrappers owns the map's entry. */
  call0(fn(384), one);
  call1(fn(1642), one, p(a));
  note("newest is one=%d", from(a) == one);
  call0(fn(686), two);
  note("older: images a=%d from a is one=%d null=%d last=%d",
       ImageList_GetImageCount(a), from(a) == one, from(a) == 0, last);
  call0(fn(686), one);
  note("newer: images a=%d last=%d handle=%x", ImageList_GetImageCount(a),
       last, one[1]);

  note("== from handle");
  SetLastError(4242);
  temp = from(0);
  last = GetLastError();
  note("null=%d last=%d", temp == 0, last);
  a = make_list(2);
  SetLastError(4242);
  temp = from(a);
  last = GetLastError();
  note("handle=%d last=%d again=%d", temp[1] == p(a), last, from(a) == temp);
  describe("temporary", temp);
  note("stock table=%d", temp[0] == two[0]);
  call0(fn(384), one);
  call1(fn(1642), one, p(a));
  SetLastError(4242);
  r = p(from(a));
  last = GetLastError();
  note("attached wins=%d last=%d", r == p(one), last);
  call0(fn(686), one);
  note("after dtor temporary again=%d images=%d", from(a) == temp,
       ImageList_GetImageCount(a));
  /* A lookup sets the wrapper's handle again. Idle time drops the
     temporary wrapper, so the marked table isn't seen afterwards. */
  a = make_list(2);
  temp = from(a);
  temp[1] = 0x99;
  mark[0] = ((DWORD *)temp[0])[0];
  mark[1] = ((DWORD *)temp[0])[1];
  temp[0] = p(mark);
  temp = from(a);
  note("changed handle=%d marked=%d", temp[1] == p(a), temp[0] == p(mark));
  v = 1;
  call(fn(4698), object, 1, &v);
  temp = from(a);
  note("after idle handle=%d marked=%d images=%d", temp[1] == p(a),
       temp[0] == p(mark), ImageList_GetImageCount(a));
  /* Nothing checks that the value names an image list. */
  temp = from((HIMAGELIST)0x1234);
  note("not a list: handle=%x", temp ? temp[1] : 0);
  r = call1(fn(1642), one, 0x5678);
  note("attach not a list=%d handle=%x last=%d", r, one[1], last);
}

/* The lists that the recorder's window says it has. */
static HIMAGELIST held[3];
static char *held_name(DWORD h) {
  if (!h) return "none";
  return h == p(held[0]) ? "bare" : h == p(held[1]) ? "owned" : "other";
}
/* Records what the list methods send. */
static LRESULT CALLBACK recorder(HWND h, UINT msg, WPARAM w, LPARAM l) {
  LVCOLUMNA *c = (LVCOLUMNA *)l;
  LVITEMA *i = (LVITEMA *)l;
  if (msg == LVM_GETIMAGELIST) {
    note("  %x w=%d", msg, w);
    return w < 3 ? (LRESULT)held[w] : 0;
  }
  if (msg == LVM_SETIMAGELIST) {
    note("  %x w=%d list=%s", msg, w, held_name(l));
    return 0;
  }
  if (msg == WM_DESTROY || msg == WM_NCDESTROY) note("  %x", msg);
  if (msg == LVM_INSERTCOLUMNA || msg == LVM_INSERTCOLUMNW) {
    note("  %x w=%d mask=%x fmt=%x width=%d text=%s sub=%d", msg, w, c->mask,
         c->mask & LVCF_FMT ? c->fmt : 0, c->mask & LVCF_WIDTH ? c->cx : 0,
         c->mask & LVCF_TEXT ? c->pszText : "-",
         c->mask & LVCF_SUBITEM ? c->iSubItem : 0);
    return 71;
  }
  if (msg == LVM_INSERTITEMA || msg == LVM_SETITEMA || msg == LVM_GETITEMA) {
    note("  %x w=%d mask=%x item=%d sub=%d state=%x/%x text=%s image=%d "
         "param=%x",
         msg, w, i->mask, i->iItem, i->iSubItem,
         msg == LVM_GETITEMA ? 0 : i->state,
         msg == LVM_GETITEMA ? 0 : i->stateMask,
         i->mask & LVIF_TEXT ? i->pszText : "-",
         i->mask & LVIF_IMAGE ? i->iImage : 0,
         i->mask & LVIF_PARAM ? i->lParam : 0);
    if (msg == LVM_GETITEMA) {
      note("  incoming param=%x", i->lParam);
      i->lParam = 0x7654321;
      return FALSE;
    }
    SetLastError(91);
    return 72;
  }
  return DefWindowProcA(h, msg, w, l);
}
static void list_calls(DWORD *list) {
  DWORD r;
  static DWORD c1[] = {2, 0, LVCFMT_RIGHT, 90, 3}, c2[] = {0, 0, 0, -1, -1},
               c3[] = {1, 0, LVCFMT_CENTER, -1, 0};
  static DWORD i1[] = {LVIF_TEXT | LVIF_PARAM | LVIF_IMAGE, 0, 0, 0, 0, 4,
                       0x1234},
               i2[] = {LVIF_TEXT | LVIF_STATE, 1, 0, LVIS_SELECTED,
                       LVIS_SELECTED, 0, 0};
  static DWORD s1[] = {0, 0, LVIF_PARAM, 0, 0, 0, 0, 0x4321},
               s2[] = {1, 2, LVIF_TEXT, 0, 0, 0, 0, 0},
               s3[] = {9, 0, LVIF_PARAM, 0, 0, 0, 0, 5},
               s4[] = {1, 0, LVIF_IMAGE | LVIF_STATE, 0, 6, LVIS_FOCUSED,
                       LVIS_FOCUSED | LVIS_SELECTED, 0};
  c1[1] = p("one"), c2[1] = p("two"), c3[1] = p("three");
  i1[1] = 0, i1[2] = p("first"), i2[2] = p("second");
  s1[3] = p("unused"), s2[3] = p("sub");
  r = call(fn(3996), list, 5, c2);
  note("column defaults=%d last=%d", r, last);
  r = call(fn(3996), list, 5, c3);
  note("column sub 0=%d last=%d", r, last);
  r = call(fn(3996), list, 5, c1);
  note("column all=%d last=%d", r, last);
  r = call(fn(3998), list, 7, i1);
  note("insert item=%d last=%d", r, last);
  r = call(fn(3998), list, 7, i2);
  note("insert selected=%d last=%d", r, last);
  r = call1(fn(3286), list, 0);
  note("data 0=%x last=%d", r, last);
  r = call1(fn(3286), list, 1);
  note("data 1=%x last=%d", r, last);
  r = call1(fn(3286), list, 9);
  note("data 9=%x last=%d", r, last);
  r = call1(fn(3286), list, -1);
  note("data -1=%x last=%d", r, last);
  r = call(fn(6007), list, 8, s1);
  note("set param=%d last=%d", r, last);
  r = call(fn(6007), list, 8, s2);
  note("set subitem=%d last=%d", r, last);
  r = call(fn(6007), list, 8, s3);
  note("set missing=%d last=%d", r, last);
  r = call(fn(6007), list, 8, s4);
  note("set state=%d last=%d", r, last);
  r = call1(fn(3286), list, 0);
  note("data 0=%x last=%d", r, last);
}
static HWND make(char *name, DWORD style) {
  return CreateWindowA(name, "List", WS_CHILD | LVS_REPORT | style, 5, 5, 300,
                       200, top, (HMENU)7, app, NULL);
}

/* A CListCtrl as a program has it: CWnd's constructor and table, with
   the list's own message map. Or a plain CWnd. */
static DWORD tables[8][64], lists[8][64];
static DWORD *wrap(int n, HWND h, int plain) {
  DWORD *self = lists[n];
  int i;
  call0(fn(567), self);
  for (i = 0; i < 48; i++) tables[n][i] = ((DWORD *)self[0])[i];
  if (!plain) tables[n][12] = fn(3370);
  self[0] = p(tables[n]);
  note("subclassed=%d", call1(fn(6242), self, p(h)));
  return self;
}
static void map(void) {
  DWORD *m = (DWORD *)call0(fn(3370), NULL), *e;
  DWORD base = ((DWORD(WINAPI *)(void))m[0])();
  int i;
  note("== message map");
  note("exported map=%d", p(m) == fn(4243));
  note("base is CWnd's=%d last=%d", base == fn(4275), last);
  for (i = 0, e = (DWORD *)m[1]; i < 8; i++, e += 6) {
    note("entry msg=%x code=%x id=%d..%d signature=%d method=%d", e[0], e[1],
         e[2], e[3], e[4], e[5] != 0);
    if (!e[4]) break;
  }
}
static void controls(void) {
  static DWORD owner[2];
  DWORD *list;
  HWND h = make("ListRecorder", 0);
  char text[32];
  LVCOLUMNA c;
  LVITEMA t;
  int i, n;
  note("== messages");
  list = wrap(0, h, 0);
  list_calls(list);
  /* The message map's method asks for each image list and takes away
     those that a permanent object has. */
  held[0] = make_list(1);
  held[1] = make_list(2);
  from(held[0]);
  call0(fn(384), owner);
  call1(fn(1642), owner, p(held[1]));
  call0(fn(2446), list);
  note("== no subclass");
  h = make("ListRecorder", 0);
  call0(fn(567), list);
  call1(fn(1651), list, p(h));
  list_calls(list);
  call0(fn(2463), list);
  DestroyWindow(h);
  note("== list view");
  h = make(WC_LISTVIEWA, 0);
  list = wrap(0, h, 0);
  list_calls(list);
  n = Header_GetItemCount(ListView_GetHeader(h));
  note("columns=%d items=%d", n, ListView_GetItemCount(h));
  for (i = 0; i < n; i++) {
    c.mask = LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM;
    c.pszText = text;
    c.cchTextMax = 32;
    text[0] = 0;
    ListView_GetColumn(h, i, &c);
    note("column %d %s fmt=%x width=%d sub=%d", i, text, c.fmt & 3, c.cx,
         c.iSubItem);
  }
  for (i = 0; i < 2; i++) {
    t.mask = LVIF_TEXT | LVIF_PARAM | LVIF_IMAGE | LVIF_STATE;
    t.iItem = i;
    t.iSubItem = 0;
    t.stateMask = 0xffff;
    t.pszText = text;
    t.cchTextMax = 32;
    text[0] = 0;
    n = ListView_GetItem(h, &t);
    note("item %d=%d %s state=%x image=%d param=%x", i, n, text, t.state,
         t.iImage, t.lParam);
  }
  ListView_GetItemText(h, 1, 2, text, 32);
  note("item 1 sub 2 %s", text);
  call0(fn(2446), list);
}

/* Which image lists are left once a list view that uses them goes. */
static void teardown(char *name, int plain, int dtor, DWORD style) {
  static DWORD owned[4][2];
  HIMAGELIST h[6];
  HWND w = make(WC_LISTVIEWA, style);
  DWORD *list;
  int i;
  note("== %s", name);
  list = wrap(1, w, plain);
  for (i = 0; i < 6; i++) h[i] = make_list(i + 1);
  for (i = 0; i < 3; i++) {
    call0(fn(384), owned[i]);
    call1(fn(1642), owned[i], p(h[i]));
    ListView_SetImageList(w, h[i], i);
  }
  if (dtor) {
    call0(fn(693), list);
    note("dtor last=%d", last);
  } else {
    i = call0(fn(2446), list);
    note("destroy=%d last=%d", i, last);
  }
  note("window=%d hwnd=%x owned images=%d,%d,%d", IsWindow(w), list[8],
       ImageList_GetImageCount(h[0]), ImageList_GetImageCount(h[1]),
       ImageList_GetImageCount(h[2]));
  if (dtor) describe("after", list);
  /* Again with handles that no permanent object has. Two of them have a
     temporary one. */
  w = make(WC_LISTVIEWA, style);
  list = wrap(2, w, plain);
  from(h[3]);
  from(h[4]);
  for (i = 0; i < 3; i++) ListView_SetImageList(w, h[i + 3], i);
  if (dtor)
    call0(fn(693), list);
  else
    call0(fn(2446), list);
  note("window=%d bare images=%d,%d,%d", IsWindow(w),
       ImageList_GetImageCount(h[3]), ImageList_GetImageCount(h[4]),
       ImageList_GetImageCount(h[5]));
}

static DWORD WINAPI init(void) {
  WNDCLASSA wc = {0};
  DWORD list[64];
  InitCommonControls();
  wc.lpfnWndProc = recorder;
  wc.hInstance = app;
  wc.lpszClassName = "ListRecorder";
  RegisterClassA(&wc);
  top = CreateWindowA("STATIC", "Probe", WS_POPUP, 0, 0, 400, 300, 0, 0, app,
                      0);
  if (!top) ExitProcess(5);
  images();
  map();
  controls();
  teardown("list control destroyed", 0, 0, 0);
  teardown("list control's dtor", 0, 1, 0);
  teardown("shared image lists", 0, 0, LVS_SHAREIMAGELISTS);
  teardown("plain window destroyed", 1, 0, 0);
  note("== dtor without a window");
  call0(fn(567), list);
  call0(fn(693), list);
  note("last=%d hwnd=%x", last, list[8]);
  describe("after", list);
  note("done");
  return FALSE;
}

void start(void) {
  DWORD i, n;
  char cmd[] = "prb", path[MAX_PATH];
  mfc = LoadLibraryA("MFC42.DLL");
  app = GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0,
                     NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  WriteFile(file, path, lstrlenA(path), &n, NULL);
  WriteFile(file, "\r\n", 2, &n, NULL);
  i = 0;
  call(fn(561), object, 1, &i);
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = (DWORD)init;
  object[0] = (DWORD)methods;
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
