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

static DWORD label(DWORD *dc, RECT *box, DWORD flags) {
  DWORD target=((DWORD *)dc[0])[28],saved,after,result;
  char *text="M";
  __asm {
    mov saved,esp
    push flags
    push box
    push 1
    push text
    mov ecx,dc
    call target
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  if (saved!=after) line("label stack changed");
  return result;
}
static void compare_label(DWORD *dc, HDC draw, HDC attr) {
  RECT box={1,1,79,39}, other;
  DWORD flags=DT_NOCLIP|DT_NOPREFIX;
  DWORD a,b,x,y,paint=0,measure=0;
  CopyRect(&other,&box);
  a=label(dc,&box,flags|DT_CALCRECT);
  b=DrawTextA(draw,"M",1,&other,flags|DT_CALCRECT);
  line("size positive=%d height=%d bounds=%d",!!a,a==b,EqualRect(&box,&other));
  if (dc[2]==ptr(attr)) {
    HFONT large=CreateFontA(-30,0,0,0,FW_NORMAL,0,0,0,ANSI_CHARSET,
                            0,0,0,0,"Arial");
    HGDIOBJ old=SelectObject(attr,large);
    RECT third;
    SetRect(&box,1,1,79,39);
    CopyRect(&third,&box);
    DrawTextA(attr,"M",1,&third,flags|DT_CALCRECT);
    a=label(dc,&box,flags|DT_CALCRECT);
    line("separate distinct=%d output=%d attribute=%d",
         !EqualRect(&other,&third),EqualRect(&box,&other),EqualRect(&box,&third));
    SelectObject(attr,old);
    DeleteObject(large);
  }
  SetRect(&box,1,1,79,39);
  a=label(dc,&box,flags);
  for (x=0;x<80;x++) for (y=0;y<40;y++) {
    if (GetPixel(draw,x,y)==RGB(255,255,255)) paint++;
    if (GetPixel(attr,x,y)==RGB(255,255,255)) measure++;
  }
  line("label positive=%d drawing=%d attr=%d",!!a,!!paint,!!measure);
}

static void text_out(DWORD *dc,HDC draw,HDC attr) {
  HBITMAP a=CreateBitmap(80,40,1,1,NULL),b=CreateBitmap(80,40,1,1,NULL);
  HGDIOBJ oa=SelectObject(draw,a), ob=SelectObject(attr,b);
  DWORD target=((DWORD *)dc[0])[25],saved,after,result,x,y,paint=0,measure=0;
  char *text="M";
  PatBlt(draw,0,0,80,40,BLACKNESS);
  PatBlt(attr,0,0,80,40,BLACKNESS);
  SetTextAlign(draw,TA_LEFT|TA_TOP);
  SetTextAlign(attr,TA_LEFT|TA_TOP);
  SetTextColor(draw,RGB(255,255,255));
  SetTextColor(attr,RGB(255,255,255));
  SetBkMode(draw,TRANSPARENT);
  SetBkMode(attr,TRANSPARENT);
  __asm {
    mov saved,esp
    push 1
    push text
    push 8
    push 5
    mov ecx,dc
    call target
    mov result,eax
    mov after,esp
    mov esp,saved
  }
  for (x=0;x<80;x++) for (y=0;y<40;y++) {
    if (GetPixel(draw,x,y)==RGB(255,255,255)) paint++;
    if (GetPixel(attr,x,y)==RGB(255,255,255)) measure++;
  }
  line("text result=%d balance=%d drawing=%d attr=%d",result,saved==after,
       !!paint,!!measure);
  PatBlt(draw,0,0,80,40,BLACKNESS);
  PatBlt(attr,0,0,80,40,BLACKNESS);
  compare_label(dc,draw,attr);
  SelectObject(draw,oa);
  SelectObject(attr,ob);
  DeleteObject(a);
  DeleteObject(b);
}
static void graphics(int mode) {
  DWORD dc[8], wrapper[8], i, old, r;
  HDC draw=CreateCompatibleDC(NULL), attr=CreateCompatibleDC(NULL);
  HPEN pen=CreatePen(PS_SOLID,1,RGB(255,255,255));
  HGDIOBJ db=GetCurrentObject(draw,OBJ_PEN), ab=GetCurrentObject(attr,OBJ_PEN);
  HBITMAP a=CreateBitmap(40,40,1,1,NULL),b=CreateBitmap(40,40,1,1,NULL);
  HGDIOBJ oa,ob,white=GetStockObject(WHITE_PEN);
  POINT before, pos, pos_attr;
  DWORD *previous;
  for (i=0;i<8;i++) dc[i]=wrapper[i]=0;
  line("mode=%d",mode);
  zero(323,dc);
  one(1640,dc,draw);
  if (mode==1) dc[2]=ptr(attr);
  if (mode==2) dc[2]=0;
  text_out(dc,draw,attr);
  oa=SelectObject(draw,a);
  ob=SelectObject(attr,b);
  PatBlt(draw,0,0,40,40,BLACKNESS);
  PatBlt(attr,0,0,40,40,BLACKNESS);
  SelectObject(attr,white);
  one(1641,wrapper,pen);
  previous=(DWORD *)one(5788,dc,wrapper);
  line("pen prev=%d white=%d drawing=%d attr=%d",
       previous && previous[1]==ptr(db),
       previous && previous[1]==ptr(white),
       GetCurrentObject(draw,OBJ_PEN)==pen,
       GetCurrentObject(attr,OBJ_PEN)==pen);
  SetTextAlign(draw,TA_RIGHT);
  SetTextAlign(attr,TA_CENTER);
  old=one(6170,dc,TA_BOTTOM);
  line("align prev=%d drawing=%d attr=%d",
       old,GetTextAlign(draw),GetTextAlign(attr));
  MoveToEx(draw,-3,6,NULL);
  MoveToEx(attr,11,8,NULL);
  r=call(4297,dc,3,ptr(&before),2,3);
  GetCurrentPositionEx(draw,&pos);
  GetCurrentPositionEx(attr,&pos_attr);
  line("move returned=%d prev=%d,%d drawing=%d,%d attr=%d,%d",
       r==ptr(&before),before.x,before.y,pos.x,pos.y,pos_attr.x,pos_attr.y);
  r=two(4133,dc,13,16);
  GetCurrentPositionEx(draw,&pos);
  GetCurrentPositionEx(attr,&pos_attr);
  line("line returned=%d drawing=%d,%d attr=%d,%d",
       r,pos.x,pos.y,pos_attr.x,pos_attr.y);
  line("line drew=%d attr=%d",
       GetPixel(draw,2,3)==RGB(255,255,255),
       GetPixel(attr,2,3)==RGB(255,255,255));
  SelectObject(draw,oa);
  SelectObject(attr,ob);
  DeleteObject(a);
  DeleteObject(b);
  SelectObject(draw,db);
  SelectObject(attr,ab);
  dc[2]=dc[1];
  zero(2450,dc);
  zero(2414,wrapper);
  DeleteDC(draw);
  DeleteDC(attr);
}

void start(void) {
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  graphics(0);
  graphics(1);
  graphics(2);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
