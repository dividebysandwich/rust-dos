# Worms 2 offline Winsock

Use the European multilingual CD rerelease (game version unknown).
Install the game in built-in Windows to `C:\TEAM17\WORMS2` with the
default registry settings, then mount the original mixed-mode CD. The
frontend checks for CD audio on startup. The hashes in `files.json`
identify the inputs for the recorded scene.

```sh
python fixtures/run.py fixtures/worms-2/offline-winsock.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=INSTALLED_C --arg disc=ORIGINAL_CUE
```

The scene starts `FRONTEND.EXE` in built-in Windows 98 SE with software
Voodoo3, Pentium II, 64 MiB and 80000 cycles. It opens Network Play
without a room and stops before attempting any connection. The log
shows two successful calls to `WSAStartup`, one unavailable UDP
socket, and successful `gethostname` and `gethostbyname` calls. The
screen shows `127.0.0.1`.

The main runtime `97a2b3211` gives these counts and picture hashes;
the Winsock room branch runtime `90c529eb3` gives the same results.

| Emulated time (ns) | Instructions | Picture (XXH3-128) |
| ---: | ---: | --- |
| 12000000012 | 1560341 | `699422a8b5976cb796e61f785520142b` |
| 15000000012 | 2038464 | `90b15ee6c43b976913e4f8f1afa6922e` |
