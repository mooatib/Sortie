"""Throwaway spike for Step 1b: read embedded XMP (JPEG APP1, DNG TIFF tag 700)
and write a minimal XMP sidecar. Standard library only. Not part of the workspace."""

import struct
import xml.etree.ElementTree as ET

XMP_JPEG_HEADER = b"http://ns.adobe.com/xap/1.0/\x00"
TIFF_TAG_XMP = 700


def read_jpeg_xmp(data: bytes) -> str | None:
    """Return the XMP packet from the first APP1 segment that carries it, or None."""
    if data[:2] != b"\xff\xd8":
        raise ValueError("not a JPEG (missing SOI)")
    pos = 2
    while pos + 4 <= len(data):
        if data[pos] != 0xFF:
            break
        marker = data[pos + 1]
        if marker == 0xDA:  # start of scan: metadata is always before this
            break
        (length,) = struct.unpack(">H", data[pos + 2 : pos + 4])
        segment = data[pos + 4 : pos + 2 + length]
        if marker == 0xE1 and segment.startswith(XMP_JPEG_HEADER):
            return segment[len(XMP_JPEG_HEADER) :].decode("utf-8")
        pos += 2 + length
    return None


def read_tiff_xmp(data: bytes) -> str | None:
    """Return the XMP packet from TIFF/DNG tag 700 in IFD0, or None."""
    if data[:2] == b"II":
        endian = "<"
    elif data[:2] == b"MM":
        endian = ">"
    else:
        raise ValueError("not a TIFF (bad byte order)")
    (magic,) = struct.unpack(endian + "H", data[2:4])
    if magic != 42:
        raise ValueError("not a TIFF (bad magic)")
    (ifd_offset,) = struct.unpack(endian + "I", data[4:8])
    (count,) = struct.unpack(endian + "H", data[ifd_offset : ifd_offset + 2])
    for i in range(count):
        entry = data[ifd_offset + 2 + i * 12 : ifd_offset + 14 + i * 12]
        tag, typ, n = struct.unpack(endian + "HHI", entry[:8])
        if tag != TIFF_TAG_XMP:
            continue
        size = n  # tag 700 is BYTE (type 1): one byte per count
        if size <= 4:
            raw = entry[8 : 8 + size]
        else:
            (offset,) = struct.unpack(endian + "I", entry[8:12])
            raw = data[offset : offset + size]
        return raw.decode("utf-8")
    return None


def build_sidecar(rating: int, label: str, subjects: list[str]) -> str:
    """Build a minimal XMP sidecar with rating, colour label and keywords."""
    keywords = "".join(f"<rdf:li>{_esc(s)}</rdf:li>" for s in subjects)
    return (
        '<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>\n'
        '<x:xmpmeta xmlns:x="adobe:ns:meta/">\n'
        ' <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">\n'
        '  <rdf:Description rdf:about=""\n'
        '    xmlns:xmp="http://ns.adobe.com/xap/1.0/"\n'
        '    xmlns:dc="http://purl.org/dc/elements/1.1/"\n'
        f'    xmp:Rating="{rating}" xmp:Label="{_esc(label)}">\n'
        f"   <dc:subject><rdf:Bag>{keywords}</rdf:Bag></dc:subject>\n"
        "  </rdf:Description>\n"
        " </rdf:RDF>\n"
        "</x:xmpmeta>\n"
        '<?xpacket end="w"?>\n'
    )


def _esc(text: str) -> str:
    return (
        text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")
    )


def _build_test_jpeg(xmp: str) -> bytes:
    payload = XMP_JPEG_HEADER + xmp.encode("utf-8")
    app1 = b"\xff\xe1" + struct.pack(">H", len(payload) + 2) + payload
    return b"\xff\xd8" + app1 + b"\xff\xda\x00\x02" + b"\x00\x00" + b"\xff\xd9"


def _build_test_tiff(xmp: str) -> bytes:
    """Little-endian TIFF with one IFD holding tag 700 (BYTE), data stored out of line."""
    xmp_bytes = xmp.encode("utf-8")
    ifd_offset = 8
    entry_count = 1
    data_offset = ifd_offset + 2 + entry_count * 12 + 4
    header = b"II" + struct.pack("<H", 42) + struct.pack("<I", ifd_offset)
    ifd = struct.pack("<H", entry_count) + struct.pack(
        "<HHII", TIFF_TAG_XMP, 1, len(xmp_bytes), data_offset
    ) + struct.pack("<I", 0)
    return header + ifd + xmp_bytes


def self_test() -> None:
    """Round-trip: build a JPEG and a TIFF with XMP, read them back, write a sidecar."""
    import os
    import tempfile

    xmp = build_sidecar(4, "Red", ["beach", "sunset & sea"])
    jpeg = _build_test_jpeg(xmp)
    tiff = _build_test_tiff(xmp)
    assert read_jpeg_xmp(jpeg) == xmp, "JPEG APP1 round trip failed"
    assert read_tiff_xmp(tiff) == xmp, "TIFF tag 700 round trip failed"
    parsed = check_well_formed(xmp)
    assert parsed == {"rating": "4", "label": "Red", "subjects": ["beach", "sunset & sea"]}, parsed
    with tempfile.TemporaryDirectory() as tmp:
        sidecar = os.path.join(tmp, "IMG_0001.xmp")
        with open(sidecar, "w", encoding="utf-8") as f:
            f.write(xmp)
        with open(sidecar, encoding="utf-8") as f:
            assert check_well_formed(f.read()) == parsed
    print("self-test passed:", parsed)


def check_well_formed(xmp_text: str) -> dict:
    """Parse the sidecar and return the values we care about, to prove the round trip."""
    lines = [l for l in xmp_text.splitlines() if not l.startswith("<?xpacket")]
    root = ET.fromstring("\n".join(lines))
    ns = {"rdf": "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
          "xmp": "http://ns.adobe.com/xap/1.0/",
          "dc": "http://purl.org/dc/elements/1.1/"}
    desc = root.find(".//rdf:Description", ns)
    return {
        "rating": desc.get("{http://ns.adobe.com/xap/1.0/}Rating"),
        "label": desc.get("{http://ns.adobe.com/xap/1.0/}Label"),
        "subjects": [li.text for li in desc.findall("dc:subject/rdf:Bag/rdf:li", ns)],
    }


if __name__ == "__main__":
    self_test()
