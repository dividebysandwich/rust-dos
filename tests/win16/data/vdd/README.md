# Windows 98 SE VDD protected-mode call

Compile the authored Win16 probe with Open Watcom
(`wcl -bt=windows -l=windows -ms vddprobe.c`). Run it on a copy or
overlay of a booted Windows 98 SE disk. The output is VDDPROBE.TXT
in the guest's root. The test checks the VM ID, the callable entry
point, the register result and carry, and the change to text mode.

On booted Windows 98 SE with an S3 Trio, INT 2Fh AX=1683h returned
VM 0001h, and AX=1684h BX=000Ah returned a non-null entry. The far
call with AX=0081h, BX=0001h, and carry set returned:

    AX=0081 BX=0001 CX=1357 DX=2468 SI=55AA DI=C33C FLAGS=0213

The output went from the 640x480 desktop to blank 640x400 text.
The register and carry check does not require the other flags to
match: they can vary with the instructions leading to the call.
This probe does not test restoring the Windows desktop.
