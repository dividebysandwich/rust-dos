"""Read and write files on a FAT12, FAT16 or FAT32 disk image.

    python tools/fat_image.py IMAGE ls [DIR]
    python tools/fat_image.py IMAGE get PATH OUT
    python tools/fat_image.py IMAGE put HOSTFILE PATH
    python tools/fat_image.py IMAGE rm PATH

The image is a floppy (a boot sector with a BPB at its start) or a hard
disk with a master boot record, whose first primary FAT partition is
used: the one an installed DOS or Windows boots from, drive C:. Paths
take / or \\, an optional drive letter, and match a file's short name
or its long name, in any case. Files and folders that this writes get
8.3 names only, with no long name, and folders on the way that aren't
there are made.

A FAT32 volume's free-cluster count and hint in its FSInfo sector are
set to "unknown" (FFFFFFFFh) after a write, which the FAT32
specification allows and DOS and Windows then count again.
"""

import argparse
import datetime
import struct
import sys

FAT_TYPES = {0x01, 0x04, 0x06, 0x0B, 0x0C, 0x0E}
FREE, DELETED, LFN = 0x00, 0xE5, 0x0F
ATTR_DIR, ATTR_ARCHIVE, ATTR_VOLUME = 0x10, 0x20, 0x08
SHORT_CHARS = set(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!#$%&'()-@^_`{}~")


class FatError(Exception):
    pass


def has_bpb(sector):
    """Whether a sector is a FAT boot sector: a jump, then a BPB with a
    sector size and cluster size that FAT allows."""
    if sector[0] not in (0xEB, 0xE9):
        return False
    bps = struct.unpack_from("<H", sector, 11)[0]
    spc = sector[13]
    return bps in (512, 1024, 2048, 4096) and spc and spc & (spc - 1) == 0


def find_volume(image):
    """The byte offset of the FAT volume in an image: 0 for a floppy, or
    the start of the first FAT partition in the master boot record, the
    active one first."""
    with open(image, "rb") as f:
        mbr = f.read(512)
    if len(mbr) < 512:
        raise FatError(f"{image}: shorter than a sector")
    entries = []
    if mbr[510:512] == b"\x55\xaa":
        for i in range(4):
            e = mbr[446 + 16 * i : 462 + 16 * i]
            start = struct.unpack_from("<I", e, 8)[0]
            if e[4] in FAT_TYPES and start:
                entries.append((e[0] != 0x80, start))
    if entries:
        return min(entries)[1] * 512
    if has_bpb(mbr):
        return 0
    raise FatError(f"{image}: no FAT partition and no FAT boot sector")


def short_name(name):
    """The 11 bytes of an 8.3 name's directory entry. Raises FatError for
    a name that has no 8.3 form as it is."""
    upper = name.upper()
    base, dot, ext = upper.partition(".")
    raw = (base + ext).encode("ascii", "replace")
    if (not base or len(base) > 8 or len(ext) > 3 or "." in ext
            or (dot and not ext) or any(c not in SHORT_CHARS for c in raw)):
        raise FatError(f"{name!r} isn't an 8.3 name")
    return base.ljust(8).encode("ascii") + ext.ljust(3).encode("ascii")


def split_path(path):
    """A guest path's parts, without the drive letter."""
    if len(path) >= 2 and path[1] == ":":
        path = path[2:]
    return [p for p in path.replace("\\", "/").split("/") if p]


def dos_time(when):
    time = (when.hour << 11) | (when.minute << 5) | (when.second // 2)
    date = ((when.year - 1980) << 9) | (when.month << 5) | when.day
    return time, date


class Entry:
    """A file's or folder's directory entry, with where it is in the image
    and the offsets of the long-name entries before it."""

    def __init__(self, raw, offset, lfn_offsets, long_name):
        self.raw = raw
        self.offset = offset
        self.lfn_offsets = lfn_offsets
        base = raw[:8].decode("cp437").rstrip()
        ext = raw[8:11].decode("cp437").rstrip()
        if raw[0] == 0x05:
            base = "\xe5" + base[1:]
        self.short = base + ("." + ext if ext else "")
        self.name = long_name or self.short
        self.attr = raw[11]
        self.size = struct.unpack_from("<I", raw, 28)[0]

    @property
    def cluster(self):
        hi = struct.unpack_from("<H", self.raw, 20)[0]
        lo = struct.unpack_from("<H", self.raw, 26)[0]
        return (hi << 16) | lo

    @property
    def is_dir(self):
        return bool(self.attr & ATTR_DIR)

    def matches(self, name):
        n = name.upper()
        return n == self.short.upper() or n == self.name.upper()


class Volume:
    """A FAT volume in an image file, opened for reading, or for writing
    too with write=True. Use it in a `with` block, or call close(): a
    write reaches the image's FATs at flush() or close()."""

    def __init__(self, image, write=False, offset=None):
        self.f = open(image, "r+b" if write else "rb")
        try:
            self.base = find_volume(image) if offset is None else offset
            self._read_bpb()
        except Exception:
            self.f.close()
            raise
        self.dirty = False
        self.hint = 2

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        if self.f.closed:
            return
        try:
            self.flush()
        finally:
            self.f.close()

    def _read_bpb(self):
        b = self.read_at(self.base, 512)
        if not has_bpb(b):
            raise FatError("no FAT boot sector at the volume's start")
        self.bps = struct.unpack_from("<H", b, 11)[0]
        self.spc = b[13]
        reserved = struct.unpack_from("<H", b, 14)[0]
        self.nfats = b[16]
        root_entries = struct.unpack_from("<H", b, 17)[0]
        total = struct.unpack_from("<H", b, 19)[0] or struct.unpack_from("<I", b, 32)[0]
        fat_sectors = struct.unpack_from("<H", b, 22)[0] or struct.unpack_from("<I", b, 36)[0]
        root_sectors = (root_entries * 32 + self.bps - 1) // self.bps
        data_start = reserved + self.nfats * fat_sectors + root_sectors
        self.clusters = (total - data_start) // self.spc
        if self.clusters < 4085:
            self.kind = 12
        elif self.clusters < 65525:
            self.kind = 16
        else:
            self.kind = 32
        self.csize = self.spc * self.bps
        self.fat_offset = self.base + reserved * self.bps
        self.fat_bytes = fat_sectors * self.bps
        self.data_offset = self.base + data_start * self.bps
        if self.kind == 32:
            self.root_cluster = struct.unpack_from("<I", b, 44)[0]
            self.fsinfo = struct.unpack_from("<H", b, 48)[0]
            self.root_offset = None
            self.root_size = 0
        else:
            self.root_cluster = 0
            self.fsinfo = 0
            self.root_offset = self.base + (reserved + self.nfats * fat_sectors) * self.bps
            self.root_size = root_entries * 32
        self.fat = bytearray(self.read_at(self.fat_offset, self.fat_bytes))
        self.eoc = {12: 0xFFF, 16: 0xFFFF, 32: 0x0FFFFFFF}[self.kind]

    def read_at(self, offset, size):
        self.f.seek(offset)
        return self.f.read(size)

    def write_at(self, offset, data):
        self.f.seek(offset)
        self.f.write(data)

    # The FAT.

    def get(self, n):
        if self.kind == 12:
            v = struct.unpack_from("<H", self.fat, n + n // 2)[0]
            return v >> 4 if n & 1 else v & 0xFFF
        if self.kind == 16:
            return struct.unpack_from("<H", self.fat, n * 2)[0]
        return struct.unpack_from("<I", self.fat, n * 4)[0] & 0x0FFFFFFF

    def set(self, n, value):
        if self.kind == 12:
            i = n + n // 2
            v = struct.unpack_from("<H", self.fat, i)[0]
            v = (v & 0x000F) | (value << 4) if n & 1 else (v & 0xF000) | value
            struct.pack_into("<H", self.fat, i, v)
        elif self.kind == 16:
            struct.pack_into("<H", self.fat, n * 2, value)
        else:
            old = struct.unpack_from("<I", self.fat, n * 4)[0]
            struct.pack_into("<I", self.fat, n * 4, (old & 0xF0000000) | value)
        self.dirty = True

    def is_end(self, n):
        return n >= self.eoc - 7

    def chain(self, first):
        out = []
        n = first
        while 2 <= n < self.clusters + 2:
            out.append(n)
            if len(out) > self.clusters:
                raise FatError(f"cluster chain from {first} loops")
            n = self.get(n)
        if out and not self.is_end(n):
            raise FatError(f"cluster chain from {first} runs to {n:#x}")
        return out

    def allocate(self, count):
        """Mark `count` free clusters as one chain and return them."""
        out = []
        n = self.hint
        for _ in range(self.clusters):
            if len(out) == count:
                break
            if self.get(n) == 0:
                out.append(n)
            n = n + 1 if n + 1 < self.clusters + 2 else 2
        if len(out) < count:
            raise FatError("the volume is full")
        for a, b in zip(out, out[1:] + [self.eoc]):
            self.set(a, b)
        self.hint = n
        return out

    def free(self, first):
        for n in self.chain(first):
            self.set(n, 0)

    def cluster_offset(self, n):
        return self.data_offset + (n - 2) * self.csize

    def flush(self):
        if not self.dirty:
            return
        for i in range(self.nfats):
            self.write_at(self.fat_offset + i * self.fat_bytes, bytes(self.fat))
        if self.kind == 32 and self.fsinfo not in (0, 0xFFFF):
            at = self.base + self.fsinfo * self.bps
            sector = self.read_at(at, 512)
            if sector[0:4] == b"RRaA" and sector[484:488] == b"rrAa":
                self.write_at(at + 488, b"\xff" * 8)
        self.f.flush()
        self.dirty = False

    # Directories.

    def _dir_slots(self, cluster):
        """(offset, size) of each part of a folder: its clusters, or the
        fixed root folder of FAT12 and FAT16 for cluster 0."""
        if cluster == 0 and self.kind != 32:
            return [(self.root_offset, self.root_size)]
        if cluster == 0:
            cluster = self.root_cluster
        return [(self.cluster_offset(n), self.csize) for n in self.chain(cluster)]

    def entries(self, cluster=0):
        """The entries of a folder (0 for the root), without the volume
        label, deleted entries and long-name parts."""
        out = []
        lfn, lfn_offsets = {}, []
        for offset, size in self._dir_slots(cluster):
            data = self.read_at(offset, size)
            for i in range(0, size, 32):
                raw = data[i : i + 32]
                if raw[0] == FREE:
                    return out
                if raw[0] == DELETED:
                    lfn, lfn_offsets = {}, []
                    continue
                if raw[11] == LFN:
                    part = (raw[1:11] + raw[14:26] + raw[28:32]).decode("utf-16-le", "replace")
                    lfn[raw[0] & 0x1F] = part.split("\0")[0]
                    lfn_offsets.append(offset + i)
                    continue
                if raw[11] & ATTR_VOLUME:
                    lfn, lfn_offsets = {}, []
                    continue
                long_name = "".join(lfn[k] for k in sorted(lfn))
                out.append(Entry(raw, offset + i, lfn_offsets, long_name))
                lfn, lfn_offsets = {}, []
        return out

    def find(self, cluster, name):
        for e in self.entries(cluster):
            if e.matches(name):
                return e
        return None

    def lookup(self, path):
        """The entry of a path, or None if it isn't there."""
        cluster, entry = 0, None
        for part in split_path(path):
            if entry is not None and not entry.is_dir:
                return None
            entry = self.find(cluster, part)
            if entry is None:
                return None
            cluster = entry.cluster
        return entry

    def _new_entry(self, cluster, raw):
        """Write a 32-byte entry into the first free slot of a folder,
        growing a folder of clusters by one where it is full."""
        slots = self._dir_slots(cluster)
        for offset, size in slots:
            data = self.read_at(offset, size)
            for i in range(0, size, 32):
                if data[i] in (FREE, DELETED):
                    self.write_at(offset + i, raw)
                    # A free entry ends the folder: keep the one after
                    # this free, so stale bytes there don't show up.
                    if data[i] == FREE and i + 32 < size:
                        self.write_at(offset + i + 32, b"\0")
                    return offset + i
        if cluster == 0 and self.kind != 32:
            raise FatError("the root folder is full")
        last = self.chain(cluster or self.root_cluster)[-1]
        (new,) = self.allocate(1)
        self.set(last, new)
        self.write_at(self.cluster_offset(new), raw + bytes(self.csize - 32))
        return self.cluster_offset(new)

    @staticmethod
    def _raw_entry(name, attr, cluster, size, when):
        time, date = dos_time(when)
        return short_name(name) + struct.pack(
            "<BBBHHHHHHHI", attr, 0, 0, time, date, date, cluster >> 16, time, date,
            cluster & 0xFFFF, size,
        )

    def _folder(self, parts, make, when):
        """The first cluster of the folder that `parts` names (0 for the
        root), making the ones that aren't there if `make`."""
        cluster = 0
        for part in parts:
            e = self.find(cluster, part)
            if e is None:
                if not make:
                    raise FatError(f"no folder {part!r}")
                e = self._mkdir(cluster, part, when)
            elif not e.is_dir:
                raise FatError(f"{part!r} is a file")
            cluster = e.cluster
        return cluster

    def _mkdir(self, parent, name, when):
        short_name(name)  # check the name before taking a cluster
        (n,) = self.allocate(1)
        parent_ref = 0 if parent in (0, self.root_cluster) else parent
        block = bytearray(self.csize)
        block[0:32] = self._raw_entry("X", ATTR_DIR, n, 0, when)
        block[0:11] = b".          "
        block[32:64] = self._raw_entry("X", ATTR_DIR, parent_ref, 0, when)
        block[32:43] = b"..         "
        self.write_at(self.cluster_offset(n), bytes(block))
        offset = self._new_entry(parent, self._raw_entry(name, ATTR_DIR, n, 0, when))
        return Entry(self.read_at(offset, 32), offset, [], "")

    # Files.

    def read_file(self, path):
        e = self.lookup(path)
        if e is None or e.is_dir:
            raise FatError(f"no file {path}")
        data = b"".join(self.read_at(self.cluster_offset(n), self.csize)
                        for n in self.chain(e.cluster))
        if len(data) < e.size:
            raise FatError(f"{path}: {e.size} bytes, but its clusters hold {len(data)}")
        return data[: e.size]

    def write_file(self, path, data, when=None):
        """Write a file, replacing one of that name, and make the folders
        on the way."""
        when = when or datetime.datetime.now()
        parts = split_path(path)
        if not parts:
            raise FatError("no file name")
        # Check the names of what may be made before any folder is made
        # or cluster taken. A part that is there already may have a long
        # name only.
        for i, part in enumerate(parts):
            try:
                short_name(part)
            except FatError:
                if self.lookup("/".join(parts[: i + 1])) is None:
                    raise
        folder = self._folder(parts[:-1], True, when)
        old = self.find(folder, parts[-1])
        if old is not None and old.is_dir:
            raise FatError(f"{path} is a folder")
        if old is not None and old.cluster:
            self.free(old.cluster)
        clusters = self.allocate((len(data) + self.csize - 1) // self.csize) if data else []
        padded = data + bytes(-len(data) % self.csize)
        for i, n in enumerate(clusters):
            self.write_at(self.cluster_offset(n), padded[i * self.csize : (i + 1) * self.csize])
        first = clusters[0] if clusters else 0
        if old is None:
            raw = self._raw_entry(parts[-1], ATTR_ARCHIVE, first, len(data), when)
            self._new_entry(folder, raw)
        else:
            raw = bytearray(old.raw)
            time, date = dos_time(when)
            struct.pack_into("<HHHHI", raw, 20, first >> 16, time, date, first & 0xFFFF, len(data))
            struct.pack_into("<H", raw, 18, date)
            self.write_at(old.offset, bytes(raw))
        self.flush()

    def delete(self, path):
        """Delete a file. Returns False if it wasn't there."""
        e = self.lookup(path)
        if e is None:
            return False
        if e.is_dir:
            raise FatError(f"{path} is a folder")
        if e.cluster:
            self.free(e.cluster)
        for offset in e.lfn_offsets + [e.offset]:
            self.write_at(offset, bytes([DELETED]))
        self.flush()
        return True


def main():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument("image")
    sub = p.add_subparsers(dest="command", required=True)
    ls = sub.add_parser("ls", help="list a folder")
    ls.add_argument("path", nargs="?", default="")
    get = sub.add_parser("get", help="copy a file out")
    get.add_argument("path")
    get.add_argument("out")
    put = sub.add_parser("put", help="copy a file in")
    put.add_argument("host")
    put.add_argument("path")
    rm = sub.add_parser("rm", help="delete a file")
    rm.add_argument("path")
    a = p.parse_args()
    try:
        with Volume(a.image, write=a.command in ("put", "rm")) as v:
            if a.command == "ls":
                cluster = 0
                if split_path(a.path):
                    e = v.lookup(a.path)
                    if e is None or not e.is_dir:
                        sys.exit(f"no folder {a.path}")
                    cluster = e.cluster
                for e in v.entries(cluster):
                    kind = "<DIR>" if e.is_dir else f"{e.size:>10}"
                    print(f"{e.short:<12} {kind:>10}  {e.name}")
            elif a.command == "get":
                with open(a.out, "wb") as f:
                    f.write(v.read_file(a.path))
            elif a.command == "put":
                with open(a.host, "rb") as f:
                    v.write_file(a.path, f.read())
            elif a.command == "rm":
                if not v.delete(a.path):
                    sys.exit(f"no file {a.path}")
    except FatError as e:
        sys.exit(f"{a.image}: {e}")


if __name__ == "__main__":
    main()
