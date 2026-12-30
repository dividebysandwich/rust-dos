# Great Adventures: Pirate Ship (1997)

The CD release, version unknown, installed on built-in Windows 98 SE.
The installed drive has `Program Files` and `WINDOWS` at its root.
The disc is mounted in D:, and the installation is mounted in C: with
a writable overlay.

The `s3` setup starts `START32.EXE` from power-on. It uses an S3 Trio,
Pentium II, 64 MB and a 16-bit desktop. The 32-bit projector joins
`XOBGLU16.DLL` through flat thunks, then calls `KERNEL32.MapSLFix` to
translate 16-bit pointers. The log shows those calls. At 45 emulated
seconds the crew sign-in book is visible.

```sh
python fixtures/run.py fixtures/great-adventures-pirate-ship/intro.plan.json \
  --setup s3 --exe EXE --work WORK --name NAME --arg game=INSTALL --arg disc=ISO
```

On `d8778aae4`, the 15, 30 and 45 second frame hashes are
`424d4c13dd35d93026566d2d6d51d2bc`, `94468c748eaa0ca29ceae45dc6f24e0c`
and `0f4241ee5c11f7bf0e0b358ee73559fa`, respectively.

## Scene: credits

`credits.plan.json` with the setup `s3-credits` plays the disc's
`credits.mov` in QuickTime 2.1.2's PLAY32 on a desktop of 800x600 in 16-bit
color, at 200000 cycles. The film is 640x480 in Apple Video, which
`RPZA32.QTC` decodes, and the game fix `quicktime-rpza-bars` patches that DLL
as it loads (`fixtures/probe-quicktime-rpza`).

```sh
python fixtures/run.py fixtures/great-adventures-pirate-ship/credits.plan.json \
  --setup s3-credits --exe EXE --work WORK --name NAME --arg game=INSTALL --arg disc=ISO
```

Results (`compare.py --table`), of the code this table came with. Two runs
were identical. At b38f7938d seven of the pictures (10 to 16 s and 44 to
56 s) have strips 4 pixels high at the film's right edge that are black or
belong to another row, and the other seven are the same.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000005 | 2312867 | `d11a127022ebf57538f5861ba28174ca` | `e39be1610367f6f2814cbc33b1275828` | 0 |
| 12000 | 12000000005 | 28593328 | `d11a127022ebf57538f5861ba28174ca` | `f985171666b77ddee49814cdd63167bc` | 32768 |
| 16000 | 16000000005 | 39814413 | `789a6534ddcc4089a9fa1d432e6077e7` | `b358e20f197b229b2cb978ed11e805f0` | 32768 |
| 20000 | 20000000005 | 46093301 | `f85656355fe1bf1c64d42358ddf7881d` | `f8812b9f060a4371de4633aaefa98f2d` | 32768 |
| 24000 | 24000000005 | 63079765 | `3ab799face6d068dc3e9b773e90d1514` | `18131686865e3cd96e296a6262d154eb` | 32698 |
| 28000 | 28000000005 | 99830441 | `e64c2d974be53fc022e721d76de89d4d` | `e20bbe9b759aaa045e3457aa09d4c383` | 32658 |
| 32000 | 32000000005 | 116745868 | `fe98da8165422c25105e7a4eba697ee9` | `e879ad654aaa45eeef43de9a15142c55` | 32718 |
| 36000 | 36000000005 | 130311409 | `f8d65f64f450398be0366bfae73b6ee4` | `9a10aff13c85f59a830811aa84aff449` | 32728 |
| 40000 | 40000528630 | 146702099 | `33019e69c6fa3b678c5e58b812a5160f` | `49a29601b13b957953428aea57f5f537` | 32618 |
| 44000 | 44000000005 | 164085208 | `fd4c71450fb1fa8ce3113efa6e7c341a` | `a9626d6f71aaf8b232c449d70c67b3c0` | 29948 |
| 48000 | 48000000005 | 181927224 | `50048a90256d27af15031c1440d9861c` | `589bd93932fd5ffcf874aca1b0ffcdb3` | 32053 |
| 52000 | 52000000005 | 199794384 | `faaccab1deadb297b7b1ee0e852891a9` | `d3823049e6489e8649d06cfe3bb2eaf4` | 32289 |
| 56000 | 56000000005 | 220458934 | `4f5c673db85373a9e3196bd30d7e2acb` | `41008c3ba36633e397c07e92f759a231` | 32219 |
| 60000 | 60000000005 | 241947540 | `7da6c1f78727c5506df2e4743fa84c44` | `8d3001ffadc0388c857557aaad7c24ca` | 32458 |
