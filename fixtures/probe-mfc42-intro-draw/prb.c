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
  DWORD result=(DWORD)GetProcAddress(mfc,MAKEINTRESOURCEA(ord));
  if (!result) ExitProcess(3);
  return result;
}
static DWORD last;
static DWORD call(DWORD proc,void *obj,int count,DWORD arg) {
  DWORD before,after,result;
  SetLastError(4242);
  __asm {
    mov before,esp
    cmp count,0
    je invoke_method
    push arg
  invoke_method:
    mov ecx,obj
    call proc
    mov result,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(4);
  return result;
}
#define zero(n,x) call(fn(n),x,0,0)
#define one(n,x,a) call(fn(n),x,1,(DWORD)(a))

static void rect(int left,int top,int right,int bottom) {
  RECT r={left,top,right,bottom};
  zero(4317,&r);
  line("rect=%d,%d,%d,%d last=%u",r.left,r.top,r.right,r.bottom,last);
}

static void draw(int mode) {
  HDC a=CreateCompatibleDC(NULL), b=CreateCompatibleDC(NULL);
  DWORD font,prior;
  DWORD dc[4],brush[2],*table,ret,err,level,inner,klass;
  LOGBRUSH lb;
  HGDIOBJ original;
  if (!a || !b || zero(323,dc)!=(DWORD)dc || !one(1640,dc,a))
    ExitProcess(5);
  table=(DWORD *)dc[0];
  if (mode==1) dc[2]=(DWORD)b;
  if (mode==2) dc[2]=0;
  line("mode=%d saveSlot=%d restoreSlot=%d",mode,
       table[9]==fn(5736),table[10]==fn(5678));
  original=GetCurrentObject(a,OBJ_BRUSH);
  SetBkMode(a,OPAQUE);
  SetBkMode(b,OPAQUE);
  SetTextColor(a,RGB(1,2,3));
  SetTextColor(b,RGB(4,5,6));
  SetBkColor(a,RGB(9,8,7));
  SetBkColor(b,RGB(6,5,4));
  level=zero(5736,dc);
  line("save=%d last=%u",level,last);
  one(5875,dc,TRANSPARENT);
  ret=one(283,brush,RGB(17,34,51));
  err=last;
  if (!brush[1] || !GetObjectA((HGDIOBJ)brush[1],sizeof(lb),&lb))
    ExitProcess(6);
  klass=call(*(DWORD *)brush[0],brush,0,0);
  line("brush=self%d solid%d color%d map%d classGdi%d size%u last=%u",
       ret==(DWORD)brush,lb.lbStyle==BS_SOLID,lb.lbColor==RGB(17,34,51),
       ((DWORD (WINAPI *)(DWORD))fn(2860))(brush[1])==(DWORD)brush,
       klass==fn(1843),((DWORD *)klass)[1],err);
  line("class brush=%d schema=%u factory=%d base=%d",
       klass==fn(1794),((DWORD *)klass)[2],!!((DWORD *)klass)[3],
       ((DWORD (__cdecl *)(void))((DWORD *)klass)[4])()==fn(1843));
  if (!SelectObject(a,(HGDIOBJ)brush[1])) ExitProcess(7);
  font=((DWORD (WINAPI *)(DWORD))fn(2860))((DWORD)GetStockObject(ANSI_VAR_FONT));
  prior=call(table[12],dc,1,font);
  line("font=%d previous=%d",GetCurrentObject(a,OBJ_FONT)==GetStockObject(ANSI_VAR_FONT),!!prior);
  call(table[14],dc,1,RGB(22,33,44));
  call(table[13],dc,1,RGB(44,55,66));
  line("changed=%d,%d",GetTextColor(a)==RGB(22,33,44),
       GetTextColor(b)==RGB(22,33,44));
  inner=zero(5736,dc);
  line("inner=%d last=%u",inner,last);
  SetBkMode(a,OPAQUE);
  SetBkMode(b,OPAQUE);
  if (mode==2) {
    ret=zero(5736,dc);
    line("third=%d",ret);
    ret=one(5678,dc,-1);
    line("third pop=%d",ret);
  }
  ret=one(5678,dc,-1);
  line("pop=%d last=%u transparent=%d,%d",ret,last,
       GetBkMode(a)==TRANSPARENT,GetBkMode(b)==TRANSPARENT);
  ret=one(5678,dc,level);
  line("restore=%d last=%u brush=%d text=%d,%d bk=%d,%d opaque=%d,%d",
       ret,last,GetCurrentObject(a,OBJ_BRUSH)==original,
       GetTextColor(a)==RGB(1,2,3),GetTextColor(b)==RGB(4,5,6),
       GetBkColor(a)==RGB(9,8,7),GetBkColor(b)==RGB(6,5,4),
       GetBkMode(a)==OPAQUE,GetBkMode(b)==OPAQUE);
  SelectObject(a,original);
  ret=zero(2414,brush);
  line("delete=%d cleared=%d",ret,brush[1]==0);
  if (mode==2) {
    zero(5736,dc);
    zero(5736,dc);
    zero(5736,dc);
    ret=one(5678,dc,-2);
    line("output relative=%d",ret);
    one(5678,dc,-1);
  }
  dc[2]=dc[1];
  zero(2450,dc);
  zero(640,dc);
  DeleteDC(b);
  DeleteDC(a);
}

static DWORD *allocate(void) {
  DWORD *p=((DWORD *(__cdecl *)(DWORD))fn(823))(8);
  if (!p) ExitProcess(8);
  return p;
}

static void release(DWORD *p) {
  ((void (__cdecl *)(DWORD *))fn(825))(p);
}

static void destroy(int flag) {
  DWORD dc[4],*obj=allocate(),*control=allocate(),*again;
  DWORD ret,h,err;
  zero(323,dc);
  zero(640,dc);
  if (one(283,obj,RGB(12,13,14))!=(DWORD)obj || !(h=obj[1])) ExitProcess(9);
  ret=call(((DWORD *)obj[0])[1],obj,1,flag);
  err=last;
  again=allocate();
  line("destroy=%d self=%d control=%d reused=%d live=%d last=%u",flag,
       ret==(DWORD)obj,control!=obj,again==obj,!!GetObjectType((HGDIOBJ)h),err);
  if (!flag) {
    line("final table=%d cleared=%d",obj[0]==dc[0],!obj[1]);
    release(obj);
  }
  release(again);
  release(control);
}

static void stacks(int only) {
  HDC a=CreateCompatibleDC(NULL),b=CreateCompatibleDC(NULL);
  DWORD dc[4],level,err,ok;
  if (!a || !b || zero(323,dc)!=(DWORD)dc) ExitProcess(10);
  dc[1]=only ? 0 : (DWORD)a;
  dc[2]=(DWORD)b;
  if (!SaveDC(b)) ExitProcess(11);
  level=zero(5736,dc);
  err=last;
  SetTextColor(a,RGB(1,2,3));
  SetTextColor(b,RGB(1,2,3));
  ok=one(5678,dc,-1);
  line("attributeOnly=%d save=%d last=%u pop=%d last=%u restored=%d,%d",
       only,level,err,ok,last,GetTextColor(a)==0,GetTextColor(b)==0);
  line("depth=%d,%d",SaveDC(a),SaveDC(b));
  dc[1]=dc[2]=0;
  zero(640,dc);
  DeleteDC(b);
  DeleteDC(a);
}

static void asymmetric(int output,int attr,int level) {
  HDC a=CreateCompatibleDC(NULL),b=CreateCompatibleDC(NULL);
  DWORD dc[4],ok,err;
  int i;
  if (!a || !b || zero(323,dc)!=(DWORD)dc) ExitProcess(13);
  dc[1]=(DWORD)a;
  dc[2]=(DWORD)b;
  for (i=0;i<output;i++) if (!SaveDC(a)) ExitProcess(14);
  for (i=0;i<attr;i++) if (!SaveDC(b)) ExitProcess(14);
  SetTextColor(a,RGB(1,2,3));
  SetTextColor(b,RGB(1,2,3));
  ok=one(5678,dc,level);
  err=last;
  line("split=%d,%d at=%d ret=%d last=%u restored=%d,%d next=%d,%d",
       output,attr,level,ok,err,GetTextColor(a)==0,GetTextColor(b)==0,
       SaveDC(a),SaveDC(b));
  dc[1]=dc[2]=0;
  zero(640,dc);
  DeleteDC(b);
  DeleteDC(a);
}

static void brush_state(int selected) {
  HDC a=CreateCompatibleDC(NULL);
  DWORD obj[2],h,ret,err;
  HGDIOBJ old=NULL;
  if (!a || !one(283,obj,RGB(7,8,9))) ExitProcess(15);
  h=obj[1];
  if (selected) {
    if (((DWORD (WINAPI *)(DWORD))fn(2860))(h)!=(DWORD)obj) ExitProcess(29);
    old=SelectObject(a,(HGDIOBJ)h);
    if (!old) ExitProcess(16);
    if (selected==2 && (!SaveDC(a) || !SelectObject(a,old))) ExitProcess(27);
  } else if (!zero(2414,obj)) ExitProcess(17);
  ret=call(((DWORD *)obj[0])[1],obj,1,0);
  err=last;
  if (selected==2 && !RestoreDC(a,-1)) ExitProcess(28);
  line("selected=%d self=%d clear=%d last=%u current=%d",selected,
       ret==(DWORD)obj,!obj[1],err,GetCurrentObject(a,OBJ_BRUSH)==(HGDIOBJ)h);
  if (selected) {
    DWORD *wrapper=((DWORD *(WINAPI *)(DWORD))fn(2860))(h);
    if (!wrapper) ExitProcess(30);
    line("other wrapper=%d same brush=%d",wrapper!=obj,wrapper[1]==h);
    SelectObject(a,old);
  }
  line("after release type=%d",GetObjectType((HGDIOBJ)h));
  if (GetObjectType((HGDIOBJ)h)==OBJ_BRUSH) DeleteObject((HGDIOBJ)h);
  DeleteDC(a);
}

static void lifecycle(int closed) {
  HDC a=CreateCompatibleDC(NULL),b=CreateCompatibleDC(NULL);
  DWORD dc[4],ret,err,ok;
  if (!a || !b || zero(323,dc)!=(DWORD)dc) ExitProcess(24);
  if (closed) {
    dc[1]=(DWORD)a;
    dc[2]=(DWORD)b;
    if (!SaveDC(a) || !SaveDC(b)) ExitProcess(25);
    if (!DeleteDC(closed==1 ? a : b)) ExitProcess(26);
  }
  ret=zero(5736,dc);
  err=last;
  ok=one(5678,dc,-1);
  if (closed) {
    line("closed=%d save=%d last=%u pop=%d last=%u next=%d",
         closed,ret,err,ok,last,SaveDC(closed==1 ? b : a));
  } else {
    line("fresh zero=%d last=%u pop=%d last=%u",ret==0,err,ok,last);
  }
  dc[1]=dc[2]=0;
  zero(640,dc);
  if (closed!=1) DeleteDC(a);
  if (closed!=2) DeleteDC(b);
}

static void levels(int level,int screen,HWND w) {
  DWORD obj[4],ok,err;
  HDC dc;
  if (screen==0) dc=CreateCompatibleDC(NULL);
  else if (screen==1) dc=GetDC(NULL);
  else if (screen==2) dc=GetDC(w);
  else if (screen==3) dc=CreateDCA("DISPLAY",NULL,NULL,NULL);
  else dc=CreateICA("DISPLAY",NULL,NULL,NULL);
  if (!dc || zero(323,obj)!=(DWORD)obj || !SaveDC(dc)) ExitProcess(12);
  obj[1]=(DWORD)dc;
  SetTextColor(dc,RGB(10,20,30));
  if (!SaveDC(dc)) ExitProcess(12);
  SetTextColor(dc,RGB(1,2,3));
  ok=one(5678,obj,level);
  err=last;
  line("dc=%d level=%d ret=%d last=%u same=%d first=%d next=%d",
       screen,level,ok,err,GetTextColor(dc)==RGB(1,2,3),
       GetTextColor(dc)==0,SaveDC(dc));
  obj[1]=0;
  zero(640,obj);
  if (screen==1 || screen==2) {
    RestoreDC(dc,1);
    ReleaseDC(screen==1 ? NULL : w,dc);
  } else DeleteDC(dc);
}

static void slots(char *name,DWORD *obj) {
  DWORD *table;
  if (!obj || !obj[1]) ExitProcess(18);
  table=(DWORD *)obj[0];
  line("%s save=%d restore=%d",name,table[9]==fn(5736),table[10]==fn(5678));
}

static int painted;
static LRESULT CALLBACK paint(HWND w,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_PAINT) {
    DWORD obj[21];
    DWORD owner=((DWORD (WINAPI *)(HWND))fn(2864))(w);
    if (!owner || !one(470,obj,owner)) ExitProcess(19);
    if (!painted) slots("paint",obj);
    zero(755,obj);
    painted=1;
    return 0;
  }
  return DefWindowProcA(w,msg,wp,lp);
}

static void derived(void) {
  WNDCLASSA wc={0};
  HWND w;
  DWORD obj[5],owner;
  int i;
  HDC a=CreateCompatibleDC(NULL);
  slots("temp",((DWORD *(WINAPI *)(HDC))fn(2859))(a));
  DeleteDC(a);
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="TestPaint";
  wc.lpfnWndProc=paint;
  if (!RegisterClassA(&wc)) ExitProcess(20);
  w=CreateWindowA("TestPaint","",WS_POPUP,0,0,32,32,NULL,NULL,wc.hInstance,NULL);
  if (!w) ExitProcess(21);
  owner=((DWORD (WINAPI *)(HWND))fn(2864))(w);
  if (!owner || !one(289,obj,owner)) ExitProcess(22);
  slots("client",obj);
  zero(613,obj);
  ShowWindow(w,SW_SHOWNOACTIVATE);
  InvalidateRect(w,NULL,FALSE);
  UpdateWindow(w);
  if (!painted) ExitProcess(23);
  for (i=0;i<5;i++) {
    levels(2,i,w);
    levels(0,i,w);
    levels(3,i,w);
    levels(-3,i,w);
    levels(-4,i,w);
    levels(-1,i,w);
  }
  DestroyWindow(w);
}

void start(void) {
  char path[MAX_PATH];
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || file==INVALID_HANDLE_VALUE) ExitProcess(1);
  GetModuleFileNameA(mfc,path,MAX_PATH);
  line("loaded=%s",path);
  rect(-7,-8,2,4);
  rect(4,-3,-5,2);
  rect(-2,9,1,-5);
  rect(3,12,-7,-9);
  rect(6,-2,6,-2);
  draw(0);
  draw(1);
  draw(2);
  destroy(0);
  destroy(1);
  stacks(0);
  stacks(1);
  lifecycle(0);
  lifecycle(1);
  lifecycle(2);
  asymmetric(2,2,0);
  asymmetric(1,2,2);
  asymmetric(2,1,2);
  asymmetric(0,1,-1);
  asymmetric(1,0,-1);
  brush_state(0);
  brush_state(1);
  brush_state(2);
  derived();
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
