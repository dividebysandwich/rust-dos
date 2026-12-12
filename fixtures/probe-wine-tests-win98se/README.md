# Wine's conformance tests on Windows 98 SE

The test programs that `tests/win32/conformance_tests.rs` builds from
Wine's test files for MSACM32, AVIFIL32, MSVFW32, D3DXOF and QUARTZ,
run on Windows 98 SE in 86Box. Where rust-dos's results differ from
these, the check is a difference from Windows 98 SE, not a check that
only Windows NT passes.

Each `results-<dll>-<test>.txt` is one program's output, with CRLF
turned into LF: Wine's summary line, the checks that failed and the
tests skipped, then the exit code `runfix` adds.

| Program | Windows 98 SE |
| --- | --- |
| `msacm32/msacm` | 432 checks, 0 failures |
| `avifil32/api` | 73 checks, 0 failures |
| `msvfw32/msvfw` | 12 checks, 0 failures |
| `d3dxof/d3dxof` | 48 checks, 0 failures |
| `quartz/avisplitter` | 13 checks, 0 failures, 1 skipped |
| `quartz/dsoundrender` | 41 checks, 0 failures |
| `quartz/filtergraph` | 126 checks, 1 failure |
| `quartz/filtermapper` | 383 checks, 0 failures |
| `quartz/memallocator` | 10 checks, 0 failures |
| `quartz/misc` | 1102 checks, 0 failures, 1 skipped |
| `quartz/referenceclock` | 15 checks, 0 failures |
| `quartz/videorenderer` | 39 checks, 0 failures |

`msacm` runs 43 checks for each ACM driver: Windows 98 SE has nine,
rust-dos three. `filtergraph.c:50` fails as RenderFile gives
VFW_S_PARTIAL_RENDER (0x40258): part of the film wasn't rendered, for
a reason the log doesn't show. `avisplitter.c:226` skips, as the test
logs that `test.avi` "is not an avi riff file", though the file starts
with "RIFF" and "AVI "; the log doesn't say why. `misc.c:114` skips
the end of one aggregation test, as the filter graph has no
IGraphConfig: both objects were made (lines 65 and 83 would skip
otherwise), and its QueryInterface for IGraphConfig gave no interface,
which the test accepts through `broken()` (its comment says that
IGraphConfig came with DirectShow 9).

The test sources of the D3DXOF and QUARTZ programs are added to
`tests/conformance/` by #3994 and #3997.

## The run

The programs are built as the conformance test builds them, with the
compiler and options `tests/conformance/README.md` gives, from the
files in `tests/conformance/` (the ones its `.log` files in
`target/conformance/<dll>/` name). Each runs on its own fresh copy of
the standard Windows 98 SE machine of
[guest-probes.md](../../docs/guest-probes.md), in 86Box 6.0, as
`C:\WT\TEST.EXE`, with the conformance test's own `test.avi` beside
it as `C:\WT\TEST.AVI` (QUARTZ's `filtergraph` and `avisplitter` play
it).

WIN.INI's `run=` line takes no arguments, so `runfix.c` (built by
`build.sh`) starts the program: it runs `C:\WT\TEST.EXE` in `C:\WT`
with its output in `C:\WT\OUT.TXT`, waits up to 15 minutes, and adds
its exit code and `done`:

```
rust-dos-lock shared --name guest-probe-wine-test -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put RUNFIX.EXE='C:\WT\RUNFIX.EXE' --put MSACM.EXE='C:\WT\TEST.EXE' \
    --put test.avi='C:\WT\TEST.AVI' --run 'C:\WT\RUNFIX.EXE' \
    --log 'C:\WT\OUT.TXT' --done done --timeout 1000 \
    --out fixtures/probe-wine-tests-win98se/results-msacm32-msacm.txt
```
