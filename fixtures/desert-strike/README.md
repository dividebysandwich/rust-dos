# Desert Strike — Return to the Gulf

DOS CD release, version unknown, no additional patches. Use the extracted
disc root containing `DESERT.EXE` as `game` and the single-track CD's CUE
sheet beside its BIN file as `disc`. Launch from D: as the CD requires.

The stops cover the opening sequence through the Gremlin logo.

## Intro

    python fixtures/run.py fixtures/desert-strike/intro.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

From power-on with no input, 30000 cycles, 16 MB and an S3 card. The
clock starts at 1995-04-11 12:34:56. C: uses an overlay and D: mounts
the disc read-only. This checks only the first 15 seconds.

### Results

One run of main at 6c76e9f86.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000783 | 23884288 | `d3f65e4f283576a44be7b111bb25e61b` | `fa92ffa3a218a4abceac598d5e2402cf` | 7042 |
| 2500 | 2500000016 | 61557797 | `a0170cf46b7699e74c905816f20eb5ed` | `fa92ffa3a218a4abceac598d5e2402cf` | 4103 |
| 5000 | 5000000016 | 125905686 | `93d30a32d978dc9be1fc45e8b1d59626` | `fa92ffa3a218a4abceac598d5e2402cf` | 2248 |
| 7500 | 7500000016 | 190553197 | `7eae76aa0467dc4df803432b2ba8a74f` | `fa92ffa3a218a4abceac598d5e2402cf` | 6443 |
| 10000 | 10000000016 | 255470892 | `190bd6977d434e024efd42718ff57e7f` | `fa92ffa3a218a4abceac598d5e2402cf` | 16239 |
| 15000 | 15000000016 | 385355951 | `190bd6977d434e024efd42718ff57e7f` | `fa92ffa3a218a4abceac598d5e2402cf` | 19820 |
