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

static DWORD *wrapper(HGDIOBJ h) {
  return ((DWORD *(WINAPI *)(HGDIOBJ))fn(2860))(h);
}
static DWORD *choose(DWORD *dc,DWORD *pal,BOOL back) {
  DWORD proc=fn(5791),before,after;
  DWORD *previous;
  SetLastError(4242);
  __asm {
    mov before,esp
    push back
    push pal
    mov ecx,dc
    call proc
    mov previous,eax
    mov after,esp
  }
  last=GetLastError();
  if (before!=after) ExitProcess(5);
  return previous;
}
static void detach(DWORD kind,HGDIOBJ h) {
  DWORD bound[2]={0,0},*first,*later,result,err;
  if (!h || !(first=wrapper(h))) ExitProcess(6);
  if (!one(1641,bound,h) || wrapper(h)!=bound) ExitProcess(7);
  result=zero(2452,bound);
  err=last;
  later=wrapper(h);
  line("kind=%u handle=%d clear=%d temp=%d live=%d last=%u",kind,
       result==(DWORD)h,!bound[1],later==first,GetObjectType(h)==kind,err);
  result=zero(2452,bound);
  line("empty=%d last=%u",!result,last);
  if (!one(1641,bound,h) || !zero(2414,bound)) ExitProcess(8);
}
static HPALETTE color(BYTE r) {
  LOGPALETTE p={0x300,1,{{0,22,33,0}}};
  p.palPalEntry[0].peRed=r;
  return CreatePalette(&p);
}
static void palette(int mode) {
  HDC a=CreateCompatibleDC(NULL),b=CreateCompatibleDC(NULL);
  HPALETTE chosen=color(40),other=color(50),stock;
  DWORD dc[4],bound[2]={0,0},*first,*prev,*again,err;
  if (!a || !b || !chosen || !other) ExitProcess(9);
  stock=SelectPalette(b,other,TRUE);
  if (!stock || !one(1641,bound,chosen) || !zero(323,dc) || !one(1640,dc,a))
    ExitProcess(10);
  if (mode==1) dc[2]=(DWORD)b;
  if (mode==2) dc[2]=0;
  if (mode==3) dc[1]=0;
  first=choose(dc,bound,FALSE);
  err=last;
  line("mode=%d fgStock=%d fgOther=%d draw=%d attr=%d last=%u",mode,
       first==wrapper(stock),first==wrapper(other),
       GetCurrentObject(a,OBJ_PAL)==chosen,GetCurrentObject(b,OBJ_PAL)==chosen,err);
  if (first) {
    prev=choose(dc,first,TRUE);
    err=last;
    line("bgBound=%d drawStock=%d attrOther=%d last=%u",prev==bound,
         GetCurrentObject(a,OBJ_PAL)==stock,GetCurrentObject(b,OBJ_PAL)==other,err);
    again=choose(dc,bound,FALSE);
    line("repeat=%d last=%u",again==first,last);
  }
  dc[1]=dc[2]=(DWORD)a;
  zero(2450,dc);
  zero(640,dc);
  DeleteDC(a);
  DeleteDC(b);
  if (zero(2452,bound)!=(DWORD)chosen) ExitProcess(11);
  DeleteObject(chosen);
  DeleteObject(other);
}
static void temporary(int shadow) {
  HGDIOBJ h=CreateBitmap(4,4,1,1,NULL);
  DWORD bound[2]={0,0},*first,*later,result,err,empty;
  if (!h || !(first=wrapper(h))) ExitProcess(12);
  if (shadow && (!one(1641,bound,h) || wrapper(h)!=bound)) ExitProcess(13);
  result=zero(2452,first);
  err=last;
  empty=!first[1];
  later=wrapper(h);
  line("shadow=%d handle=%d clear=%d same=%d field=%d bound=%d last=%u",
       shadow,result==(DWORD)h,empty,first==later,later && later[1]==(DWORD)h,
       later==bound,err);
  if (shadow) zero(2452,bound);
  DeleteObject(h);
}
static void lifetime(void) {
  HDC a=CreateCompatibleDC(NULL);
  HPALETTE h=color(44);
  DWORD dc[4],bound[2]={0,0},*prev,err;
  if (!a || !h || !zero(323,dc) || !one(1640,dc,a) || !one(1641,bound,h))
    ExitProcess(14);
  if (zero(2452,bound)!=(DWORD)h) ExitProcess(15);
  prev=choose(dc,bound,FALSE);
  err=last;
  line("empty palette null=%d stock=%d last=%u",!prev,
       GetCurrentObject(a,OBJ_PAL)==GetStockObject(DEFAULT_PALETTE),err);
  if (!one(1641,bound,h) || !DeleteDC(a)) ExitProcess(16);
  prev=choose(dc,bound,FALSE);
  line("closed null=%d last=%u",!prev,last);
  zero(2450,dc);
  zero(640,dc);
  zero(2414,bound);
}
static int present(HDC a,BYTE r) {
  PALETTEENTRY entries[256];
  UINT i,n=GetSystemPaletteEntries(a,0,256,entries);
  for (i=0;i<n;i++) {
    if (entries[i].peRed==r && entries[i].peGreen==22 && entries[i].peBlue==33)
      return 1;
  }
  return 0;
}
static HPALETTE full_palette(void) {
  static struct {
    WORD version,count;
    PALETTEENTRY e[236];
  } p;
  int i;
  p.version=0x300;
  p.count=236;
  for (i=0;i<236;i++) {
    p.e[i].peRed=(BYTE)i;
    p.e[i].peGreen=61;
    p.e[i].peBlue=17;
    p.e[i].peFlags=PC_NOCOLLAPSE;
  }
  return CreatePalette((LOGPALETTE *)&p);
}
static void stock_pen(void) {
  HGDIOBJ h=GetStockObject(BLACK_PEN);
  DWORD *first,*later,clear;
  if (!h || !(first=wrapper(h)) || first[1]!=(DWORD)h) ExitProcess(32);
  zero(2414,first);
  clear=!first[1];
  later=wrapper(h);
  line("stock pen clear=%d live=%d same=%d field=%d",clear,
       GetObjectType(h)==OBJ_PEN,first==later,later && later[1]==(DWORD)h);
}
static void temp_bitmap(void) {
  HDC a=CreateCompatibleDC(NULL);
  HBITMAP h=CreateBitmap(4,4,1,1,NULL);
  DWORD *first,*later,result,empty;
  HGDIOBJ original;
  if (!a || !h || !(original=SelectObject(a,h))) ExitProcess(29);
  if (!(first=wrapper(h))) ExitProcess(30);
  result=zero(2452,first);
  empty=!first[1];
  later=((DWORD *(WINAPI *)(HDC,HGDIOBJ))fn(5785))(a,original);
  line("bitmap temp handle=%d clear=%d same=%d field=%d restored=%d",
       result==(DWORD)h,empty,later==first,later && later[1]==(DWORD)h,
       GetCurrentObject(a,OBJ_BITMAP)==original);
  DeleteDC(a);
  DeleteObject(h);
}
static void temp_palette(void) {
  DWORD dc[4],bound[2]={0,0},*first,*later,result,empty;
  HDC a=CreateCompatibleDC(NULL);
  HPALETTE h=color(37),other=color(38),stock;
  if (!a || !h || !other || !zero(323,dc) || !one(1640,dc,a))
    ExitProcess(21);
  stock=SelectPalette(a,h,FALSE);
  if (!stock || !one(1641,bound,other) || !(first=wrapper(h))) ExitProcess(22);
  result=zero(2452,first);
  empty=!first[1];
  later=choose(dc,bound,FALSE);
  line("palette temp handle=%d clear=%d same=%d field=%d last=%u",
       result==(DWORD)h,empty,later==first,later && later[1]==(DWORD)h,last);
  SelectPalette(a,stock,TRUE);
  zero(2450,dc);
  zero(640,dc);
  DeleteDC(a);
  DeleteObject(h);
  zero(2414,bound);
}

static HWND subject;
static DWORD changes;
static LRESULT CALLBACK observe(HWND w,UINT msg,WPARAM wp,LPARAM lp) {
  if (msg==WM_PALETTECHANGED && subject && (HWND)wp==subject) changes++;
  return DefWindowProcA(w,msg,wp,lp);
}
static void message_control(void) {
  static WNDCLASSA wc;
  HWND listener;
  int i;
  wc.lpfnWndProc=observe;
  wc.hInstance=GetModuleHandleA(NULL);
  wc.lpszClassName="TestPalette";
  if (!RegisterClassA(&wc)) ExitProcess(23);
  listener=CreateWindowA(wc.lpszClassName,"Listener",WS_VISIBLE|WS_POPUP,0,0,60,30,
                         NULL,NULL,wc.hInstance,NULL);
  if (!listener) ExitProcess(24);
  for (i=0;i<4;i++) {
    DWORD dc[4],bound[2]={0,0},*old=NULL,err,selected;
    HDC a;
    HPALETTE h=color(45);
    subject=CreateWindowA("STATIC","Subject",WS_VISIBLE|WS_POPUP,0,0,60,30,
                          NULL,NULL,wc.hInstance,NULL);
    if (!subject || !h) ExitProcess(25);
    SetForegroundWindow(subject);
    a=GetDC(subject);
    if (!a || GetForegroundWindow()!=subject || !zero(323,dc) ||
        !one(1640,dc,a) || !one(1641,bound,h)) ExitProcess(26);
    if (i==1 && zero(2452,bound)!=(DWORD)h) ExitProcess(27);
    SetForegroundWindow(subject);
    changes=0;
    if (i==3 && !DeleteObject(h)) ExitProcess(31);
    if (i) old=choose(dc,bound,FALSE);
    err=i ? last : 0;
    selected=GetCurrentObject(a,OBJ_PAL)==h;
    zero(2450,dc);
    zero(640,dc);
    ReleaseDC(subject,a);
    if (GetForegroundWindow()!=subject) ExitProcess(28);
    ShowWindow(subject,SW_MINIMIZE);
    {
      MSG msg;
      while (PeekMessageA(&msg,listener,WM_PALETTECHANGED,WM_PALETTECHANGED,
                          PM_REMOVE)) DispatchMessageA(&msg);
    }
    line("request=%d returned=%d selected=%d last=%u changed=%u",
         i,!!old,selected,err,changes);
    DestroyWindow(subject);
    subject=NULL;
    if (i!=1) zero(2452,bound);
    if (i!=3) DeleteObject(h);
  }
  DestroyWindow(listener);
}
static void window_palette(void) {
  static DEVMODEA dm;
  DWORD dc[4],bound[2]={0,0},*old;
  HWND w;
  HDC a;
  int i,before;
  dm.dmSize=sizeof(dm);
  dm.dmDriverExtra=0;
  if (!EnumDisplaySettingsA(NULL,ENUM_CURRENT_SETTINGS,&dm)) return;
  if (dm.dmBitsPerPel!=8) {
    dm.dmBitsPerPel=8;
    dm.dmFields=DM_BITSPERPEL;
    if (ChangeDisplaySettingsA(&dm,CDS_FULLSCREEN)!=DISP_CHANGE_SUCCESSFUL)
      return;
  }
  message_control();
  w=CreateWindowA("STATIC","Palette",WS_VISIBLE|WS_POPUP,10,10,80,40,
                  NULL,NULL,GetModuleHandleA(NULL),NULL);
  if (!w) return;
  SetForegroundWindow(w);
  a=GetDC(w);
  if (a && GetDeviceCaps(a,BITSPIXEL)==8 && GetForegroundWindow()==w) {
    if (!zero(323,dc) || !one(1640,dc,a)) ExitProcess(17);
    for (i=0;i<2;i++) {
      BYTE r=(BYTE)(143+i);
      HPALETTE h=color(r),full=full_palette(),stock;
      if (!h || !one(1641,bound,h)) ExitProcess(18);
      if (!full || !(stock=SelectPalette(a,full,FALSE))) ExitProcess(20);
      RealizePalette(a);
      before=present(a,r);
      old=choose(dc,bound,i);
      if (!old) ExitProcess(19);
      RealizePalette(a);
      line("window back=%d before=%d after=%d",i,before,present(a,r));
      SelectPalette(a,stock,TRUE);
      DeleteObject(full);
      zero(2414,bound);
    }
    zero(2450,dc);
    zero(640,dc);
  }
  if (a) ReleaseDC(w,a);
  DestroyWindow(w);
  ChangeDisplaySettingsA(NULL,0);
}
void start(void) {
  char path[MAX_PATH];
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(2);
  line("loaded=%s",path);
  stock_pen();
  detach(OBJ_BITMAP,CreateBitmap(4,4,1,1,NULL));
  detach(OBJ_PAL,color(11));
  palette(0);
  palette(1);
  palette(2);
  palette(3);
  temporary(0);
  temporary(1);
  lifetime();
  temp_bitmap();
  temp_palette();
  window_palette();
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
