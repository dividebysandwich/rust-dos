"""Play new-game.plan.json with the C runtime's rand() in CIV.EXE answered
by a debug-server override.

    python fixtures/civilization/rand_override.py --mode MODE [--no-charge]
           PLAN --setup svga --exe FILE --work DIR --name NAME --arg game=DIR

It runs fixtures/run.py with the same arguments, and adds one thing: at the
plan's stop at 3000 ms it checks the two functions below by the XXH3-128
of their first 32 bytes and arms an override on rand(). Each time the
machine stops there, it answers before the runner goes on. The folder it
leaves is a run of run.py, so compare.py compares it with a run of the
plan without an override. result.json has an "override" record of the
mode and the calls answered, which compare.py doesn't read.

MODE is one of:

  reimpl    the handler computes rand() and its long multiply itself and
            charges 32 clock counts, the instructions both run;
  callback  the handler has the guest's long multiply do the multiply,
            through POST /api/overrides/call, and charges rand()'s own 14;
  original  every call is answered with {"original": true}, so the guest's
            code runs.

--no-charge leaves out the charge, so emulated time comes out behind the
original's at every call. That run is meant to differ.

It doesn't take run.py's --state-at: the override is armed at the stop
at 3000 ms, which a run from a state skips, and a load clears it.

The addresses are those of the release that files.json lists, loaded by
svga.conf's [autoexec]. Another release, or another [autoexec], loads the
program elsewhere, and the check of the bytes there refuses the run.
"""

import argparse
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import run  # noqa: E402  fixtures/run.py

ARM_MS = 3000
# rand()'s entry, and the long multiply that it calls far.
RAND = 0x282C0
RAND_HASH = "f3f611f684c29ca0ac0a8fd5c4fa2e78"
LMUL = (0x257D, 0x31E4)
LMUL_HASH = "d20577cd1e5878ff72fb9164b286fa46"
CHECKED = 32
SEED = 0x5C38  # The seed's offset in DS.
RAND_OWN = 14  # rand()'s own instructions.
LMUL_OWN = 18  # The multiply's, for a seed whose high word isn't 0.
# rand()'s far call of the multiply returns 15h bytes past its entry.
RETURN_OFFSET = 0x15

need = run.need
Incomplete = run.Incomplete


def read(server, addr, size):
    reply = server.ask("GET", f"/api/memory?addr={addr}&len={size}&format=json")
    return bytes.fromhex(reply["hex"].replace(" ", ""))


def checked(server, addr, size, expected):
    got = run.new_hash()
    got.update(read(server, addr, size))
    need(got.hexdigest() == expected, f"the code at {addr} isn't the one expected", Incomplete)


def word(n):
    return (n & 0xFFFF).to_bytes(2, "little").hex(" ")


class Handler:
    def __init__(self, mode, charge):
        self.mode, self.charge = mode, charge
        self.armed = False
        self.answered = self.calls = 0

    def arm(self, server):
        checked(server, f"phys:{RAND:X}", CHECKED, RAND_HASH)
        checked(server, f"{LMUL[0]:04X}:{LMUL[1]:04X}", CHECKED, LMUL_HASH)
        # The guard is what is there now, so that nothing else loaded
        # at the address later stops the machine.
        guard = read(server, f"phys:{RAND:X}", 6).hex(" ").upper()
        body = {"addr": f"phys:{RAND:X}", "ret": "far", "code": guard, "name": "rand"}
        server.ask("POST", "/api/overrides", body)
        self.armed = True

    def until_resumed(self, server, reply):
        """The stop after a request that resumed the machine."""
        return WAIT(server, f"op={run.at_path(reply, 'op')}&")

    def answer(self, server, stop):
        """Answer one stop at rand(); returns the next stop."""
        override = stop.get("override") or {}
        need(override.get("name") == "rand", f"a stop for {override!r}", Incomplete)
        self.answered += 1
        if self.mode == "original":
            reply = server.ask("POST", "/api/overrides/complete", {"original": True})
            return self.until_resumed(server, reply)
        r = stop["registers"]
        ds, ss, cs = r["ds"], r["ss"], r["cs"]
        sp, ip, bp = int(r["sp"], 16), int(r["ip"], 16), int(r["bp"], 16)
        seed = int.from_bytes(read(server, f"{ds}:{SEED:04X}", 4), "little")
        lo, hi = seed & 0xFFFF, seed >> 16
        if self.mode == "reimpl":
            product = (seed * 0x343FD) & 0xFFFFFFFF
            # What the multiply leaves in BX and CX: the multiplier's low
            # word, and the sum of the cross products.
            extra = {"bx": "43FD", "cx": f"{(hi * 0x43FD + lo * 3) & 0xFFFF:04X}"}
            charge = RAND_OWN + LMUL_OWN
        else:
            # The guest's multiply of the seed by 343FDh, its arguments
            # as rand() pushes them: the seed's low word first.
            body = {
                "addr": f"{LMUL[0]:04X}:{LMUL[1]:04X}",
                "far": True,
                "args": [lo, hi, 0x43FD, 0x0003],
                "timeout_ms": 30000,
            }
            back = server.ask("POST", "/api/overrides/call", body)
            self.calls += 1
            reason = back.get("reason")
            need(reason == "call_return", f"the call back stopped for {reason!r}", Incomplete)
            rr = back["registers"]
            product = int(rr["dx"], 16) << 16 | int(rr["ax"], 16)
            extra = {}
            charge = RAND_OWN
        new = (product + 0x269EC3) & 0xFFFFFFFF
        high = new >> 16
        ax = high & 0x7FFF
        # rand() clears bit 15 with an AND of the high byte: CF, OF, AF
        # and SF clear, ZF and PF from that byte.
        ah = ax >> 8
        flags = int(r["flags"], 16) & ~0x08D5
        if ah == 0:
            flags |= 0x0040
        if bin(ah).count("1") % 2 == 0:
            flags |= 0x0004
        # The stack below SP as rand() leaves it: its pushes, the return
        # address of its far call and the multiply's saved BP.
        below = [bp, ip + RETURN_OFFSET, int(cs, 16), lo, hi, 0x43FD, 0x0003]
        body = {
            "memory": [
                {"addr": f"{ds}:{SEED:04X}", "hex": new.to_bytes(4, "little").hex(" ")},
                {"addr": f"{ss}:{(sp - 14) & 0xFFFF:04X}", "hex": " ".join(map(word, below))},
            ],
            "registers": {"ax": f"{ax:04X}", "dx": f"{high:04X}", "flags": f"{flags:04X}", **extra},
            "charge": charge if self.charge else 0,
        }
        reply = server.ask("POST", "/api/overrides/complete", body)
        return self.until_resumed(server, reply)

    def record(self, server):
        armed = server.ask("GET", "/api/overrides").get("overrides")
        need(self.armed and isinstance(armed, list) and len(armed) == 1, "rand isn't armed", Incomplete)
        entry = armed[0]
        need(entry.get("hits") == self.answered, "the override's hits aren't the answers", Incomplete)
        return {
            "handler": run.hash_file(__file__),
            "mode": self.mode,
            "charge": None if self.mode == "original" else self.charge,
            "rand": f"phys:{RAND:X}",
            "answered": self.answered,
            "calls_back": self.calls,
            "hits": entry.get("hits"),
            "completed": entry.get("completed"),
            "originals": entry.get("originals"),
        }


WAIT, STOP_AT_TIME, PLAY = run.Server.wait, run.stop_at_time, run.play


def main(argv=None):
    parser = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
    parser.add_argument("--mode", choices=("reimpl", "callback", "original"), required=True)
    parser.add_argument("--no-charge", action="store_true")
    if argv is None:
        argv = sys.argv[1:]
    if "-h" in argv or "--help" in argv:
        print(__doc__)
        return 0
    options, rest = parser.parse_known_args(argv)
    if any(arg == "--state-at" or arg.startswith("--state-at=") for arg in rest):
        print("refused: the override isn't armed in a run from a cached state", file=sys.stderr)
        return 20
    if options.no_charge and options.mode == "original":
        print("refused: --no-charge doesn't apply to original", file=sys.stderr)
        return 20
    handler = Handler(options.mode, not options.no_charge)

    def wait(server, query, until=None):
        stop = WAIT(server, query, until)
        while stop.get("reason") == "override":
            stop = handler.answer(server, stop)
        return stop

    def stop_at_time(server, ms, now_ns):
        got = STOP_AT_TIME(server, ms, now_ns)
        if ms == ARM_MS:
            handler.arm(server)
        return got

    def play(server, plan, setup, files, folder, record, result, where="files.json", cache=None):
        PLAY(server, plan, setup, files, folder, record, result, where, cache)
        result["override"] = handler.record(server)

    run.Server.wait, run.stop_at_time, run.play = wait, stop_at_time, play
    return run.main(rest)


if __name__ == "__main__":
    sys.exit(main())
