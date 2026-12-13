# The ACM's codec files on Windows 98 SE

What an installed Windows 98 SE has of the ACM's codecs in its system
directory, for #4152: Crimson Skies' setup looks for MSADP32.ACM there.

`codecs.py` reads the installed Windows 98 SE disk image that
`tools/guest_probe.py` runs probes on
([guest-probes.md](../../docs/guest-probes.md)) with
`tools/fat_image.py`. It lists `WINDOWS\SYSTEM`'s `*.ACM` files and
MSACM32.DLL with their sizes. For MSADP32.ACM and IMAADP32.ACM it
gives, from their version resources, the file version, dwFileOS,
dwFileType and dwFileSubtype, and from their headers the image base,
the entry point and the exports. It needs pefile.

    python fixtures/probe-acm-codec-files/codecs.py W98SE.IMG

`results-win98se.txt` is its output. Both codecs are 4.3.0.1998
(4.03.1998), VOS_DOS_WINDOWS32 (10004h), VFT_DRV with
VFT2_DRV_INSTALLABLE (3 and 8), with no entry point and one export,
DriverProc. Their bases are 75D80000h and 75DA0000h.
