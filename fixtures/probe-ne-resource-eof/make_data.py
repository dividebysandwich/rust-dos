"""Write data.bin, the probe's resource: 1000 bytes, byte i being
(7 * i + 1) mod 256."""
open("data.bin", "wb").write(bytes((i * 7 + 1) & 0xFF for i in range(1000)))
