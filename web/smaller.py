"""Copies a model, a level or a picture for the page, with its pictures half as wide and high. A tab has far less room than
the game has on a computer, and nobody waits for a page to load. Usage: smaller.py FROM.glb TO.glb"""
import io, json, struct, sys
from PIL import Image, ImageFile

# Otherwise it gives up on big pictures with a lot in them.
ImageFile.MAXBLOCK = 1 << 26

LEAST = 512

def smaller(data, mime):
    im = Image.open(io.BytesIO(data))
    if min(im.size) <= LEAST:
        return data
    out = io.BytesIO()
    im = im.resize((im.width // 2, im.height // 2), Image.Resampling.BOX)
    if mime == "image/jpeg":
        im.save(out, "JPEG", quality=88, subsampling=0, optimize=True)
    else:
        im.save(out, "PNG", optimize=True)
    return out.getvalue()

def main(src, dst):
    d = open(src, "rb").read()
    if src.endswith(".jpg"):
        open(dst, "wb").write(smaller(d, "image/jpeg"))
        return
    assert d[:4] == b"glTF", src
    n = struct.unpack("<I", d[12:16])[0]
    j = json.loads(d[20 : 20 + n])
    body = d[28 + n :]
    pictures = {i["bufferView"]: i["mimeType"] for i in j.get("images", []) if "bufferView" in i}
    out = bytearray()
    for k, v in enumerate(j["bufferViews"]):
        at = v.get("byteOffset", 0)
        part = body[at : at + v["byteLength"]]
        if k in pictures:
            part = smaller(part, pictures[k])
        out += b"\0" * (-len(out) % 4)
        v["byteOffset"], v["byteLength"] = len(out), len(part)
        out += part
    out += b"\0" * (-len(out) % 4)
    j["buffers"][0]["byteLength"] = len(out)
    text = json.dumps(j, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    whole = 12 + 8 + len(text) + 8 + len(out)
    with open(dst, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, whole))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(out), b"BIN\0") + out)

main(*sys.argv[1:])
