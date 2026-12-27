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
static DWORD four(WORD ord, void *self, DWORD a, DWORD b, DWORD c, DWORD d) {
  DWORD target=fn(ord),saved,after,result;
  __asm {
    mov saved,esp
    push d
    push c
    push b
    push a
    mov ecx,self
    call target
    mov after,esp
    mov result,eax
    mov esp,saved
  }
  if (saved!=after) line("unbalanced %d",ord);
  return result;
}


static DWORD mem[64],ar[64],word;
static void state(char *tag) {
  line("%s len=%u pos=%u cap=%u growth=%u owned=%u",tag,
       zero(3318,mem),mem[5],mem[6],mem[4],mem[9]);
  line("store=%u direct=%u attached=%d window=%u used=%u space=%u",
       ar[5],ar[6],ar[8]==ptr(mem),ar[7],ar[9]-ar[11],ar[10]-ar[9]);
}
static void release(BYTE *p) {
  ((void (__cdecl *)(void *))fn(825))(p);
}
static void fields(char *tag,DWORD *o,int count) {
  int i;
  for (i=0;i<count;i++) {
    DWORD v=o[i];
    line("%s %u %s",tag,i*4,v==0x75757575?"untouched":v==ptr(mem)?"file":
         v==0?"zero":v==1?"one":v==0xffffffff?"minus1":
         v==1024?"growth":v==4096?"window":"other");
  }
}
static void archive(void) {
  DWORD r;
  BYTE *p;
  for (r=0;r<64;r++) ar[r]=mem[r]=0x75757575;
  r=one(403,mem,1024);
  fields("memory",mem,12);
  zero(540,&word);
  line("empty name=%d",word==mem[3]);
  zero(800,&word);
  line("memory return=%d",r==ptr(mem));
  r=four(273,ar,ptr(mem),0,4096,0);
  fields("archive",ar,22);
  zero(540,&word);
  line("empty path=%d options=%u,%u",ar[4]==word,ar[15],ar[16]);
  zero(800,&word);
  line("archive return=%d",r==ptr(ar));
  state("created");
  zero(2801,ar);
  state("flush");
  line("direct pointer=%d",mem[8]==ar[11]);
  if (ar[9] && ar[10]-ar[9]>=4) {
    *(DWORD *)ar[9]=42;
    ar[9]+=4;
  }
  one(537,&word,"cat");
  r=two(882,NULL,ar,&word);
  line("string returns=%d",r==ptr(ar));
  zero(800,&word);
  state("word");
  zero(2801,ar);
  state("second");
  line("next pointer=%d",mem[8]+8==ar[11]);
  zero(1969,ar);
  state("closed");
  p=(BYTE *)zero(2454,mem);
  line("number=%d length=%d contents=%d after=%u empty=%d",
       p && *(DWORD *)p==42,p && p[4]==3,
       p && p[5]=='c' && p[6]=='a' && p[7]=='t',zero(3318,mem),
       !(mem[5]|mem[6]|mem[7]|mem[8]));
  zero(603,ar);
  zero(703,mem);
  release(p);
}
static void letters(DWORD n,DWORD size,int explicit_close) {
  BYTE *p;
  DWORD i,length,prefix=1;
  for (i=0;i<64;i++) ar[i]=mem[i]=0;
  one(403,mem,128);
  four(273,ar,ptr(mem),0,size,0);
  two(536,&word,'K',n);
  two(882,NULL,ar,&word);
  zero(800,&word);
  line("n=%u request=%u explicit=%d",n,size,explicit_close);
  state("buffered");
  if (explicit_close) zero(1969,ar);
  zero(603,ar);
  length=zero(3318,mem);
  p=(BYTE *)zero(2454,mem);
  if (p && p[0]==255) prefix=3;
  if (p && length>=3 && prefix==3 && p[1]==255 && p[2]==255) prefix=7;
  line("len=%u prefix=%u encoded=%d ends=%d",length,prefix,
       p && (prefix==1 ? p[0]==n :
             prefix==3 ? *(WORD *)(p+1)==n : *(DWORD *)(p+3)==n),
       p && length==prefix+n && (!n || (p[prefix]=='K' && p[length-1]=='K')));
  zero(703,mem);
  release(p);
}

void start(void) {
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc = LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  archive();
  letters(0,16,1);
  letters(254,128,0);
  letters(255,512,1);
  letters(513,512,1);
  letters(65533,4096,1);
  letters(65534,4096,1);
  letters(65535,4096,1);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
