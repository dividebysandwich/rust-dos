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
static int paint,reject,watch;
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
  if (cls[3]) {
    DWORD *made=(DWORD *)zero(2233,cls);
    line("created=%d same=%d empty=%d",!!made,made && made[0]==obj[0],
         made && !made[1] && (!dc || !made[2]));
  }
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
  if (msg==WM_CREATE && reject && self==child) return (DWORD)-1;
  if (watch && self==child) {
    if (msg==WM_STYLECHANGING || msg==WM_STYLECHANGED)
      line("style msg=%u old=%u new=%u",msg,((STYLESTRUCT *)l)->styleOld,
           ((STYLESTRUCT *)l)->styleNew);
    if (msg==WM_WINDOWPOSCHANGING)
      line("position flags=%x",((WINDOWPOS *)l)->flags);
  }
  if (msg==WM_CREATE && self==top && create(child,1)) {
    RECT box;
    one(1768,child,top);
    GetWindowRect((HWND)child[8],&box);
    MapWindowPoints(NULL,window,(POINT *)&box,2);
    line("nested center=%d,%d",box.left,box.top);
    MoveWindow((HWND)child[8],5,7,60,40,FALSE);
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
  line("before lookup draw=%d attr=%d",!!dc[1],!!dc[2]);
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
    {
      HDC second=CreateCompatibleDC(NULL);
      SetBkMode(second,OPAQUE);
      base[2]=ptr(second);
      result=one(5875,base,TRANSPARENT);
      line("split old=%u draw=%u attr=%u",result,GetBkMode(mem),GetBkMode(second));
      SetBkMode(mem,OPAQUE);
      result=one(5875,base,TRANSPARENT);
      line("split old=%u draw=%u attr=%u",result,GetBkMode(mem),GetBkMode(second));
      base[2]=ptr(mem);
      DeleteDC(second);
    }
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
static void attachments(void) {
  DWORD first[4]={0},second[4]={0},result;
  HDC mem=CreateCompatibleDC(NULL);
  HBRUSH brush=CreateSolidBrush(0);
  zero(323,first);
  zero(323,second);
  line("null dc=%u",one(1640,first,0));
  one(1640,first,mem);
  result=one(1640,second,mem);
  line("duplicate dc=%u lookup second=%d",result,
       one(2859,NULL,mem)==ptr(second));
  line("dc both=%d,%d",first[1]==ptr(mem),second[1]==ptr(mem));
  result=zero(2450,first);
  line("old detached=%d first=%d second=%d mapped=%d",result==ptr(mem),
       !!first[1],second[1]==ptr(mem),one(2859,NULL,mem)==ptr(second));
  result=one(2859,NULL,mem);
  line("dc lookup=%d first=%d second=%d",!!result,result==ptr(first),
       result==ptr(second));
  if (second[1]) zero(2450,second);
  DeleteDC(mem);
  first[0]=second[0]=0;
  line("null gdi=%u",one(1641,first,0));
  one(1641,first,brush);
  result=one(1641,second,brush);
  line("duplicate gdi=%u lookup second=%d",result,
       one(2860,NULL,brush)==ptr(second));
  line("gdi both=%d,%d",first[1]==ptr(brush),second[1]==ptr(brush));
  result=zero(2414,first);
  line("old deleted=%d first=%d second=%d",!!result,!!first[1],
       second[1]==ptr(brush));
  // Look up the numeric map key only. Never dereference the result.
  result=one(2860,NULL,brush);
  line("gdi lookup=%d first=%d second=%d",!!result,result==ptr(first),
       result==ptr(second));
}
static void idle_maps(void) {
  HWND w=(HWND)top[8], sub[4];
  HDC mem[4];
  HBRUSH brush[4];
  DWORD a[4],b[4],c[4],i,pass,aw,ad,ag;
  for (i=0;i<4;i++) {
    sub[i]=CreateWindowExA(0,"STATIC","child",WS_CHILD,1,1,20,20,
        w,(HMENU)(200+i),GetModuleHandleA(NULL),0);
    mem[i]=CreateCompatibleDC(NULL);
    brush[i]=CreateSolidBrush(i);
    a[i]=one(2864,NULL,sub[i]);
    b[i]=one(2859,NULL,mem[i]);
    c[i]=one(2860,NULL,brush[i]);
  }
  for (pass=0;pass<2;pass++) {
    one(4698,app,pass);
    aw=ad=ag=0;
    for (i=0;i<4;i++) {
      DWORD k=(i+1)%4;
      aw+=one(2864,NULL,sub[k])==a[k];
      ad+=one(2859,NULL,mem[k])==b[k];
      ag+=one(2860,NULL,brush[k])==c[k];
    }
    line("idle=%u all same=%d,%d,%d permanent=%d",pass,
         aw==4,ad==4,ag==4,one(2864,NULL,w)==ptr(top));
  }
  for (i=0;i<4;i++) {
    DestroyWindow(sub[i]);
    DeleteDC(mem[i]);
    DeleteObject(brush[i]);
  }
}
static void centers(void) {
  HWND frame=CreateWindowExA(0,"STATIC","frame",WS_POPUP|WS_CAPTION,
       60,50,320,220,NULL,NULL,GetModuleHandleA(NULL),0);
  HWND peer=CreateWindowExA(0,"STATIC","peer",WS_CHILD|WS_BORDER,
       40,20,120,100,frame,(HMENU)83,GetModuleHandleA(NULL),0);
  HWND sub=CreateWindowExA(0,"STATIC","sub",WS_CHILD,1,1,60,40,
       frame,(HMENU)82,GetModuleHandleA(NULL),0);
  DWORD *parent=(DWORD *)one(2864,NULL,frame);
  DWORD *other=(DWORD *)one(2864,NULL,peer);
  RECT r,bounds,area;
  int i;
  one(6242,child,sub);
  GetClientRect(frame,&bounds);
  for (i=0;i<4;i++) {
    MoveWindow(sub,3,7,60,40,FALSE);
    if (i==3) MoveWindow(peer,-80,-70,120,100,FALSE);
    one(1768,child,i==0?NULL:i==1?parent:other);
    GetWindowRect(sub,&r);
    MapWindowPoints(NULL,frame,(POINT *)&r,2);
    if (i<2) line("framed=%d client=%d",i,
         r.left==(bounds.right-60)/2 && r.top==(bounds.bottom-40)/2);
    else line("peer=%d left=%d top=%d",i,r.left,r.top);
  }
  DestroyWindow(frame);
  MoveWindow((HWND)top[8],5,7,240,160,FALSE);
  one(1768,top,NULL);
  GetWindowRect((HWND)top[8],&r);
  SystemParametersInfoA(SPI_GETWORKAREA,0,&area,0);
  line("default popup work center=%d",
       r.left==(area.right+area.left-240)/2 &&
       r.top==(area.bottom+area.top-160)/2);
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
  line("initial style=%u",GetWindowLongA(sub,GWL_EXSTYLE));
  watch=1;
  value=call(4287,child,3,0,32,0);
  line("style=%d changed=%d repeat=%d",!!(GetWindowLongA(sub,GWL_EXSTYLE)&32),
       !!value,!!call(4287,child,3,0,32,0));
  value=call(4287,child,3,32,0,SWP_FRAMECHANGED);
  watch=0;
  line("removed=%d final=%u",!!value,GetWindowLongA(sub,GWL_EXSTYLE));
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
    reject=1;
    create(child,1);
    line("failed empty=%d child absent=%d",!child[8],!GetDlgItem((HWND)top[8],107));
    reject=0;
    wrappers();
    if (create(child,1)) DestroyWindow((HWND)child[8]);
    make_child();
    centers();
    idle_maps();
    attachments();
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
