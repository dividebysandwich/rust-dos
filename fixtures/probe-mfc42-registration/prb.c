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
static DWORD with_arg(DWORD proc,DWORD *obj,DWORD arg) {
  DWORD result, saved, after;
  __asm {
    mov saved, esp
    mov ecx, obj
    push arg
    call proc
    mov result, eax
    mov after, esp
    mov esp, saved
  }
  if (saved!=after) line("unbalanced");
  return result;
}
static DWORD base(void) {
  return fn(1871);
}
static DWORD first[]={ (DWORD)"First",4,0xffff,0,(DWORD)base,0 };
static DWORD second[]={ (DWORD)"Second",4,0xffff,0,(DWORD)base,0 };
static DWORD a[4],b[4];
static void check_names(void) {
  BYTE *base=(BYTE *)mfc;
  IMAGE_NT_HEADERS *nt=(IMAGE_NT_HEADERS *)
      (base+((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_EXPORT_DIRECTORY *exports=(IMAGE_EXPORT_DIRECTORY *)
      (base+nt->OptionalHeader.DataDirectory[0].VirtualAddress);
  WORD *names=(WORD *)(base+exports->AddressOfNameOrdinals);
  DWORD i,count=0;
  for (i=0;i<exports->NumberOfNames;i++)
    if (exports->Base+names[i]==266) count++;
  line("names=%u",count);
}
static void add(DWORD *state,DWORD *self,DWORD *record) {
  DWORD i,result,original[5],previous=state[8],same=1,fields=1;
  for (i=0;i<4;i++) self[i]=0x12345678;
  for (i=0;i<5;i++) original[i]=record[i];
  result=with_arg(fn(266),self,(DWORD)record);
  for (i=0;i<4;i++) if (self[i]!=0x12345678) same=0;
  for (i=0;i<5;i++) if (record[i]!=original[i]) fields=0;
  line("class=%s self=%d unchanged=%d fields=%d",record[0],
       result==(DWORD)self,same,fields);
  line("old null=%d module head=%d next old=%d next first=%d",
       !previous,state[8]==(DWORD)record,record[5]==previous,
       record[5]==(DWORD)first);
}
void start(void) {
  char path[MAX_PATH];
  DWORD *state, previous[6], i, intact=1;
  file=CreateFileA("C:\\PRB.TXT",GENERIC_WRITE,0,NULL,CREATE_NEW,0,NULL);
  if (file==INVALID_HANDLE_VALUE) ExitProcess(6);
  mfc=LoadLibraryA("MFC42.DLL");
  if (!mfc || !GetModuleFileNameA(mfc,path,MAX_PATH)) ExitProcess(1);
  line("loaded=%s",path);
  if (!fn(266) || !fn(1871) || !fn(1168)) ExitProcess(2);
  state=((DWORD *(WINAPI *)(void))fn(1168))();
  check_names();
  first[5]=(DWORD)second;
  add(state,a,first);
  line("seed replaced with null=%d",!first[5]);
  for (i=0;i<6;i++) previous[i]=first[i];
  add(state,b,second);
  for (i=0;i<6;i++) if (first[i]!=previous[i]) intact=0;
  line("previous unchanged=%d",intact);
  line("done");
  CloseHandle(file);
  ExitProcess(0);
}
