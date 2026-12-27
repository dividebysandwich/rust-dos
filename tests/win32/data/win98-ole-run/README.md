# OleRun on Windows 98 SE

Compile probe.c as an i386 Windows program with MinGW, using
probe_entry as the stdcall entry point. Copy only the resulting program
onto a floppy image and run it inside booted Windows 98 SE. The
results.txt file transcribes the message box from Windows 98 SE
4.10.2222 A running in rust-dos. It comes from the program's synthetic
COM object and does not include any Windows or game files.

Q is QueryInterface for IRunnableObject. R is Run called on the
returned interface with a null binding context. L is Release on the
same interface. The probe returns different interface pointers so
passing the controlling IUnknown to Run or Release would be detected.

The vtable-swap scenario leaves the interface address unchanged when Run
replaces its vtable. P denotes a call to the old Release method. The
recorded results predate this added scenario.
