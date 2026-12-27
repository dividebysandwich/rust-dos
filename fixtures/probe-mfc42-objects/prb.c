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
static void containers(void) {
  DWORD list[32], map[32], i, chain=0, a, b;
  DWORD *head,*tail;
  for (i=0;i<32;i++) list[i]=map[i]=77;
  one(415,map,10);
  line("map=%u,%u,%u,%u,%u,%u,%u",map[1],map[2],map[3],
       map[4],map[5],map[6],map[7]);
  one(501,list,3);
  a=one(998,list,&i);
  b=one(998,list,&a);
  line("list count=%u first=%d last=%d",list[3],list[1]==a,list[2]==b);
  line("reversed=%d,%d",list[1]==b,list[2]==a);
  if (a && b && list[1]==b && list[2]==a) {
    head=(DWORD *)b;
    tail=(DWORD *)a;
    line("links=%d,%d payload=%d,%d",
         head[0]==a,tail[1]==b,head[2]==ptr(&a),tail[2]==ptr(&i));
  }
  line("list data=%d,%d block=%d free=%d",((DWORD *)list[1])[2]==ptr(&i),
       ((DWORD *)list[2])[2]==ptr(&a),!!list[5],!!list[4]);
  zero(773,list);
  a=call(2107,0,3,ptr(&chain),3,16);
  b=call(2107,0,3,ptr(&chain),4,16);
  line("chain=%d linked=%d",b && chain==b,b && *(DWORD *)b==a);
  zero(2841,(void *)chain);
}
static void graphics(void) {
  DWORD dc[8],obj[8],*tmp;
  HDC memory=CreateCompatibleDC(NULL);
  HBRUSH brush=CreateSolidBrush(RGB(31,19,17));
  DWORD i,r;
  for (i=0;i<8;i++) dc[i]=obj[i]=0;
  r=zero(323,dc);
  line("dc self=%d empty=%d",r==ptr(dc),!dc[1]&&!dc[2]);
  r=one(1640,dc,memory);
  line("attach=%d both=%d same=%d",!!r,dc[1]==ptr(memory)&&dc[2]==ptr(memory),
       one(2859,0,memory)==ptr(dc));
  r=one(5875,dc,TRANSPARENT);
  line("mode old=%u new=%u",r,GetBkMode(memory));
  r=zero(2450,dc);
  line("detach=%d empty=%d",r==ptr(memory),!dc[1]&&!dc[2]);
  DeleteDC(memory);
  tmp=(DWORD *)one(2860,0,brush);
  line("borrow=%d",tmp && tmp[1]==ptr(brush));
  r=one(1641,obj,brush);
  line("attach=%d handle=%d same=%d",!!r,obj[1]==ptr(brush),
       one(2860,0,brush)==ptr(obj));
  r=zero(2414,obj);
  line("delete=%d empty=%d second=%d",!!r,!obj[1],!!zero(2414,obj));
}
static void strings(void) {
  DWORD a,b;
  char *out;
  zero(540,&a);
  out=(char *)one(2915,&a,261);
  line("writable=%d cap=%u",ptr(out)==a,((DWORD *)a)[-1]);
  lstrcpyA(out,"root");
  one(5572,&a,-1);
  line("released=%s len=%u",a,((DWORD *)a)[-2]);
  one(940,&a,'!');
  line("append=%s len=%u",a,((DWORD *)a)[-2]);
  call(926,0,3,ptr(&b),ptr("prefix "),ptr(&a));
  line("concat=%s",b);
  zero(800,&b);
  zero(800,&a);
}
void start(void) {
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  containers();
  graphics();
  strings();
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
