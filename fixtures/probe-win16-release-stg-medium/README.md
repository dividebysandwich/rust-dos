# Win16 ReleaseStgMedium

AFL Finals Fever passes an empty storage medium when opening
the coin toss. Win16 OLE2 ordinal 32 takes a far pointer to a
twelve-byte STGMEDIUM. The type and value fields each occupy
four bytes, including for a word-sized global handle.

The global probe sends a global handle with and without an
owner, an empty medium and a type with a nonzero high word.
Windows 98 SE clears the entire type field. The global handle,
its allocation and the owner pointer retain their exact
values. The owner sees no QueryInterface, AddRef or Release
call.

The native FILE probe checks the filename pointer and its
buffer with a saved far pointer. The allocator still owns
the same 20-byte buffer, and the filename and file survive.
The kinds probe uses genuine IStream and IStorage objects,
a bitmap and a metafile with its global picture block. The
type clears in each case. The stream and storage pointers
and controlled reference counts are preserved. GetObject
still reads the bitmap. The metafile picture block keeps
its size, and CopyMetaFile succeeds before and after the
call. The custom stream probe supplies a probe-owned
IUnknown to check the type change and value field separately.

Build with Open Watcom for 16-bit Windows:

    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MWIDTH.EXE global.c ole2.lib compobj.lib
    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MFILE.EXE file.c ole2.lib compobj.lib
    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MKINDS.EXE kinds.c ole2.lib compobj.lib storage.lib
    wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=MSTREAM.EXE stream.c ole2.lib compobj.lib

Place the executables on a private CD at D:. Create C:\PRB
and run them. Read C:\PRB\MWIDTH.TXT, C:\PRB\MFILE.TXT,
C:\PRB\MKINDS.TXT and C:\PRB\MSTREAM.TXT after their final
lines, "done".

The probes supply every medium, handle and callback argument
and measure Win16 call effects on their own data. They use
the installed Windows 98 SE image booted from C: in rust-dos
b38f7938d with built-in Windows and game fixes disabled. The
boot configuration is in fixtures/probe-win16-read-class-stream.
The boot log reports "[BOOT] Booting from drive C: at startup".
The probes ran on private overlays. The FAT reader extracts
their authored log files.

## Original game replay

Follow the original disc preparation in
fixtures/probe-win16-read-class-stream/afl/README.md. Run from
the repository root under the shared run lock with the two
builds in directories named for their revisions. Give the
runner the coin-toss plan and the baseline executable first:

    python fixtures/probe-win16-read-class-stream/afl/replay-original-disc.py --plan fixtures/probe-win16-read-class-stream/afl/coin-toss.plan.json OUTPUT_DIR INSTALLED_DIR ORIGINAL_CUE BASELINE_EXE CANDIDATE_EXE

The runner verifies the original disc tracks, its subchannel
file and the installed files listed in the fixture. The
baseline waits for the missing Win16 call after the Toss menu
is ready. The candidate waits for a live first-quarter frame
and the Quit prompt. It sends N and captures resumed play
two and a half emulated seconds after the prompt. Only
authored plans, file identities and frame hashes are kept.
