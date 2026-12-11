# Probe: reading the whole VGA DAC through the debug server

`dac.asm` sets mode 13h, writes DAC entry 10h = (00,3F,00) and entry
C8h = (3F,00,00), and halts. `probe.py` builds it with nasm, runs it in
the rust-dos program it is given with `--deterministic` to 2000 ms, and
prints the DAC as `/api/status` gives it (`video.vga.dac`) and as
`GET /api/vga/dac` does:

```
python fixtures/probe-debug-vga-dac/probe.py RUST_DOS
```

It needs `nasm` on `PATH`. It starts the program with
`--debug-server 127.0.0.1:0` and its own `--log`, in a temporary folder
that it deletes at the end.

`results.txt` is its output with a release build of main (1.10.1,
dc7da15) and of 166f23ad4. What it shows:

- On main the status has the first 64 entries only, so entry C8h isn't
  there, and `/api/vga/dac` is a 404.
- At 166f23ad4, `/api/vga/dac` has all 256: entry 10h is 003F00 and C8h
  is 3F0000, with 6 bits a component, the mask FFh, the write state and
  the write index at C9h, past the last entry written.
