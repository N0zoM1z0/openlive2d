# 02 — CAFF container

`.cmo3`, `.can3` and `.cabr` files are CAFF archives: a small header, an
entry table, then the entry bodies. All integers are big-endian.

Checked against the two brush files of the reference install (key 0) and
against archives made by the reference's own writer with a positive and a
negative key and all three storage methods: every entry reads back exactly.

## Header (54 bytes)

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 4 | `CAFF` |
| 4 | 3 | archive version |
| 7 | 4 | format id (`----` in brush files) |
| 11 | 3 | format version |
| 14 | 4 | key, signed; 0 means the archive is not obfuscated |
| 18 | 8 | reserved |
| 26 | 2 | preview image format and color type (127, 127: none) |
| 28 | 2 | reserved |
| 30 | 4 | preview width, height (u16 each) |
| 34 | 12 | preview position (u64) and size (u32) |
| 46 | 8 | reserved |

## Entry table

A u32 count, then per entry:

| Type | Field |
| --- | --- |
| string | name, e.g. `main.xml`, `imageFileBuf.png` |
| string | tag; `main_xml` marks the root document, otherwise empty |
| u64 | position from the start of the file |
| u32 | stored size |
| u8 | 1 when the body is combined with the key |
| u8 | method: 16 stored, 33 deflate level 1, 37 deflate level 5 |
| 8 bytes | reserved |

A string is a length in base-128 groups, most significant first, with the
high bit set on all but the last group, followed by UTF-8 bytes. The table's
integers and strings are combined with the key by exclusive or: bytes with
its low 8 bits, u32 with the whole key, u64 with `key << 32 | key`, where the
right-hand `key` is sign-extended first. For a negative key the upper half is
therefore all ones, not the key.

The writer picks a random key whose low 7 bits are not all zero. It then marks
every entry, except the preview image, as combined with the key.

## Bodies

- Method 16 is the plain content.
- Methods 33 and 37 are a single streamed zip member named `contents`: a local file
  header with zero sizes (general-purpose flag bit 3), then raw deflate data,
  then the 16 bytes that flag announces, little-endian: `PK 07 08`, CRC-32 of
  the content, packed size, size. The reference fails without them.
  There is no central directory, so ordinary zip readers reject it.

The file ends with the guard bytes 98 and 99, which the reference checks after
saving.

## Tool

`python3 -I tools/re/caff_dump.py FILE [--extract DIR]`
