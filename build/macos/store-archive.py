"""Create a Mac Store archive and reject missing, empty or mismatched crash symbols."""

import argparse
import datetime
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess


def output(*args):
    return subprocess.check_output(args, text=True)


def uuids(binary):
    rows = re.findall(r"^UUID: ([0-9A-Fa-f-]+) \(([^)]+)\)", output("xcrun", "dwarfdump", "--uuid", binary), re.M)
    if not rows:
        raise ValueError(f"No Mach-O UUID in {binary}")
    return {arch: uuid.upper() for uuid, arch in rows}


def dwarf_file(bundle):
    files = list((bundle / "Contents/Resources/DWARF").glob("*"))
    if len(files) != 1 or not files[0].is_file():
        raise ValueError(f"Expected one DWARF file in {bundle}")
    return files[0]


def verify(archive):
    products = archive / "Products/Applications"
    app, = products.glob("*.app")
    symbols = {}
    for bundle in (archive / "dSYMs").glob("*.dSYM"):
        dwarf = dwarf_file(bundle)
        for arch, uuid in uuids(dwarf).items():
            commands = output("xcrun", "otool", "-arch", arch, "-l", dwarf)
            for section in ("__debug_info", "__debug_line"):
                size = re.search(rf"sectname {section}\s+segname __DWARF\s+addr \S+\s+size (0x[0-9a-fA-F]+)", commands)
                if not size or not int(size[1], 16):
                    raise ValueError(f"{dwarf.name} ({arch}) has no {section} data")
            symbols[arch, uuid] = bundle.name
    executables = [app, *app.rglob("*.appex")]
    binaries = []
    for bundle in executables:
        info = plistlib.loads((bundle / "Contents/Info.plist").read_bytes())
        binaries.append(bundle / "Contents/MacOS" / info["CFBundleExecutable"])
    binaries.extend(sorted(app.rglob("*.dylib")))
    for binary in binaries:
        for arch, uuid in uuids(binary).items():
            if (arch, uuid) not in symbols:
                raise ValueError(f"Missing dSYM for {binary.relative_to(app)} ({arch}, {uuid})")
    print(f"Verified {len(binaries)} binaries against {len(symbols)} architecture-specific UUIDs")


def create(app, archive, target, signing):
    roots = json.loads(output("cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version=1"))
    targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"] if target == "universal" else [target]
    for name, bundle_name in (("nabi-view", app.name), ("libnabi_preview.dylib", "libnabi_preview.dylib")):
        slices = [Path(roots["target_directory"]) / triple / "release" / (name + ".dSYM") for triple in targets]
        destination = archive / "dSYMs" / (bundle_name + ".dSYM")
        shutil.copytree(slices[0], destination)
        if len(slices) > 1:
            subprocess.run(["xcrun", "lipo", "-create", *(dwarf_file(bundle) for bundle in slices),
                            "-output", dwarf_file(destination)], check=True)
            for bundle in slices[1:]:
                extra = bundle / "Contents/Resources/Relocations"
                if extra.is_dir():
                    shutil.copytree(extra, destination / "Contents/Resources/Relocations", dirs_exist_ok=True)
        dwarf = dwarf_file(destination)
        dwarf.rename(dwarf.with_name(name))
        for reloc in (destination / "Contents/Resources/Relocations").glob("*/*.yml"):
            reloc.rename(reloc.with_name(name + ".yml"))
    archived_app = archive / "Products/Applications" / app.name
    archived_app.parent.mkdir(parents=True)
    subprocess.run(["ditto", app, archived_app], check=True)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    properties = {key: info[key] for key in ("CFBundleIdentifier", "CFBundleShortVersionString", "CFBundleVersion")}
    properties.update(ApplicationPath="Applications/" + app.name,
                      Architectures=sorted(uuids(app / "Contents/MacOS" / info["CFBundleExecutable"])))
    if signing == "signed":
        properties.update(Team=os.environ["NABI_APPLE_TEAM_ID"], SigningIdentity=os.environ["NABI_MACOS_APP_IDENTITY"])
    metadata = dict(ArchiveVersion=2, Name=app.stem, SchemeName=app.stem,
                    CreationDate=datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None),
                    ApplicationProperties=properties)
    (archive / "Info.plist").write_bytes(plistlib.dumps(metadata))
    verify(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", type=Path, metavar="ARCHIVE")
    parser.add_argument("create_args", nargs="*")
    args = parser.parse_args()
    if args.verify and not args.create_args:
        verify(args.verify)
    elif not args.verify and len(args.create_args) == 4:
        app, archive, target, signing = args.create_args
        create(Path(app), Path(archive), target, signing)
    else:
        parser.error("pass APP ARCHIVE TARGET SIGNING, or --verify ARCHIVE")
