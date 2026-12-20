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
static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i, ctor=0, dtor=0;
  for (i=0;i<exports->NumberOfNames;i++) {
    DWORD ord=exports->Base+names[i];
    if (ord==414) ctor++;
    if (ord==713) dtor++;
  }
  line("names ctor=%u dtor=%u",ctor,dtor);
}
static DWORD invoke(DWORD proc, DWORD *obj) {
  DWORD result, saved, after;
  __asm {
    mov saved, esp
    mov ecx, obj
    call proc
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  if (saved!=after) line("unbalanced");
  return result;
}
static void describe(DWORD *info) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  DWORD *functions=(DWORD *)(base+exports->AddressOfFunctions);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i,j,count=0;
  for (i=0;i<exports->NumberOfFunctions;i++) {
    if (base+functions[i]!=(BYTE *)info) continue;
    for (j=0;j<exports->NumberOfNames;j++) if (names[j]==i) count++;
    line("descriptor ordinal=%u names=%u",i+exports->Base,count);
  }
  line("base object=%d",info[4] && invoke(info[4],NULL)==fn(1871));
}
static DWORD a[64], b[64];
void start(void) {
  DWORD i, result, table, ctor, dtor;
  DWORD *info, *other;
  char path[MAX_PATH];
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  check_names();
  ctor=fn(414);
  dtor=fn(713);
  if (!ctor || !dtor) ExitProcess(2);
  for (i=0;i<64;i++) a[i]=0x12345678;
  result=invoke(ctor,a);
  table=a[0];
  invoke(ctor,b);
  line("self=%d shared table=%d",result==(DWORD)a,table==b[0]);
  info=(DWORD *)invoke(*(DWORD *)table,a);
  other=(DWORD *)invoke(*(DWORD *)b[0],b);
  line("class=%s shared=%d size=%u schema=%u factory=%d",
       (char *)info[0],info==other,info[1],info[2],!!info[3]);
  for (i=1;i<64;i++) {
    if (a[i]!=0x12345678) line("offset=%u zero=%d",i*4,!a[i]);
  }
  describe(info);
  other=(DWORD *)invoke(fn(2233),info);
  line("factory created=%d shared table=%d empty=%d",
       !!other,other && other[0]==table,other && !other[1] &&
       !other[2] && !other[3] && !other[4]);
  if (other) {
    DWORD destroy=((DWORD *)table)[1];
    DWORD *again, *control=(DWORD *)invoke(fn(2233),info);
    __asm {
      mov ecx, other
      push 1
      call destroy
    }
    again=(DWORD *)invoke(fn(2233),info);
    line("factory control distinct=%d destroyed slot reused=%d",
         control && control!=other,again==other);
    __asm {
      mov ecx, control
      push 1
      call destroy
      mov ecx, again
      push 1
      call destroy
    }
  }
  result=((DWORD (__cdecl *)(DWORD))fn(823))(8);
  if (!result) ExitProcess(3);
  ((DWORD *)result)[0]=(DWORD)b;
  ((DWORD *)result)[1]=0;
  a[1]=result;
  a[2]=1;
  a[3]=2;
  a[4]=7;
  i=((DWORD (__cdecl *)(DWORD))fn(823))(8);
  invoke(dtor,a);
  other=(DWORD *)((DWORD (__cdecl *)(DWORD))fn(823))(8);
  line("buffer control distinct=%d destroyed slot reused=%d",
       i && i!=result,(DWORD)other==result);
  ((void (__cdecl *)(DWORD))fn(825))(i);
  ((void (__cdecl *)(DWORD))fn(825))((DWORD)other);
  line("element untouched=%d",b[0]==table);
  line("destroy changed=%d nonzero=%d empty=%d growth retained=%d",
       a[0]!=table,!!a[0],!a[1] && !a[2] && !a[3],a[4]==7);
  line("data retained=%d count retained=%d capacity retained=%d",
       a[1]==result,a[2]==1,a[3]==2);
  invoke(dtor,b);
  line("destroy shared=%d",a[0]==b[0]);
  invoke(ctor,b);
  __asm {
    mov ecx, offset b
    mov edx, table
    push 0
    call dword ptr [edx+4]
    mov result,eax
  }
  line("scalar retained=%d table changed=%d",result==(DWORD)b,b[0]==a[0]);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
