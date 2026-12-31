"""Menyusun AndroidManifest.xml ke format biner Android.

Dipakai karena aapt bawaan Ubuntu belum mengenal atribut yang lebih baru dari Android 6.
"""
import struct
import xml.etree.ElementTree as ET

NS = "http://schemas.android.com/apk/res/android"
STR, INT, HEX, BOOL, REF = 0x03, 0x10, 0x11, 0x12, 0x01
CONFIG = dict(orientation=0x80, screenSize=0x400, smallestScreenSize=0x800, screenLayout=0x100, keyboard=0x10,
              keyboardHidden=0x20, navigation=0x40, uiMode=0x200, density=0x1000, fontScale=0x40000000)
ATTR = {  # nama: (nomor resource resmi, cara membaca nilainya)
    "theme": (0x01010000, "ref"), "label": (0x01010001, "ref"), "icon": (0x01010002, "ref"), "name": (0x01010003, "str"),
    "hasCode": (0x0101000C, "bool"), "exported": (0x01010010, "bool"), "launchMode": (0x0101001D, {"singleTask": 2}),
    "configChanges": (0x0101001F, CONFIG), "scheme": (0x01010027, "str"), "host": (0x01010028, "str"),
    "minSdkVersion": (0x0101020C, "int"), "versionCode": (0x0101021B, "int"), "versionName": (0x0101021C, "str"),
    "windowSoftInputMode": (0x0101022B, {"adjustResize": 0x10}), "targetSdkVersion": (0x01010270, "int"),
    "allowBackup": (0x01010280, "bool"), "extractNativeLibs": (0x010104EA, "bool"),
    "networkSecurityConfig": (0x01010527, "ref"), "foregroundServiceType": (0x01010599, {"mediaPlayback": 2}),
}


def build(path, refs):
    root = ET.parse(path).getroot()
    used = sorted({k.split("}")[1] for e in root.iter() for k in e.attrib if "}" in k}, key=lambda n: ATTR[n][0])
    pool = list(used)

    def s(text):
        if text not in pool:
            pool.append(text)
        return pool.index(text)

    def value(kind, v):
        if kind == "str":
            return s(v), STR, s(v)
        if kind == "ref":
            return 0xFFFFFFFF, REF, refs[v.lstrip("@")]
        if kind == "bool":
            return 0xFFFFFFFF, BOOL, 0xFFFFFFFF if v == "true" else 0
        if kind == "int":
            return 0xFFFFFFFF, INT, int(v)
        n = 0
        for part in v.split("|"):
            n |= kind[part]
        return 0xFFFFFFFF, HEX, n

    def node(kind, body):
        return struct.pack("<HHIII", kind, 16, 16 + len(body), 1, 0xFFFFFFFF) + body

    out = []

    def walk(e):
        attrs = []
        for k, v in e.attrib.items():
            if "}" in k:
                name = k.split("}")[1]
                rid, how = ATTR[name]
                attrs.append((rid, struct.pack("<III", s(NS), s(name), value(how, v)[0]) + struct.pack("<HBBI", 8, 0, *value(how, v)[1:])))
            else:
                attrs.append((1 << 32, struct.pack("<III", 0xFFFFFFFF, s(k), s(v)) + struct.pack("<HBBI", 8, 0, STR, s(v))))
        attrs.sort(key=lambda a: a[0])  # Android mencari atribut dengan urutan nomor ini
        head = struct.pack("<IIHHHHHH", 0xFFFFFFFF, s(e.tag), 20, 20, len(attrs), 0, 0, 0)
        out.append(node(0x0102, head + b"".join(a[1] for a in attrs)))
        for c in e:
            walk(c)
        out.append(node(0x0103, struct.pack("<II", 0xFFFFFFFF, s(e.tag))))

    ns = struct.pack("<II", s("android"), s(NS))
    walk(root)
    data, offsets = b"", []
    for t in pool:
        offsets.append(len(data))
        data += struct.pack("<H", len(t)) + t.encode("utf-16-le") + b"\0\0"
    data += b"\0" * (-len(data) % 4)
    start = 28 + 4 * len(pool)
    strings = struct.pack("<HHIIIIII", 1, 28, start + len(data), len(pool), 0, 0, start, 0) + struct.pack(f"<{len(pool)}I", *offsets) + data
    ids = struct.pack("<HHI", 0x0180, 8, 8 + 4 * len(used)) + b"".join(struct.pack("<I", ATTR[n][0]) for n in used)
    body = strings + ids + node(0x0100, ns) + b"".join(out) + node(0x0101, ns)
    return struct.pack("<HHI", 3, 8, 8 + len(body)) + body
