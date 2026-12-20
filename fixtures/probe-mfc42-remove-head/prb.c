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
static void version(void) {
  HRSRC res=FindResourceA(mfc,MAKEINTRESOURCE(1),RT_VERSION);
  DWORD size, i, *data;
  if (!res) return;
  size=SizeofResource(mfc,res);
  data=(DWORD *)LockResource(LoadResource(mfc,res));
  if (!data) return;
  for (i=0;i+sizeof(VS_FIXEDFILEINFO)/4<=size/4;i++) {
    VS_FIXEDFILEINFO *v=(VS_FIXEDFILEINFO *)&data[i];
    if (v->dwSignature==VS_FFI_SIGNATURE) {
      line("version=%u.%u.%u.%u",HIWORD(v->dwFileVersionMS),
           LOWORD(v->dwFileVersionMS),HIWORD(v->dwFileVersionLS),
           LOWORD(v->dwFileVersionLS));
      return;
    }
  }
}
static DWORD list[16], first[16], second[16], third[16];
static void positions(DWORD block) {
  DWORD *a,*b,*c,*d,*r;
  one(415,list,block);
  line("empty=%d",!two(2762,list,first,0));
  a=(DWORD *)one(996,list,first);
  b=(DWORD *)one(996,list,second);
  c=(DWORD *)one(996,list,first);
  d=(DWORD *)one(996,list,third);
  line("first=%d after=%d last=%d absent=%d",
       two(2762,list,first,0)==ptr(c),two(2762,list,first,c)==ptr(a),
       !two(2762,list,first,a),!two(2762,list,third,d));
  one(5607,list,c);
  line("middle=%u links=%d free=%d",list[3],d[0]==ptr(b)&&b[1]==ptr(d),
       list[4]==ptr(c));
  r=(DWORD *)one(996,list,first);
  line("reuse=%d",r==c);
  one(5607,list,a);
  line("tail=%u links=%d free=%d",list[3],!b[0]&&list[2]==ptr(b),
       list[4]==ptr(a));
  one(5607,list,r);
  line("head=%u links=%d free=%d",list[3],!d[1]&&list[1]==ptr(d),
       list[4]==ptr(r));
  one(5607,list,d);
  one(5607,list,b);
  line("last=%u empty=%d free=%d blocks=%d block=%u",list[3],
       !(list[1]|list[2]),!!list[4],!!list[5],list[6]);
  zero(715,list);
}

static void heads(DWORD block) {
  DWORD *a,*b,*c,*again,prev,r;
  one(415,list,block);
  a=(DWORD *)one(996,list,first);
  prev=list[4];
  b=(DWORD *)one(996,list,second);
  c=(DWORD *)one(996,list,third);
  line("size=%u block=%u reused=%d free=%d",list[3],list[6],
       prev==ptr(b),!!list[4]);
  r=zero(5621,list);
  line("third=%d size=%u head=%d tail=%d prev=%d free=%d",
       r==ptr(third),list[3],list[1]==ptr(b),list[2]==ptr(a),
       b[1]==0,list[4]==ptr(c));
  again=(DWORD *)one(996,list,third);
  line("reused=%d",again==c);
  zero(5621,list);
  r=zero(5621,list);
  line("second=%d size=%u head=%d tail=%d prev=%d free=%d",
       r==ptr(second),list[3],list[1]==ptr(a),list[2]==ptr(a),
       a[1]==0,list[4]==ptr(b));
  r=zero(5621,list);
  line("first=%d size=%u empty=%d free=%d blocks=%d block=%u",
       r==ptr(first),list[3],!(list[1]|list[2]),!!list[4],!!list[5],list[6]);
  one(996,list,second);
  r=zero(5621,list);
  line("new=%d empty=%d",r==ptr(second),!(list[1]|list[2]|list[3]));
  zero(715,list);
}

void start(void) {
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  version();
  one(415,first,1);
  one(415,second,1);
  one(415,third,1);
  heads(4);
  heads(1);
  positions(4);
  positions(1);
  zero(715,third);
  zero(715,second);
  zero(715,first);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
