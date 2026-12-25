"""List or extract the entries of a CAFF archive (.cmo3, .can3, .cabr, ...).

Usage: python3 -I tools/re/caff_dump.py FILE [--extract DIR]

The layout is described in docs/reverse-engineering/02-caff-container.md.
"""
import argparse
import pathlib
import struct
import zlib

RAW = 16


class Reader:
    def __init__(self, data):
        self.data, self.pos, self.key = data, 0, 0

    def take(self, n):
        if self.pos + n > len(self.data):
            raise ValueError(f"truncated at {self.pos:#x}")
        self.pos += n
        return self.data[self.pos - n:self.pos]

    def u8(self):
        return self.take(1)[0] ^ (self.key & 0xFF)

    def u32(self):
        return struct.unpack(">I", self.take(4))[0] ^ self.key

    def u64(self):
        # The key is a signed 32-bit number widened to 64 bits before it is combined.
        low = self.key | (0xFFFFFFFF00000000 if self.key & 0x80000000 else 0)
        return struct.unpack(">Q", self.take(8))[0] ^ (self.key << 32 & 0xFFFFFFFFFFFFFFFF | low)

    def string(self):
        size = 0
        while True:
            c = self.u8()
            size = size << 7 | c & 0x7F
            if not c & 0x80:
                return bytes(b ^ (self.key & 0xFF) for b in self.take(size)).decode()


def inflate(data):
    """One streamed zip member: a local header without sizes, then deflate data."""
    if data[:4] != b"PK\x03\x04":
        raise ValueError("compressed entry does not start with a zip local header")
    name, extra = struct.unpack("<HH", data[26:30])
    return zlib.decompressobj(-15).decompress(data[30 + name + extra:])


def entries(data):
    r = Reader(data)
    if r.take(4) != b"CAFF":
        raise ValueError("not a CAFF archive")
    r.take(3 + 4 + 3)  # archive version, format id, format version
    key = struct.unpack(">I", r.take(4))[0]
    r.take(8 + 2 + 2 + 4 + 12 + 8)  # reserved fields and the preview image record
    r.key = key
    for _ in range(r.u32()):
        name, tag, start, size = r.string(), r.string(), r.u64(), r.u32()
        obfuscated, method = r.u8(), r.u8()
        r.take(8)
        body = data[start:start + size]
        if obfuscated:
            body = bytes(b ^ (key & 0xFF) for b in body)
        yield name, tag, method, size, body if method == RAW else inflate(body)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("file", type=pathlib.Path)
    ap.add_argument("--extract", type=pathlib.Path)
    args = ap.parse_args()
    for i, (name, tag, method, size, body) in enumerate(entries(args.file.read_bytes())):
        print(f"{i:4} {name:40} tag={tag or '-':12} method={method} {size} -> {len(body)}")
        if args.extract:
            args.extract.mkdir(parents=True, exist_ok=True)
            safe = "".join(c if c.isalnum() or c in "._-" else "_" for c in name)
            (args.extract / f"{i:04}_{safe}").write_bytes(body)


if __name__ == "__main__":
    main()
