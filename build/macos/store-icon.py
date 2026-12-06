"""Package the shared butterfly for the additional inset used by the Mac App Store."""

import struct
import subprocess
import sys
import tempfile
from pathlib import Path


def chunk_header(kind, payload):
    return struct.pack(">4sI", kind, 8 + len(payload))


def make_store_icon(source, destination):
    frames = {b"ic07": 128, b"ic08": 256, b"ic09": 512, b"ic10": 1024,
              b"ic11": 32, b"ic12": 64, b"ic13": 256, b"ic14": 512}
    with tempfile.TemporaryDirectory() as tmp:
        master = Path(tmp) / "master.png"
        subprocess.run(["sips", "--cropToHeightWidth", "864", "864", source,
                        "--out", master], check=True, stdout=subprocess.DEVNULL)
        images = {}
        for size in sorted(set(frames.values())):
            frame = Path(tmp) / f"{size}.png"
            subprocess.run(["sips", "--resampleHeightWidth", str(size), str(size),
                            master, "--out", frame], check=True, stdout=subprocess.DEVNULL)
            images[size] = frame.read_bytes()
    entries = [(kind, images[size]) for kind, size in frames.items()]
    table = b"".join(chunk_header(kind, image) for kind, image in entries)
    entries.insert(0, (b"TOC ", table))
    body = b"".join(chunk_header(kind, image) + image for kind, image in entries)
    destination.write_bytes(chunk_header(b"icns", body) + body)


if __name__ == "__main__":
    make_store_icon(Path(sys.argv[1]), Path(sys.argv[2]))
