"""Compile the shared Apple icon before signing either macOS distribution."""

import os
from pathlib import Path
import plistlib
import subprocess
import sys


def install_icon(app):
    contents = app / "Contents"
    resources = contents / "Resources"
    xcode = Path("/Applications/Xcode.app/Contents/Developer")
    if "DEVELOPER_DIR" not in os.environ and (xcode / "usr/bin/ictool").is_file():
        os.environ["DEVELOPER_DIR"] = str(xcode)
    if subprocess.run(["xcrun", "--find", "ictool"], capture_output=True).returncode:
        subprocess.run([sys.executable, "build/package_resources.py", "--macos", resources], check=True)
        return

    plist = contents / "Info.plist"
    info = plistlib.loads(plist.read_bytes())
    partial = app.parent / "icon-info.plist"
    subprocess.run([
        "xcrun", "actool", Path("platforms/ios/AppIcon.icon").resolve(), "--compile", resources,
        "--platform", "macosx", "--minimum-deployment-target", info["LSMinimumSystemVersion"],
        "--app-icon", "AppIcon", "--output-partial-info-plist", partial,
        "--output-format", "human-readable-text",
    ], check=True)
    info.update(plistlib.loads(partial.read_bytes()))
    plist.write_bytes(plistlib.dumps(info))


if __name__ == "__main__":
    install_icon(Path(sys.argv[1]))
