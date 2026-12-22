#!/usr/bin/env python3
"""Regression checks for inputs that would produce an unusable Store package."""
import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

spec = importlib.util.spec_from_file_location("msix", Path(__file__).with_name("package-msix.py"))
msix = importlib.util.module_from_spec(spec)
spec.loader.exec_module(msix)


class PackagingTests(unittest.TestCase):
    def test_store_version_rejects_reserved_revision_and_out_of_range(self):
        for version in ("1.0.0", "1.0.0.1", "0.1.0.0", "65536.0.0.0", "1.65536.0.0", "1.0.0.0/../other"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                msix.validate_version(version)
        self.assertEqual(msix.validate_version("1.2.3.0"), "1.2.3.0")

    def test_example_identity_cannot_be_submitted(self):
        identity = json.loads((msix.ROOT / "platforms/windows/store-identity.example.json").read_text())
        with self.assertRaises(ValueError):
            msix.validate_identity(identity)

    def test_manifest_escapes_publisher_and_quotes_file_path(self):
        identity = {"name": "Example.NabiView", "publisher": "CN=Example & Company",
                    "publisher_display_name": "Example & Company", "display_name": "NABI View"}
        msix.validate_identity(identity)
        xml = ET.tostring(msix.manifest(identity, "1.0.0.0", "x64").getroot())
        parsed = ET.fromstring(xml)
        self.assertEqual(parsed.find("Identity", msix.NS).attrib["Publisher"], identity["publisher"])
        visuals = parsed.find(".//uap:VisualElements", msix.NS)
        self.assertEqual(visuals.get("BackgroundColor"), "transparent")
        self.assertEqual(visuals.get("Square44x44Logo"), "Assets/Square44x44Logo.png")
        association = parsed.find(".//uap3:FileTypeAssociation", msix.NS)
        self.assertEqual(association.attrib["Parameters"], '"%1"')
        types = [node.text for node in parsed.findall(".//uap:FileType", msix.NS)]
        self.assertIn(".png", types)
        self.assertIn(".avif", types)
        self.assertEqual(len(types), len(set(types)))
        thumbnail = parsed.find(".//desktop2:ThumbnailHandler", msix.NS)
        preview = parsed.find(".//desktop2:DesktopPreviewHandler", msix.NS)
        server = parsed.find(".//com:Class", msix.NS)
        self.assertEqual(thumbnail.attrib["Clsid"], server.attrib["Id"])
        self.assertEqual(preview.attrib["Clsid"], server.attrib["Id"])
        self.assertIsNone(association.find("desktop2:ThumbnailHandler", msix.NS))

    def test_invalid_or_incomplete_icon_rejected(self):
        ico = (msix.ROOT / "platforms/windows/nabi-icon.ico").read_bytes()
        for invalid in (b"", ico[:12], ico[:-1], ico.replace(b"IHDR", b"FAIL")):
            with self.subTest(length=len(invalid)), self.assertRaises(ValueError):
                msix.app_icon_frames(invalid)
        with self.assertRaisesRegex(ValueError, "Missing MSIX icon sizes"):
            msix.app_icon_frames(ico[:4] + b"\x00\x00")

    @patch.object(msix, "sdk_tool", return_value="makepri.exe")
    def test_indexed_icons_match_package_for_all_sizes_and_themes(self, sdk_tool):
        indexed = {}

        def makepri(args, check):
            if args[1] == "createconfig":
                args[args.index("/cf") + 1].write_text("<resources><packaging/></resources>")
                return
            if args[1] == "dump":
                root = ET.Element("PriInfo")
                logo = ET.SubElement(root, "NamedResource", name="Square44x44Logo.png")
                for name in indexed:
                    if name.startswith("Square44x44Logo"):
                        candidate = ET.SubElement(logo, "Candidate", type="Path")
                        ET.SubElement(candidate, "Value").text = f"Assets\\{name}"
                ET.ElementTree(root).write(args[args.index("/of") + 1])
                return
            self.assertEqual(args[1], "new")
            root = args[args.index("/pr") + 1]
            self.assertTrue(any((root / "Strings").glob("*/Resources.resw")))
            indexed.update({p.name: p.read_bytes() for p in (root / "Assets").glob("*.png")})

        with tempfile.TemporaryDirectory() as tmp, patch.object(msix.subprocess, "run", side_effect=makepri):
            stage = Path(tmp)
            msix.index_resources(stage, development=False)
            sdk_tool.assert_called_once_with("makepri.exe")
            packaged = {p.name: p.read_bytes() for p in (stage / "Assets").glob("*.png")}
            self.assertEqual(indexed, packaged)
            for source in (msix.ROOT / "platforms/windows/Assets").glob("*.png"):
                self.assertEqual(packaged[source.name], source.read_bytes())
            for size in (16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256):
                prefix = f"Square44x44Logo.targetsize-{size}"
                frame = packaged[f"{prefix}.png"]
                self.assertEqual(struct.unpack_from(">IIBB", frame, 16), (size, size, 8, 6))
                self.assertEqual(frame, packaged[f"{prefix}_altform-unplated.png"])
                self.assertEqual(frame, packaged[f"{prefix}_altform-lightunplated.png"])
            self.assertEqual(packaged["Square44x44Logo.targetsize-256.png"],
                             (msix.ROOT / "platforms/windows/nabi-icon-256.png").read_bytes())

    def test_missing_pri_candidate_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            assets = Path(tmp)
            name = "Square44x44Logo.targetsize-24_altform-lightunplated.png"
            (assets / name).touch()
            dump = assets / "resources.pri.xml"
            dump.write_text('<PriInfo><NamedResource name="Square44x44Logo.png"/></PriInfo>')
            with self.assertRaisesRegex(ValueError, "Missing Square44x44Logo candidate"):
                msix.verify_icon_index(dump, assets)

    def test_store_pair_and_failed_second_architecture(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "target"
            (target / "notices").mkdir(parents=True)
            (target / "notices/THIRD_PARTY_NOTICES.txt").touch()
            for name in ("LICENSE", "THIRD_PARTY.md"):
                (root / name).touch()
            (root / "src/core").mkdir(parents=True)
            (root / "src/core/media.rs").write_text('pub const EXTENSIONS: &[&str] = &["png"];')
            (root / "locales").mkdir()
            (root / "locales/manifest.json").write_text('[{"code":"en"}]')
            identity = root / "identity.json"
            identity.write_text(json.dumps(dict(name="Example.NabiView", publisher="CN=Test",
                                                publisher_display_name="Test", display_name="NABI View")))
            for arch, machine in (("x64", 0x8664), ("arm64", 0xaa64)):
                release = target / msix.TARGETS[arch] / "release"
                release.mkdir(parents=True)
                for name in ("nabi-view.exe", "nabi_preview.dll", "nabi-shell-preview.dll"):
                    (release / name).write_bytes(b"MZ" + bytes(58) + struct.pack("<I4sH", 64, b"PE", machine))

            def pack(args, check):
                stage = Path(args[args.index("/d") + 1])
                Path(args[args.index("/p") + 1]).write_bytes((stage / "AppxManifest.xml").read_bytes())

            metadata = dict(target_directory=str(target), packages=[dict(name="nabi-view", version="1.2.3")])
            with patch.object(msix, "ROOT", root), patch.object(msix, "sdk_tool", return_value="MakeAppx"), \
                 patch.object(msix, "index_resources"), patch.object(msix.subprocess, "run", side_effect=pack), \
                 patch.object(msix.subprocess, "check_output", return_value=json.dumps(metadata)):
                args = ["--identity", str(identity)]
                output = target / "msix/store"
                dll = release / "nabi_preview.dll"
                original = dll.read_bytes()
                dll.write_bytes((target / msix.TARGETS["x64"] / "release" / dll.name).read_bytes())
                with self.assertRaisesRegex(ValueError, "arm64"):
                    msix.main(args)
                self.assertEqual(list(output.iterdir()), [])
                dll.write_bytes(original)
                msix.main(args)
                for arch in msix.TARGETS:
                    file = output / f"Example.NabiView_1.2.3.0_{arch}.msix"
                    entry = ET.parse(file).find("Identity", msix.NS)
                    self.assertEqual(entry.get("ProcessorArchitecture"), arch)
                    self.assertEqual(entry.get("Version"), "1.2.3.0")
                    self.assertIn(hashlib.sha256(file.read_bytes()).hexdigest(), file.with_suffix(".msix.sha256").read_text())
                msix.main(["--development"])
                self.assertEqual([file.name for file in (target / "msix/development").glob("*.msix")],
                                 ["NabiView.Development_1.2.3.0_x64.msix"])

    def test_binary_architecture_and_runtime_checks(self):
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "test.exe"
            data = bytearray(128)
            data[:2] = b"MZ"
            data[0x3c:0x40] = (64).to_bytes(4, "little")
            data[64:70] = b"PE\0\0\x64\x86"
            binary.write_bytes(data)
            msix.validate_binary(binary, "x64")
            with self.assertRaises(ValueError):
                msix.validate_binary(binary, "arm64")
            binary.write_bytes(data + b"VCRUNTIME140.dll\0")
            with self.assertRaises(ValueError):
                msix.validate_binary(binary, "x64")


if __name__ == "__main__":
    unittest.main()
