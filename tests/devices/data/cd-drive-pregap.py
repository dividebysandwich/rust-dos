"""Read-only probe: what a real drive returns for reads of the first
track's pregap (LBA -150 to -1) and for one unreadable sector.

Run from an elevated terminal:  python cd-drive-pregap.py DRIVE [UNREADABLE_LBA]
DRIVE is the drive's letter. UNREADABLE_LBA, if given, is a sector of
the disc that the drive can't read.
Sends only INQUIRY, READ TOC, READ CD, READ CD MSF and READ(10).
"""
import ctypes
import hashlib
import sys
import time
from ctypes import wintypes

IOCTL_SCSI_PASS_THROUGH = 0x4D004
SCSI_IOCTL_DATA_IN = 1
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
FILE_SHARE_READ = 1
FILE_SHARE_WRITE = 2
OPEN_EXISTING = 3
DATA_MAX = 2352 * 2
SENSE_MAX = 32


class SPT(ctypes.Structure):
    _fields_ = [
        ("Length", wintypes.USHORT),
        ("ScsiStatus", ctypes.c_ubyte),
        ("PathId", ctypes.c_ubyte),
        ("TargetId", ctypes.c_ubyte),
        ("Lun", ctypes.c_ubyte),
        ("CdbLength", ctypes.c_ubyte),
        ("SenseInfoLength", ctypes.c_ubyte),
        ("DataIn", ctypes.c_ubyte),
        ("DataTransferLength", wintypes.ULONG),
        ("TimeOutValue", wintypes.ULONG),
        ("DataBufferOffset", ctypes.c_size_t),
        ("SenseInfoOffset", wintypes.ULONG),
        ("Cdb", ctypes.c_ubyte * 16),
    ]


class SPTBuf(ctypes.Structure):
    _fields_ = [
        ("spt", SPT),
        ("sense", ctypes.c_ubyte * SENSE_MAX),
        ("data", ctypes.c_ubyte * DATA_MAX),
    ]


k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateFileW.restype = wintypes.HANDLE


def open_drive(letter):
    h = k32.CreateFileW(
        "\\\\.\\" + letter.rstrip(":\\") + ":",
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        None,
        OPEN_EXISTING,
        0,
        None,
    )
    if h in (None, wintypes.HANDLE(-1).value):
        sys.exit("cannot open drive (run as administrator): error %d"
                 % ctypes.get_last_error())
    return h


def scsi(h, cdb, length):
    buf = SPTBuf()
    s = buf.spt
    s.Length = ctypes.sizeof(SPT)
    s.CdbLength = len(cdb)
    s.SenseInfoLength = SENSE_MAX
    s.DataIn = SCSI_IOCTL_DATA_IN
    s.DataTransferLength = length
    s.TimeOutValue = 20
    s.SenseInfoOffset = SPTBuf.sense.offset
    s.DataBufferOffset = SPTBuf.data.offset
    for i, b in enumerate(cdb):
        s.Cdb[i] = b
    ret = wintypes.DWORD()
    t0 = time.perf_counter()
    ok = k32.DeviceIoControl(
        wintypes.HANDLE(h), IOCTL_SCSI_PASS_THROUGH,
        ctypes.byref(buf), ctypes.sizeof(buf),
        ctypes.byref(buf), ctypes.sizeof(buf),
        ctypes.byref(ret), None,
    )
    ms = (time.perf_counter() - t0) * 1000
    if not ok:
        return {"ioctl_error": ctypes.get_last_error(), "ms": ms}, b""
    sense = bytes(buf.sense)
    n = s.DataTransferLength
    data = bytes(buf.data[:n])
    out = {"status": s.ScsiStatus, "bytes": n, "ms": ms}
    if s.ScsiStatus:
        out["sense"] = "%X/%02X/%02X" % (sense[2] & 15, sense[12], sense[13])
    if n:
        out["sha1"] = hashlib.sha1(data).hexdigest()[:12]
        out["head"] = data[:16].hex()
        out["distinct"] = len(set(data))
    return out, data


def show(label, r):
    if isinstance(r, tuple):
        r = r[0]
    print(label, " ".join("%s=%s" % (k, ("%.1f" % v) if k == "ms" else v)
                          for k, v in r.items()), flush=True)


def lba_bytes(lba):
    return list((lba & 0xFFFFFFFF).to_bytes(4, "big"))


def msf(lba):
    a = lba + 150
    return [a // 4500, (a // 75) % 60, a % 75]


def read_cd(lba, flags):
    return [0xBE, 0] + lba_bytes(lba) + [0, 0, 1, flags, 0, 0]


def read_cd_msf(lba, flags):
    return [0xB9, 0] + [0] + msf(lba) + msf(lba + 1) + [flags, 0, 0]


def main():
    h = open_drive(sys.argv[1])
    err_lba = int(sys.argv[2]) if len(sys.argv) > 2 else None
    r, d = scsi(h, [0x12, 0, 0, 0, 96, 0], 96)
    print("INQUIRY", d[8:16].decode("ascii", "replace"),
          d[16:32].decode("ascii", "replace"),
          d[32:36].decode("ascii", "replace"), flush=True)
    r, d = scsi(h, [0x43, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0], 0xFF)
    show("READ TOC", r)
    print("TOC", d[: min(len(d), 4 + 8 * 4)].hex(), flush=True)
    show("READ CD lba=0 user", scsi(h, read_cd(0, 0x10), 2048))
    show("READ CD lba=0 raw", scsi(h, read_cd(0, 0xF8), 2352))
    for lba in range(-150, 0):
        m = "%02d:%02d:%02d" % tuple(msf(lba))
        show("MSF %s lba=%d user" % (m, lba), scsi(h, read_cd_msf(lba, 0x10), 2048))
        show("MSF %s lba=%d raw" % (m, lba), scsi(h, read_cd_msf(lba, 0xF8), 2352))
    for lba in (-150, -100, -73, -38, -3, -1):
        show("READ CD lba=%d user" % lba, scsi(h, read_cd(lba, 0x10), 2048))
        show("READ CD lba=%d raw" % lba, scsi(h, read_cd(lba, 0xF8), 2352))
    for lba in (-73, -1):
        cdb = [0x28, 0] + lba_bytes(lba) + [0, 0, 1, 0]
        show("READ(10) lba=%d" % lba, scsi(h, cdb, 2048))
    if err_lba is not None:
        show("ERRSECTOR user", scsi(h, read_cd(err_lba, 0x10), 2048))
        show("ERRSECTOR raw", scsi(h, read_cd(err_lba, 0xF8), 2352))
        show("ERRSECTOR read10", scsi(h, [0x28, 0] + lba_bytes(err_lba) + [0, 0, 1, 0], 2048))
    k32.CloseHandle(wintypes.HANDLE(h))


if __name__ == "__main__":
    main()
