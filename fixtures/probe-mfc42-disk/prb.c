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
static DWORD disk[32], ar[64], text;
static void disk_fields(char *tag) {
  DWORD name=disk[3];
  line("%s open=%d owned=%u path=%d",tag,disk[1]!=0xffffffff,disk[2],
       name && lstrcmpiA((char *)name,"C:\\ORD.BIN")==0);
}
static void archive_fields(char *tag) {
  line("%s flags=%u direct=%u attached=%d size=%u used=%d space=%d",tag,
       ar[5],ar[6],ar[8]==ptr(disk),ar[7],ar[9]-ar[11],ar[10]-ar[9]);
  line("buffer=%d path=%d %u %u %u %u %u %u",!!ar[11],
       ar[4] && lstrcmpiA((char *)ar[4],"C:\\ORD.BIN")==0,
       ar[1],ar[2],ar[3],ar[13],ar[15],ar[16]);
}
static void delete_error(DWORD *obj) {
  DWORD target=((DWORD *)obj[0])[1], saved, after, result;
  __asm {
    mov saved,esp
    push 1
    mov ecx,obj
    call target
    mov after,esp
    mov result,eax
    mov esp,saved
  }
  line("deleted=%d stack=%d",result==ptr(obj),saved==after);
}

static void file_type(void) {
  DWORD target=*(DWORD *)disk[0], saved, after, result;
  __asm {
    mov saved,esp
    lea ecx,disk
    call target
    mov after,esp
    mov result,eax
    mov esp,saved
  }
  line("file class=%d stack=%d",result==fn(1833),saved==after);
}

static int boundary;
static LONG WINAPI failed(EXCEPTION_POINTERS *ep) {
  EXCEPTION_RECORD *r=ep->ExceptionRecord;
  line("exception=%x count=%u",r->ExceptionCode,r->NumberParameters);
  if (r->ExceptionCode==0xe06d7363 && r->NumberParameters==3) {
    DWORD *e=*(DWORD **)r->ExceptionInformation[1];
    DWORD *info=(DWORD *)r->ExceptionInformation[2];
    DWORD *types=(DWORD *)info[3],i;
    if (boundary) {
      line("eof=%d cause=%u left=%u",
           !lstrcmpA((char *)((DWORD *)types[1])[1]+8,
                     ".PAVCArchiveException@@"),e[2],ar[10]-ar[9]);
      line("magic=%x owner=%u path=%d types=%u",r->ExceptionInformation[0],
           e[1],e[3] && lstrcmpiA((char *)e[3],"C:\\ORD.BIN")==0,types[0]);
      line("empty=%d null=%d",e[3] && !*(BYTE*)e[3],!e[3]);
      line("last pair=%d used=%d attached=%d",
           *(WORD *)ar[9]==0x807f,ar[9]==ar[11],ar[8]==ptr(disk));
    } else {
      line("magic=%x fields=%u,%u,%u path=%d types=%u",
           r->ExceptionInformation[0],e[1],e[2],e[3],
           e[4] && lstrcmpiA((char *)e[4],"C:\\ABSENT.BIN")==0,types[0]);
    }
    for (i=1;i<=types[0] && i<=6;i++) {
      DWORD *type=(DWORD *)types[i];
      char *name=(char *)type[1]+8;
      line("simple=%u size=%u file=%d exception=%d object=%d void=%d",
           type[0],type[5],!lstrcmpA(name,".PAVCFileException@@"),
           !lstrcmpA(name,".PAVCException@@"),!lstrcmpA(name,".PAVCObject@@"),
           !lstrcmpA(name,".PAX"));
    }
    delete_error(e);
  }
  line("done");
  CloseHandle(file);
  ExitProcess(0);
  return EXCEPTION_EXECUTE_HANDLER;
}
static BYTE block[139];
static void multi(void) {
  DWORD i,r;
  for (i=0;i<sizeof block;i++) block[i]=(BYTE)i;
  r=two(353,disk,"ORD.BIN",0x1001);
  line("create=%d truncated=%d",r==ptr(disk),!zero(3318,disk));
  two(6385,disk,block,4);
  two(6385,disk,block+4,sizeof block-4);
  line("written=%u owned=%u",zero(3318,disk),disk[2]);
  zero(665,disk);
  two(353,disk,"ORD.BIN",0);
  four(273,ar,ptr(disk),1,128,0);
  one(2740,ar,4);
  archive_fields("first block");
  ar[9]+=126;
  one(2740,ar,2);
  archive_fields("refill");
  line("kept=%d added=%d",*(WORD *)ar[9]==0x7f7e,
       *(WORD *)(ar[9]+2)==0x8180);
  ar[9]+=4;
  zero(1969,ar);
  line("position=%u",SetFilePointer((HANDLE)disk[1],0,NULL,FILE_CURRENT));
  zero(603,ar);
  zero(1979,disk);
  zero(665,disk);
}
static void flush_window(void) {
  DWORD pos;
  two(353,disk,"ORD.BIN",0);
  four(273,ar,ptr(disk),1,32,0);
  archive_fields("small");
  one(2740,ar,4);
  ar[9]+=7;
  zero(2801,ar);
  archive_fields("flushed");
  pos=SetFilePointer((HANDLE)disk[1],0,NULL,FILE_CURRENT);
  one(2740,ar,3);
  line("position=%u read=%d",pos,*(BYTE *)ar[9]==7);
  ar[9]+=3;
  zero(1969,ar);
  line("detached=%d offset=%u",!ar[8],
       SetFilePointer((HANDLE)disk[1],0,NULL,FILE_CURRENT));
  zero(603,ar);
  zero(665,disk);
}

static void end_of_file(void) {
  DWORD i;
  boundary=1;
  for (i=0;i<sizeof block;i++) block[i]=(BYTE)i;
  two(353,disk,"ORD.BIN",0x1001);
  two(6385,disk,block,129);
  zero(665,disk);
  two(353,disk,"ORD.BIN",0);
  four(273,ar,ptr(disk),1,128,0);
  one(2740,ar,4);
  ar[9]+=127;
  one(2740,ar,2);
  line("last pair=%d left=%u",*(WORD *)ar[9]==0x807f,ar[10]-ar[9]);
  zero(603,ar);
  zero(665,disk);
}

static BYTE packed[65560];
static void letters(DWORD n) {
  DWORD i, prefix, r;
  packed[0] = (BYTE)(n < 255 ? n : 255);
  if (n < 255) {
    prefix = 1;
  } else if (n < 65534) {
    prefix = 3;
    *(WORD *)(packed + 1) = (WORD)n;
  } else {
    prefix = 7;
    *(WORD *)(packed + 1) = 65535;
    *(DWORD *)(packed + 3) = n;
  }
  for (i=0;i<n;i++) packed[prefix+i]='K';
  packed[prefix+n]=42;
  two(353,disk,"ORD.BIN",0x1001);
  two(6385,disk,packed,prefix+n+1);
  zero(665,disk);
  two(353,disk,"ORD.BIN",0);
  four(273,ar,ptr(disk),1,128,0);
  zero(540,&text);
  one(860,&text,"previous");
  r=two(879,NULL,ar,&text);
  line("len=%u archive=%d size=%d text=%d used=%u spare=%u",
       n,r==ptr(ar),((DWORD *)text)[-2]==n,
       !n || (*(BYTE *)text=='K' && *(BYTE *)(text+n-1)=='K'),
       ar[9]-ar[11],ar[10]-ar[9]);
  zero(800,&text);
  zero(603,ar);
  line("rewound=%d",SetFilePointer((HANDLE)disk[1],0,NULL,FILE_CURRENT)
                    ==n+prefix);
  zero(665,disk);
}
void start(void) {
  DWORD i,r;
  HANDLE h;
  BYTE sample[]={42,0,0,0,3,'d','o','g'};
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc) ExitProcess(1);
  version();
  SetCurrentDirectoryA("C:\\");
  h=CreateFileA("C:\\ORD.BIN",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (h==INVALID_HANDLE_VALUE) ExitProcess(7);
  WriteFile(h,sample,sizeof sample,&i,NULL);
  CloseHandle(h);
  r=two(353,disk,"ORD.BIN",0);
  line("self=%d length=%u",r==ptr(disk),zero(3318,disk));
  disk_fields("created");
  file_type();
  r=four(273,ar,ptr(disk),1,4096,0);
  line("archive=%d",r==ptr(ar));
  archive_fields("load");
  one(2740,ar,4);
  archive_fields("filled");
  line("first=%d",ar[9] && *(DWORD *)ar[9]==42);
  ar[9]+=4;
  zero(540,&text);
  one(860,&text,"previous");
  r=two(879,NULL,ar,&text);
  line("read=%d value=%d",r==ptr(ar),text && !lstrcmpA((char *)text,"dog"));
  archive_fields("read");
  zero(800,&text);
  zero(1969,ar);
  archive_fields("closed");
  zero(1979,disk);
  disk_fields("closed");
  line("empty=%d length=%d archive path=%d",
       disk[3] && !*(BYTE *)disk[3],((DWORD *)disk[3])[-2],
       ar[4] && !lstrcmpiA((char *)ar[4],"C:\\ORD.BIN"));
  h=CreateFileA("ORD.BIN",GENERIC_READ,0,NULL,OPEN_EXISTING,0,NULL);
  line("exclusive reopen=%d",h!=INVALID_HANDLE_VALUE);
  if(h!=INVALID_HANDLE_VALUE) CloseHandle(h);
  zero(603,ar);
  zero(665,disk);
  if (GetFileAttributesA("BOUNDARY.TXT")!=INVALID_FILE_ATTRIBUTES) {
    SetUnhandledExceptionFilter(failed);
    end_of_file();
    line("done");
    CloseHandle(file);
    ExitProcess(0);
  }
  multi();
  flush_window();
  letters(0);
  letters(255);
  letters(65534);
  line("missing");
  SetUnhandledExceptionFilter(failed);
  two(353,disk,"C:\\ABSENT.BIN",0);
  line("returned");
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
