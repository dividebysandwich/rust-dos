#include <windows.h>
static HANDLE file;
static HMODULE mfc;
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
static DWORD fn(WORD ord) {
  return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}
static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c) {
  DWORD target = fn(ord), saved, result, after;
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
  if (after != saved) line("unbalanced %d", ord);
  return result;
}
#define ptr(x) ((DWORD)(x))
#define zero(ord,obj) call(ord,obj,0,0,0,0)
#define one(ord,obj,x) call(ord,obj,1,ptr(x),0,0)
#define two(ord,obj,x,y) call(ord,obj,2,ptr(x),ptr(y),0)
static DWORD app[256], av[41], top[64], child[64], vt[48];
static char token, command[] = "probe argument";
static int paint;
static DWORD create(DWORD *self, int parent);
static void graphics(DWORD *obj,int dc) {
  DWORD *table=(DWORD *)obj[0], *cls;
  DWORD target;
  if (!table || !table[0]) {
    line("no graphics table");
    return;
  }
  target=table[0];
  __asm {
    mov ecx,obj
    call target
    mov cls,eax
  }
  line("class tempdc=%d tempgdi=%d client=%d paint=%d dc=%d",
       !lstrcmpA((char *)cls[0],"CTempDC"),
       !lstrcmpA((char *)cls[0],"CTempGdiObject"),
       !lstrcmpA((char *)cls[0],"CClientDC"),
       !lstrcmpA((char *)cls[0],"CPaintDC"),
       !lstrcmpA((char *)cls[0],"CDC"));
  line("size=%u schema=%u factory=%d",cls[1],cls[2],!!cls[3]);
  if (!dc) return;
  one(5875,obj,TRANSPARENT);
  line("transparent=%d",GetBkMode((HDC)obj[1])==TRANSPARENT);
}
static void check_dc(DWORD *self, int painting) {
  DWORD dc[48],r;
  int i;
  for (i=0;i<48;i++) dc[i]=0;
  r = one(painting ? 470 : 289,dc,self);
  line("paint=%d self=%d dc=%d equal=%d permanent=%d",painting,
       r==ptr(dc),!!dc[1],dc[1]==dc[2],one(2859,NULL,dc[1])==ptr(dc));
  for (i=3;i<32;i++) {
    if (dc[i]==self[8]) line("window offset=%d",i*4);
    if (dc[i]==dc[1]) line("hdc offset=%d",i*4);
  }
  graphics(dc,1);
  zero(painting ? 755 : 613,dc);
  line("released=%d", !dc[1] && !dc[2]);
}
static DWORD __fastcall wndproc(DWORD *self, DWORD unused,
                                UINT msg, WPARAM w, LPARAM l) {
  HWND window = (HWND)self[8];
  int index = self==top ? 1 : 2;
  DWORD r;
  if (msg==WM_NCCREATE || msg==WM_CREATE) {
    CREATESTRUCTA *cs=(CREATESTRUCTA *)l;
    line("window=%d msg=%u attached=%d token=%d parent=%d", index,msg,
         !!IsWindow(window),cs->lpCreateParams==&token,
         cs->hwndParent==(index==1 ? NULL : (HWND)top[8]));
  }
  if (msg==WM_CREATE && self==top && create(child,1)) {
    RECT box;
    one(1768,child,top);
    GetWindowRect((HWND)child[8],&box);
    MapWindowPoints(NULL,window,(POINT *)&box,2);
    line("nested center=%d,%d",box.left,box.top);
    one(1768,child,NULL);
    GetWindowRect((HWND)child[8],&box);
    MapWindowPoints(NULL,window,(POINT *)&box,2);
    line("default center=%d,%d",box.left,box.top);
    DestroyWindow((HWND)child[8]);
  }
  if (msg==WM_PAINT && paint && self==top) {
    paint=0;
    check_dc(self,1);
    return 0;
  }
  if (msg==WM_APP+1) return 93;
  if (msg==WM_GETTEXTLENGTH && w==0) {
    r = zero(2379,self);
    if (r==5) line("default=%u",r);
    return r;
  }
  r = call(6374,self,3,msg,w,l);
  if (msg==WM_NCDESTROY)
    line("window=%d detached=%d",index,self[8]==0);
  return r;
}
static DWORD create(DWORD *self, int parent) {
  RECT box = {20,30,260,190}, result;
  DWORD target = fn(parent ? 2152 : 6442), saved, value, after;
  char *cls = ((char *(WINAPI *)(UINT,HCURSOR,HBRUSH,HICON))fn(1233))(3,0,0,0);
  char *title = "Probe";
  HWND owner = (HWND)top[8], hwnd;
  __asm {
    mov saved,esp
    push offset token
    cmp parent,0
    jne childWindow
    push 0
    push 0
    lea eax,box
    push eax
    push 80000000h
    jmp common
  childWindow:
    push 107
    push owner
    push 40
    push 60
    push 12
    push 11
    push 40000000h
  common:
    push title
    push cls
    push 0
    mov ecx,self
    call target
    mov value,eax
    mov after,esp
    mov esp,saved
  }
  hwnd = (HWND)self[8];
  line("create=%u valid=%d balanced=%d",value,!!IsWindow(hwnd),saved==after);
  if (!IsWindow(hwnd)) return 0;
  GetWindowRect(hwnd,&result);
  if (parent) MapWindowPoints(NULL,owner,(POINT *)&result,2);
  line("rect=%d,%d,%d,%d id=%u reply=%d",
       result.left,result.top,result.right,result.bottom,
       GetDlgCtrlID(hwnd),SendMessageA(hwnd,WM_APP+1,0,0));
  SendMessageA(hwnd,WM_GETTEXTLENGTH,0,0);
  return 1;
}
static DWORD object[32], calls;
static void *WINAPI make(void) {
  ++calls;
  return object;
}
static void wrappers(void) {
  DWORD *dc, *desktop, *wrapped;
  DWORD rc[8]={0};
  HWND w=(HWND)top[8], sub;
  HDC hdc=GetWindowDC(w);
  RECT r, screen, area;
  DWORD result;
  dc=(DWORD *)one(2859,NULL,hdc);
  line("dc=%d same=%d draw=%d attr=%d null=%d", !!dc,
       ptr(dc)==one(2859,NULL,hdc),dc && dc[1]==ptr(hdc),
       dc && dc[2]==ptr(hdc), !one(2859,NULL,0));
  graphics(dc,1);
  result=zero(2450,dc);
  wrapped=(DWORD *)one(2859,NULL,hdc);
  line("temporary detached=%d same=%d draw=%d attr=%d",result==ptr(hdc),
       wrapped==dc,wrapped[1]==ptr(hdc),wrapped[2]==ptr(hdc));
  ReleaseDC(w,hdc);
  {
    HBRUSH brush=CreateSolidBrush(0);
    DWORD base[4];
    HDC mem=CreateCompatibleDC(NULL);
    graphics((DWORD *)one(2860,NULL,brush),0);
    DeleteObject(brush);
    zero(323,base);
    one(1640,base,mem);
    graphics(base,1);
    zero(2450,base);
    DeleteDC(mem);
  }
  wrapped=(DWORD *)one(2864,NULL,w);
  desktop=(DWORD *)one(2864,NULL,GetDesktopWindow());
  line("permanent=%d temporary=%d same=%d null=%d", wrapped==top,
       desktop && desktop[8]==ptr(GetDesktopWindow()),
       ptr(desktop)==one(2864,NULL,GetDesktopWindow()),!one(2864,NULL,0));
  one(1768,top,desktop);
  GetWindowRect(w,&r);
  GetWindowRect(GetDesktopWindow(),&screen);
  SystemParametersInfoA(SPI_GETWORKAREA,0,&area,0);
  line("screen center=%d work center=%d",
       r.left+r.right==screen.left+screen.right &&
       r.top+r.bottom==screen.top+screen.bottom,
       r.left+r.right==area.left+area.right &&
       r.top+r.bottom==area.top+area.bottom);
  rc[0]=ptr("Probe");
  rc[1]=sizeof object;
  rc[2]=0xffff;
  rc[3]=ptr(make);
  result=zero(2233,rc);
  line("factory=%d calls=%u", result==ptr(object),calls);
  rc[3]=0;
  line("no factory=%d",!zero(2233,rc));
  sub=CreateWindowExA(0,"STATIC","Probe",WS_CHILD,5,6,40,30,w,
                      (HMENU)108,GetModuleHandleA(NULL),0);
  result=one(6242,child,sub);
  line("subclass=%d attached=%d lookup=%d reply=%d",
       result,child[8]==ptr(sub),one(2864,NULL,sub)==ptr(child),
       SendMessageA(sub,WM_APP+1,0,0));
  result=one(6215,top,SW_SHOW);
  line("show was=%d now=%d",!!result,!!IsWindowVisible(w));
  check_dc(top,0);
  paint=1;
  InvalidateRect(w,NULL,TRUE);
  UpdateWindow(w);
  line("painted=%d invalid=%d",!paint,!!GetUpdateRect(w,NULL,FALSE));
  result=one(6215,child,SW_SHOW);
  line("child was=%d now=%d",!!result,!!IsWindowVisible(sub));
  result=one(6215,child,SW_HIDE);
  line("child was=%d now=%d",!!result,!!IsWindowVisible(sub));
  result=zero(6320,child);
  line("unsubclass=%d detached=%d old=%d",result==ptr(sub),!child[8],
       SendMessageA(sub,WM_APP+1,0,0)!=93);
  DestroyWindow(sub);
}
static void make_child(void) {
  DWORD target=fn(2124), saved, after, value;
  RECT r={10,10,110,40};
  char *cls="STATIC",*title="child";
  HWND sub;
  __asm {
    mov saved,esp
    push 0
    push 121
    push offset top
    lea eax,r
    push eax
    push 40000000h
    push title
    push cls
    mov ecx,offset child
    call target
    mov value,eax
    mov after,esp
    mov esp,saved
  }
  sub=(HWND)child[8];
  line("create child=%u id=%d parent=%d balanced=%d",value,
       GetDlgCtrlID(sub),GetParent(sub)==(HWND)top[8],saved==after);
  value=call(4287,child,3,0,32,0);
  line("style=%d changed=%d repeat=%d",!!(GetWindowLongA(sub,GWL_EXSTYLE)&32),
       !!value,!!call(4287,child,3,0,32,0));
  value=zero(2446,child);
  line("destroy=%d detached=%d valid=%d",!!value,!child[8],!!IsWindow(sub));
}
static DWORD __fastcall init(DWORD *self) {
  DWORD i;
  for (i=0;i<48;i++) {
    if (self[i]==ptr(command)) line("command offset=%u", i*4);
    if (self[i]==ptr(GetModuleHandleA(NULL))) line("instance offset=%u",i*4);
    if (self[i]==7) line("show offset=%u",i*4);
  }
  zero(567,top);
  zero(567,child);
  for (i=0;i<48;i++) vt[i]=((DWORD *)top[0])[i];
  line("window proc=%d", vt[40]==fn(6374));
  vt[40]=ptr(wndproc);
  top[0]=child[0]=ptr(vt);
  if (create(top,0)) {
    wrappers();
    if (create(child,1)) DestroyWindow((HWND)child[8]);
    make_child();
    DestroyWindow((HWND)top[8]);
  }
  zero(818,child);
  zero(818,top);
  return FALSE;
}
void start(void) {
  DWORD i;
  HMODULE exe = GetModuleHandleA(NULL);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  one(561,app,0);
  for (i=0;i<41;i++) av[i]=((DWORD *)app[0])[i];
  av[22]=ptr(init);
  app[0]=ptr(av);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(exe, 0, command, 7);
  zero(815,app);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
