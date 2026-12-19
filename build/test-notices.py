#!/usr/bin/env python3
"""Check the locked app dependencies, platform features and bundled notices."""
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("notices", Path(__file__).with_name("notices.py"))
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)


class LockedDependenciesTests(unittest.TestCase):
    def test_credits_and_local_patches_match_the_resolved_packages(self):
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--offline", "--format-version=1"], cwd=notices.ROOT))
        self.assertEqual(notices.direct_dependencies(metadata), notices.SUMMARY.read_text(encoding="utf-8"))
        for name in ("epaint", "egui-wgpu", "winit", "zip-apple"):
            paths = [Path(p["manifest_path"]) for p in metadata["packages"] if p["name"] == name]
            self.assertEqual(paths, [notices.ROOT / "vendor" / name / "Cargo.toml"])

    def test_platform_codec_and_trash_features(self):
        for target in ("aarch64-apple-darwin", "aarch64-apple-ios", "aarch64-linux-android",
                       "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"):
            with self.subTest(target=target):
                # Cargo metadata merges features across targets, including archive encryption.
                tree = subprocess.check_output([
                    "cargo", "tree", "--locked", "--offline", "-p", "nabi-view", "--target", target,
                    "--edges", "normal", "--prefix", "none", "--format", "{p}|{f}",
                ], cwd=notices.ROOT, encoding="utf-8")
                features = {}
                for line in tree.splitlines():
                    package, enabled = line.removesuffix(" (*)").rsplit("|", 1)
                    features.setdefault(package.split()[0], set()).update(enabled.split(","))
                self.assertEqual({f for f in features["libavif-sys"] if f.startswith("codec-")}, {"codec-aom"})
                if "apple" in target:
                    self.assertNotIn("zip", features)
                    self.assertFalse({"zipcrypto", "aes-crypto"} & features["zip-apple"])
                    self.assertNotIn("aes256", features["sevenz-rust2"])
                else:
                    self.assertIn("aes-crypto", features["zip"])
                    self.assertIn("aes256", features["sevenz-rust2"])
                if target.endswith("linux-gnu"):
                    self.assertIn("freedesktop", features["trash"])


class WorkspaceCreditsTests(unittest.TestCase):
    def test_apple_zip_credit_points_to_the_published_zip_release(self):
        pkg = {"name": "zip-apple", "version": "9.9.0", "license": "MIT",
               "manifest_path": str(notices.ROOT / "vendor/zip-apple/Cargo.toml")}
        catalog, missing = notices.catalog([pkg])
        self.assertEqual(missing, [])
        self.assertIn("zip-apple 9.9.0", catalog)
        self.assertIn("https://crates.io/crates/zip/9.9.0", catalog)

    def test_r_efi_ships_its_license_in_authors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            authors = root / "AUTHORS"
            authors.write_text("AUTHORS-MIT", encoding="utf-8")
            self.assertEqual(notices.notices({"name": "r-efi"}, root), [authors])
            self.assertEqual(notices.notices({"name": "other"}, root), [])

    def metadata(self):
        locations = {
            "app": "Cargo.toml",
            "preview": "platforms/preview/rust/Cargo.toml",
            "epaint": "vendor/epaint/Cargo.toml",
            "egui-wgpu": "vendor/egui-wgpu/Cargo.toml",
            "image": "registry/image/Cargo.toml",
            "harfrust": "registry/harfrust/Cargo.toml",
            "test-only": "registry/test-only/Cargo.toml",
        }
        packages = [{"id": name, "name": name, "version": "1.0.0", "license": "MIT",
                     "repository": "https://example.invalid/" + name, "homepage": None,
                     "manifest_path": str(notices.ROOT / path)}
                    for name, path in locations.items()]

        def node(name, dependencies):
            return {"id": name, "deps": [{"pkg": dep, "dep_kinds": [{"kind": kind}]}
                                        for dep, kind in dependencies]}

        return {"packages": packages,
                "workspace_members": ["app", "preview", "epaint", "egui-wgpu"],
                "resolve": {"nodes": [node("app", [("image", None), ("test-only", "dev")]),
                                      node("preview", [("app", None)]),
                                      node("epaint", [("harfrust", None)]),
                                      node("egui-wgpu", [("epaint", None)])]}}

    def test_vendor_workspace_members_remain_third_party(self):
        metadata = self.metadata()
        first_party = notices.first_party_members(metadata)
        self.assertEqual(first_party, {"app", "preview"})
        catalog_ids = {pkg["id"] for pkg in metadata["packages"] if pkg["id"] not in first_party}
        self.assertTrue({"epaint", "egui-wgpu", "harfrust"} <= catalog_ids)

    def test_vendor_dependencies_do_not_become_direct_app_credits(self):
        entries = json.loads(notices.direct_dependencies(self.metadata()))
        names = {entry["name"] for entry in entries if entry["version"]}
        cargo_names = {pkg["name"] for pkg in self.metadata()["packages"]}
        self.assertEqual(names & cargo_names, {"image", "epaint", "egui-wgpu"})
        self.assertEqual(names - cargo_names, {"AndroidX Core", "AndroidX WindowManager Java"})


if __name__ == "__main__":
    unittest.main()
