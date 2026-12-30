/* DirectShow Layer-3 decoder between two pins of the program's own.
 * TONE.MP3 is tests/common/cdimage/audio/tone.mp3. */
#define COBJMACROS
#include <windows.h>
#include <dshow.h>
#include <mmreg.h>

void *memcpy(void *dst,const void *src,size_t n)
{
    while (n--) ((BYTE*)dst)[n]=((const BYTE*)src)[n];
    return dst;
}
void *memset(void *dst,int c,size_t n)
{
    while (n--) ((BYTE*)dst)[n]=(BYTE)c;
    return dst;
}
int memcmp(const void *a,const void *b,size_t n)
{
    while (n--) if (((BYTE*)a)[n]!=((BYTE*)b)[n]) return 1;
    return 0;
}

static const GUID decoder = {0x38be3000,0xdbf4,0x11d0,
                             {0x86,0x0e,0,0xa0,0x24,0xcf,0xef,0x6d}};
int _fltused;
static HANDLE log_file;
static IPin source, sink;
static IMemInputPin renderer;
static IMemAllocator *output;
static BYTE data[20000];
static int samples, audible, refusal, notices;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list ap;
    va_start(ap,fmt);
    n=wvsprintfA(line,fmt,ap);
    va_end(ap);
    WriteFile(log_file,line,n,&n,NULL);
    FlushFileBuffers(log_file);
}
#define check(label, expr) put(label " %08X\r\n",(expr))

static HRESULT WINAPI qi(void *self, REFIID iid, void **out)
{
    *out=NULL;
    if (IsEqualIID(iid,&IID_IUnknown) || IsEqualIID(iid,&IID_IPin))
        *out=self==&source ? &source : &sink;
    if (self!=&source && IsEqualIID(iid,&IID_IMemInputPin)) *out=&renderer;
    return *out ? S_OK : E_NOINTERFACE;
}
static ULONG WINAPI ref(void *self) { return 2; }
static HRESULT WINAPI direction(IPin *p, PIN_DIRECTION *d)
{
    *d=p==&source ? PINDIR_OUTPUT : PINDIR_INPUT;
    return S_OK;
}
static HRESULT WINAPI sink_accept(IPin *p, IPin *peer, const AM_MEDIA_TYPE *t)
{
    WAVEFORMATEX *w=(WAVEFORMATEX*)t->pbFormat;
    put("sink connect %x/%x/%x %d/%d/%d cb %d wave %x %d %d %d %d %d\r\n",
        t->majortype.Data1,t->subtype.Data1,t->formattype.Data1,
        t->bFixedSizeSamples,t->bTemporalCompression,t->lSampleSize,t->cbFormat,
        w->wFormatTag,w->nChannels,w->nSamplesPerSec,w->nAvgBytesPerSec,
        w->nBlockAlign,w->wBitsPerSample);
    return S_OK;
}
static HRESULT WINAPI types(IPin *p,IEnumMediaTypes **out)
{
    *out=NULL;
    return E_NOTIMPL;
}
static HRESULT WINAPI disconnect(IPin *p) { put("disconnect\r\n"); return S_OK; }
static HRESULT WINAPI eos(IPin *p) { put("sink eos\r\n"); return S_OK; }
static HRESULT WINAPI begin(IPin *p) { put("sink begin\r\n"); return S_OK; }
static HRESULT WINAPI end(IPin *p) { put("sink end\r\n"); return S_OK; }
static HRESULT WINAPI segment(IPin *p, REFERENCE_TIME a, REFERENCE_TIME b, double rate)
{
    put("sink segment %d %d\r\n",(int)a,(int)b);
    return S_OK;
}
static HRESULT WINAPI get(IMemInputPin *p,IMemAllocator **out)
{
    put("get allocator\r\n");
    if(refusal==1){*out=NULL;return VFW_E_NO_ALLOCATOR;}
    *out=output;
    IMemAllocator_AddRef(output);
    return S_OK;
}
static HRESULT WINAPI requirements(IMemInputPin *p,ALLOCATOR_PROPERTIES *prop)
{
    put("requirements\r\n");
    if(refusal==4) {
        prop->cBuffers=20;
        prop->cbBuffer=8192;
        prop->cbAlign=4;
        prop->cbPrefix=8;
        return S_OK;
    }
    return E_NOTIMPL;
}
static HRESULT WINAPI notify(IMemInputPin *p,IMemAllocator *a,BOOL ro)
{
    ALLOCATOR_PROPERTIES actual;
    IMemAllocator_GetProperties(a,&actual);
    put("allocator %d ro %d count %d size %d align %d prefix %d\r\n",
        a==output,ro,actual.cBuffers,actual.cbBuffer,actual.cbAlign,actual.cbPrefix);
    notices++;
    if (refusal==2 && a==output) return E_FAIL;
    if (refusal==3) return E_FAIL;
    return S_OK;
}
static HRESULT WINAPI receive(IMemInputPin *p,IMediaSample *s)
{
    REFERENCE_TIME a=-1,b=-1;
    BYTE *data;
    int i, size=IMediaSample_GetActualDataLength(s);
    HRESULT hr=IMediaSample_GetTime(s,&a,&b);
    IMediaSample_GetPointer(s,&data);
    for(i=0;i<size;i++) if (data[i]) { audible++; break; }
    if (samples++ < 3)
        put("sample %d time %x %d %d sync %d preroll %d disc %d\r\n",
            size,hr,(int)a,(int)b,IMediaSample_IsSyncPoint(s),
            IMediaSample_IsPreroll(s),IMediaSample_IsDiscontinuity(s));
    return S_OK;
}
static IPinVtbl pin_methods={
    (void*)qi,(void*)ref,(void*)ref,NULL,sink_accept,disconnect,NULL,NULL,
    NULL,direction,NULL,NULL,types,NULL,eos,begin,end,segment
};
static IMemInputPinVtbl methods={
    (void*)qi,(void*)ref,(void*)ref,get,notify,requirements,receive
};

static void formats(IPin *pin)
{
    IEnumMediaTypes *e=NULL;
    AM_MEDIA_TYPE *t;
    HRESULT hr;
    ULONG n;
    check("types",IPin_EnumMediaTypes(pin,&e));
    if(!e) return;
    while ((hr=IEnumMediaTypes_Next(e,1,&t,&n))==0) {
        WAVEFORMATEX *w=(WAVEFORMATEX*)t->pbFormat;
        put("type %x/%x/%x %d/%d/%d cb %d rate %d ch %d bits %d\r\n",
            t->majortype.Data1,t->subtype.Data1,t->formattype.Data1,
            t->bFixedSizeSamples,t->bTemporalCompression,t->lSampleSize,
            t->cbFormat,w?w->nSamplesPerSec:0,w?w->nChannels:0,w?w->wBitsPerSample:0);
        CoTaskMemFree(t->pbFormat);
        CoTaskMemFree(t);
    }
    check("end types",hr);
    IEnumMediaTypes_Release(e);
}

static void pins(IBaseFilter *f)
{
    IEnumPins *e=NULL,*copy=NULL;
    IPin *p=NULL;
    PIN_INFO info;
    LPWSTR id;
    FILTER_INFO fi;
    GUID id_class;
    FILTER_STATE state;
    IReferenceClock *clock=NULL;
    ULONG n;
    check("class",IBaseFilter_GetClassID(f,&id_class));
    put("matching %d\r\n",IsEqualGUID(&id_class,&decoder));
    check("filter info",IBaseFilter_QueryFilterInfo(f,&fi));
    put("name length %d graph %d\r\n",lstrlenW(fi.achName),!!fi.pGraph);
    check("state",IBaseFilter_GetState(f,0,&state));
    put("initial state %d\r\n",state);
    check("clock",IBaseFilter_GetSyncSource(f,&clock));
    put("clock present %d\r\n",!!clock);
    check("pins",IBaseFilter_EnumPins(f,&e));
    if(!e) return;
    check("skip",IEnumPins_Skip(e,1));
    check("copy",IEnumPins_Clone(e,&copy));
    if(copy) {
        check("copy next",IEnumPins_Next(copy,1,&p,&n));
        if(p) IPin_Release(p);
        IEnumPins_Release(copy);
    }
    check("reset",IEnumPins_Reset(e));
    while(IEnumPins_Next(e,1,&p,&n)==S_OK) {
        IPin *other=NULL;
        PIN_DIRECTION dir;
        check("id",IPin_QueryId(p,&id));
        check("info",IPin_QueryPinInfo(p,&info));
        check("direction",IPin_QueryDirection(p,&dir));
        put("pin %d same %d filter %d name %d\r\n",dir,dir==info.dir,
            info.pFilter==f,!lstrcmpW(id,info.achName));
        check("connection",IPin_ConnectedTo(p,&other));
        CoTaskMemFree(id);
        if(info.pFilter) IBaseFilter_Release(info.pFilter);
        IPin_Release(p);
    }
    IEnumPins_Release(e);
}

static void probe(void)
{
    IBaseFilter *f=NULL;
    IPin *in=NULL,*out=NULL,*bad=NULL;
    IMemInputPin *input=NULL;
    IMemAllocator *a=NULL;
    IMediaSample *s=NULL;
    ALLOCATOR_PROPERTIES want={1,10000,1,0},got;
    MPEGLAYER3WAVEFORMAT wave;
    AM_MEDIA_TYPE t;
    BYTE *buf;
    DWORD size=0;
    HANDLE file;
    int i;
    REFERENCE_TIME start=1000000,stop=3000000;
    HRESULT hr;
    source.lpVtbl=sink.lpVtbl=&pin_methods;
    renderer.lpVtbl=&methods;
    check("create",CoCreateInstance(&decoder,NULL,CLSCTX_INPROC_SERVER,
                                    &IID_IBaseFilter,(void**)&f));
    if(!f) return;
    pins(f);
    check("wrong name",IBaseFilter_FindPin(f,L"Input",&bad));
    check("lowercase",IBaseFilter_FindPin(f,L"in",&bad));
    check("In",IBaseFilter_FindPin(f,L"In",&in));
    check("Out",IBaseFilter_FindPin(f,L"Out",&out));
    if(!in || !out) return;
    check("Out memory",IPin_QueryInterface(out,&IID_IMemInputPin,(void**)&input));
    check("In memory",IPin_QueryInterface(in,&IID_IMemInputPin,(void**)&input));
    if(!input) return;
    check("can block",IMemInputPin_ReceiveCanBlock(input));
    check("requirements",IMemInputPin_GetAllocatorRequirements(input,&got));
    check("disconnected",IPin_Disconnect(in));
    formats(in);
    formats(out);
    check("early connect",IPin_Connect(out,&sink,NULL));
    ZeroMemory(&wave,sizeof wave);
    ZeroMemory(&t,sizeof t);
    t.majortype=MEDIATYPE_Audio;
    t.subtype=MEDIASUBTYPE_PCM;
    t.formattype=FORMAT_WaveFormatEx;
    t.cbFormat=sizeof wave;
    t.pbFormat=(BYTE*)&wave;
    wave.wfx.wFormatTag=0x55;
    wave.wfx.nChannels=2;
    wave.wfx.nSamplesPerSec=44100;
    wave.wfx.nAvgBytesPerSec=16000;
    wave.wfx.nBlockAlign=1;
    wave.wfx.cbSize=12;
    wave.wID=1;
    wave.nBlockSize=417;
    wave.nFramesPerBlock=1;
    t.majortype=MEDIATYPE_Video;
    check("video",IPin_QueryAccept(in,&t));
    t.majortype=MEDIATYPE_Audio;
    check("PCM subtype",IPin_QueryAccept(in,&t));
    t.subtype.Data1=0x55;
    check("MP3 subtype",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=1;
    check("mono",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=3;
    check("three",IPin_QueryAccept(in,&t));
    wave.wfx.nChannels=2;
    wave.wfx.wFormatTag=1;
    check("PCM tag",IPin_QueryAccept(in,&t));
    check("reject",IPin_ReceiveConnection(in,&source,&t));
    wave.wfx.wFormatTag=0x55;
    t.cbFormat=18;
    check("short",IPin_QueryAccept(in,&t));
    t.cbFormat=sizeof wave;
    check("accept",IPin_ReceiveConnection(in,&source,&t));
    check("again",IPin_ReceiveConnection(in,&source,&t));
    formats(out);
    check("get",IMemInputPin_GetAllocator(input,&a));
    if(!a) return;
    check("size",IMemAllocator_SetProperties(a,&want,&got));
    check("notify",IMemInputPin_NotifyAllocator(input,a,FALSE));
    check("commit",IMemAllocator_Commit(a));
    CoCreateInstance(&CLSID_MemoryAllocator,NULL,CLSCTX_INPROC_SERVER,
                     &IID_IMemAllocator,(void**)&output);
    for(refusal=1;refusal<=4;refusal++) {
        notices=0;
        put("refusal %d\r\n",refusal);
        check("connect fallback",IPin_Connect(out,&sink,NULL));
        put("notices %d\r\n",notices);
        check("disconnect fallback",IPin_Disconnect(out));
    }
    refusal=0;
    check("connect",IPin_Connect(out,&sink,NULL));
    check("again",IPin_Connect(out,&sink,NULL));
    check("get sample",IMemAllocator_GetBuffer(a,&s,NULL,NULL,0));
    if(!s) return;
    IMediaSample_GetPointer(s,&buf);
    file=CreateFileA("C:\\PRB\\TONE.MP3",GENERIC_READ,FILE_SHARE_READ,
                     NULL,OPEN_EXISTING,0,NULL);
    ReadFile(file,data,sizeof data,&size,NULL);
    CloseHandle(file);
    put("bytes %d\r\n",size);
    IMediaSample_SetTime(s,&start,&stop);
    IMediaSample_SetActualDataLength(s,0);
    check("stopped",IMemInputPin_Receive(input,s));
    {
        IPin *p=NULL;
        AM_MEDIA_TYPE mt;
        check("source",IPin_ConnectedTo(in,&p));
        put("source match %d\r\n",p==&source);
        check("sink",IPin_ConnectedTo(out,&p));
        put("sink match %d\r\n",p==&sink);
        check("input type",IPin_ConnectionMediaType(in,&mt));
        put("input format %x\r\n",mt.subtype.Data1);
        check("output type",IPin_ConnectionMediaType(out,&mt));
        put("output format %x\r\n",mt.subtype.Data1);
        check("accept output",IPin_QueryAccept(out,&mt));
    }
    check("pause",IBaseFilter_Pause(f));
    check("active disconnect",IPin_Disconnect(out));
    check("run",IBaseFilter_Run(f,0));
    check("segment",IPin_NewSegment(in,100,200,1.0));
    check("begin",IPin_BeginFlush(in));
    CopyMemory(buf,data,1000);
    IMediaSample_SetActualDataLength(s,1000);
    check("flushing",IMemInputPin_Receive(input,s));
    put("count flushing %d\r\n",samples);
    check("end",IPin_EndFlush(in));
    samples=audible=0;
    for(i=0;i<(int)size;i+=1000) {
        int n=(int)size-i>1000?1000:(int)size-i;
        CopyMemory(buf,data+i,n);
        IMediaSample_SetActualDataLength(s,n);
        IMediaSample_SetDiscontinuity(s,i==0);
        if(i) IMediaSample_SetTime(s,NULL,NULL);
        hr=IMemInputPin_Receive(input,s);
        put("receive %x count %d\r\n",hr,samples);
    }
    {
        LONG done=0;
        IMediaSample_SetActualDataLength(s,0);
        check("multiple",IMemInputPin_ReceiveMultiple(input,&s,1,&done));
        put("processed %d\r\n",done);
    }
    for(i=0;i<2;i++) {
        CopyMemory(buf,data,size);
        IMediaSample_SetActualDataLength(s,size);
        check("whole tone",IMemInputPin_Receive(input,s));
        put("count %d\r\n",samples);
    }
    check("eos",IPin_EndOfStream(in));
    put("samples %d audible %d\r\n",samples,audible>0);
    IMediaSample_Release(s);
    check("stop",IBaseFilter_Stop(f));
    check("disconnect In",IPin_Disconnect(in));
    {
        IPin *p=NULL;
        AM_MEDIA_TYPE mt={0};
        check("still connected",IPin_ConnectedTo(out,&p));
        put("still sink %d\r\n",p==&sink);
        check("retained type",IPin_ConnectionMediaType(out,&mt));
        if(mt.pbFormat) put("retained rate %d\r\n",
            ((WAVEFORMATEX*)mt.pbFormat)->nSamplesPerSec);
        formats(out);
        wave.wfx.nSamplesPerSec=22050;
        check("change rate",IPin_ReceiveConnection(in,&source,&t));
        mt.pbFormat=NULL;
        check("changed type",IPin_ConnectionMediaType(out,&mt));
        if(mt.pbFormat) put("changed rate %d\r\n",
            ((WAVEFORMATEX*)mt.pbFormat)->nSamplesPerSec);
        check("changed accept",IPin_QueryAccept(out,&mt));
        formats(out);
        check("changed pause",IBaseFilter_Pause(f));
        check("changed run",IBaseFilter_Run(f,0));
        check("changed stop",IBaseFilter_Stop(f));
        check("disconnect changed",IPin_Disconnect(in));
        wave.wfx.nSamplesPerSec=44100;
        check("same rate",IPin_ReceiveConnection(in,&source,&t));
        check("disconnect again",IPin_Disconnect(in));
    }
    check("disconnect Out",IPin_Disconnect(out));
    wave.wfx.nChannels=1;
    wave.wfx.nSamplesPerSec=22050;
    {
        static DWORD rates[]={8000,11025,12000,16000,22050,24000,32000,44100,48000,12345};
        for(i=0;i<10;i++) {
            wave.wfx.nSamplesPerSec=rates[i];
            put("rate %d ",rates[i]);
            check("accept",IPin_QueryAccept(in,&t));
            check("attach",IPin_ReceiveConnection(in,&source,&t));
            formats(out);
            check("detach",IPin_Disconnect(in));
        }
    }
    wave.wfx.nSamplesPerSec=44100;
    wave.wfx.nChannels=3;
    check("three attach",IPin_ReceiveConnection(in,&source,&t));
    formats(out);
    check("three detach",IPin_Disconnect(in));
    IMemAllocator_Release(a);
    IMemAllocator_Release(output);
    IMemInputPin_Release(input);
    IPin_Release(in);
    IPin_Release(out);
    IBaseFilter_Release(f);
}

void start(void)
{
    log_file=CreateFileA("C:\\PRB\\LAYER3.TXT",GENERIC_WRITE,FILE_SHARE_READ,
                         NULL,CREATE_ALWAYS,0,NULL);
    CoInitialize(NULL);
    probe();
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
