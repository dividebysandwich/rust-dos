/* Standard and extended dialog templates in a Win32 program. */
#include <windows.h>
static HANDLE out;
static char buf[400];
static void line(int n) {
    DWORD written;
    WriteFile(out, buf, n, &written, NULL);
}
static BOOL CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    return FALSE;
}
#pragma pack(push, 2)
static struct {
    DLGTEMPLATE header;
    WORD menu, cls, title, size;
    WCHAR face[5];
} spec = {{WS_POPUP|WS_CAPTION|DS_SETFONT,0,0,10,10,227,174},
          0,0,0,8,L"Helv"};
static struct {
    WORD ver,mark;
    DWORD help,ex,style;
    WORD count,x,y,w,h,menu,cls,title,size,weight;
    BYTE italic,charset;
    WCHAR face[32];
} ext = {1,65535,0,0,WS_POPUP|WS_CAPTION|DS_SETFONT,0,10,10,227,174,
         0,0,0,8,300,0,1,L"Helv"};
#pragma pack(pop)
static void measure(const char *label,const void *spec) {
    HWND dlg;
    HFONT font;
    LOGFONTA lf;
    RECT r;
    TEXTMETRICA m;
    HDC dc;
    HFONT old;
    char face[64];
    dlg=CreateDialogIndirectParamA(GetModuleHandleA(NULL),spec,0,dialog,0);
    SetRect(&r,0,0,158,25);
    MapDialogRect(dlg,&r);
    font=(HFONT)SendMessageA(dlg,WM_GETFONT,0,0);
    if(GetObjectA(font,sizeof(lf),&lf))
        line(wsprintfA(buf,"%s mapped=%dx%d name=%s lf=%d,%d,%u,%u,%u,%u,%u,%u\r\n",
                   label,r.right,r.bottom,lf.lfFaceName,lf.lfHeight,lf.lfWeight,
                   lf.lfCharSet,lf.lfOutPrecision,lf.lfClipPrecision,
                   lf.lfQuality,lf.lfPitchAndFamily,lf.lfItalic));
    else line(wsprintfA(buf,"%s failed\r\n",label));
    dc=GetDC(dlg);
    old=SelectObject(dc,font);
    GetTextFaceA(dc,sizeof(face),face);
    GetTextMetricsA(dc,&m);
    line(wsprintfA(buf,"face=%s weight=%d italic=%u charset=%u stock=%s\r\n",
                   face,m.tmWeight,m.tmItalic,m.tmCharSet,
                   font==GetStockObject(SYSTEM_FONT) ? "system" :
                   font==GetStockObject(DEFAULT_GUI_FONT) ? "gui" : "other"));
    SelectObject(dc,old);
    ReleaseDC(dlg,dc);
    if (dlg) DestroyWindow(dlg);
}
static void setface(const char *name) {
    unsigned i;
    for (i=0; name[i]; ++i) ext.face[i]=(BYTE)name[i];
    ext.face[i]=0;
}
void start(void) {
    out=CreateFileA("C:\\TYPE\\RESULT.TXT",GENERIC_WRITE,0,0,CREATE_ALWAYS,0,0);
    line(wsprintfA(buf,"ACP=%u\r\n",GetACP()));
    ext.weight=700;
    ext.italic=1;
    ext.charset=204;
    measure("Helv bold italic first",&ext);
    ext.italic=0;
    ext.weight=300;
    ext.charset=1;
    measure("standard",&spec);
    measure("extended",&ext);
    ext.weight=0;
    measure("extended default",&ext);
    ext.weight=700;
    ext.italic=1;
    ext.charset=204;
    measure("Helv bold italic Cyrillic",&ext);
    ext.italic=0;
    ext.charset=0;
    measure("Helv bold",&ext);
    ext.weight=300;
    ext.size=12;
    measure("Helv light 12",&ext);
    ext.italic=1;
    ext.charset=238;
    measure("Helv light italic Eastern Europe 12",&ext);
    ext.weight=700;
    ext.charset=0;
    measure("Helv bold italic 12",&ext);
    ext.size=9;
    measure("Helv bold italic 9",&ext);
    ext.size=8;
    ext.charset=1;
    measure("Helv bold italic 8",&ext);
    setface("MS Sans Serif");
    measure("MS Sans Serif bold italic 8",&ext);
    ext.charset=204;
    measure("MS Sans Serif bold italic Cyrillic 8",&ext);
    setface("MS Serif");
    measure("MS Serif bold italic Cyrillic 8",&ext);
    ext.charset=0;
    measure("MS Serif bold italic Western 8",&ext);
    ext.charset=204;
    setface("System");
    measure("System bold italic Cyrillic 8",&ext);
    ext.charset=0;
    measure("System bold italic Western 8",&ext);
    setface("Missing Test Face");
    measure("missing Western 8",&ext);
    ext.charset=204;
    setface("MS Shell Dlg");
    measure("MS Shell Dlg bold italic Cyrillic 8",&ext);
    setface("Times New Roman");
    measure("Times New Roman bold italic Cyrillic 8",&ext);
    setface("Arial");
    measure("Arial bold italic Cyrillic",&ext);
    ext.italic=0;
    ext.weight=0;
    measure("Arial default Cyrillic",&ext);
    ext.charset=0;
    ext.weight=300;
    measure("Arial light Western",&ext);
    ext.weight=700;
    ext.italic=1;
    measure("Arial bold italic Western",&ext);
    ext.weight=900;
    ext.charset=1;
    ext.size=12;
    measure("Arial black default 12",&ext);
    ext.charset=128;
    measure("Arial black Japanese 12",&ext);
    ext.charset=238;
    measure("Arial black Eastern Europe 12",&ext);
    measure("standard again",&spec);
    line(wsprintfA(buf,"done\r\n"));
    CloseHandle(out);
    ExitProcess(0);
}
