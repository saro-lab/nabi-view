#!/bin/sh
set -eu
umask 022
project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_dir"
fail() { printf '%s\n' "$*" >&2; exit 1; }
target=universal
signing=unsigned
no_build=no
while [ "$#" -gt 0 ]; do
    case "$1" in
        --target) [ "$#" -ge 2 ] || fail '--target requires a value'; target=$2; shift ;;
        --signed) signing=signed ;;
        --no-build) no_build=yes ;;
        --help|-h)
            cat <<'EOF'
Usage: sh build/macos-store.sh [--target universal|aarch64-apple-darwin|x86_64-apple-darwin] [--no-build] [--signed]
Default: ad-hoc signed sandbox candidate for testing, not a Store submission.
--signed requires NABI_APPLE_TEAM_ID, NABI_MACOS_BUNDLE_ID, NABI_BUILD_NUMBER,
NABI_MACOS_PROFILE, NABI_MACOS_THUMBNAIL_PROFILE, NABI_MACOS_PREVIEW_PROFILE (paths),
NABI_MACOS_APP_IDENTITY (Mac App Distribution or
Apple Distribution), and NABI_MACOS_INSTALLER_IDENTITY (Mac Installer Distribution).
Existing certificates and profiles only; no automatic account changes or upload.
Output: target/store/macos/<target>/NABI View.app, NABI View.xcarchive with matching
dSYMs, and (signed only) NABI-View.pkg. Use the xcarchive for Organizer uploads.
EOF
            exit 0 ;;
        *) fail "Unknown argument: $1" ;;
    esac
    shift
done
case "$target" in universal|aarch64-apple-darwin|x86_64-apple-darwin) ;; *) fail 'Unsupported target.' ;; esac
if [ "$signing" = signed ]; then
    : "${NABI_APPLE_TEAM_ID:?Set Apple team ID}"
    [ "${NABI_MACOS_BUNDLE_ID:-}" = saro.nabi.NabiView ] || fail 'Set NABI_MACOS_BUNDLE_ID to saro.nabi.NabiView for this app.'
    : "${NABI_BUILD_NUMBER:?Set new Store build number}"
    : "${NABI_MACOS_PROFILE:?Set Mac App Store provisioning profile path}"
    : "${NABI_MACOS_THUMBNAIL_PROFILE:?Set Mac thumbnail extension provisioning profile path}"
    : "${NABI_MACOS_PREVIEW_PROFILE:?Set Mac preview extension provisioning profile path}"
    : "${NABI_MACOS_APP_IDENTITY:?Set Mac app distribution signing identity}"
    : "${NABI_MACOS_INSTALLER_IDENTITY:?Set Mac Installer Distribution identity}"
    [ -f "$NABI_MACOS_PROFILE" ] || fail 'Provisioning profile file not found.'
fi
build_number=${NABI_BUILD_NUMBER:-1}
case "$build_number" in ''|*[!0-9]*) fail 'NABI_BUILD_NUMBER must be a positive integer.' ;; esac
[ "$build_number" -gt 0 ] || fail 'NABI_BUILD_NUMBER must be positive.'
[ "$(uname -s)" = Darwin ] || fail 'macOS packaging requires a Mac.'
target_dir=$(cargo metadata --offline --locked --no-deps --format-version=1 |
    python3 -c 'import json, pathlib, sys; print(pathlib.Path(json.load(sys.stdin)["target_directory"]).resolve())')
out="$target_dir/store/macos/$target"
python3 - "$target_dir" "$out" <<'PY'
import pathlib, sys
root, output = map(pathlib.Path, sys.argv[1:])
output.relative_to(root)
for path in [output, *output.parents]:
    if path == root:
        break
    if path.is_symlink():
        raise SystemExit(f"Refusing symlink output: {path}")
if output.exists() and (not output.is_dir() or not (output / ".nabi-store-output").is_file()):
    raise SystemExit("Existing Store output has no packaging marker; choose a clean output first.")
PY
mkdir -p "$target_dir/store/macos"
staging=$(mktemp -d "$target_dir/store/macos/.$target.stage.XXXXXXXX")
trap 'rm -rf "$staging"' 0
trap 'exit 130' INT
trap 'exit 143' TERM HUP
archive="$staging/NABI View.xcarchive"
export NABI_MACOS_DSYM_DIR="$archive/dSYMs"
mkdir -p "$NABI_MACOS_DSYM_DIR"
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=packed
export CARGO_PROFILE_RELEASE_STRIP=none
if [ "$no_build" = yes ]; then set -- --no-build; else set --; fi
sh build/package-macos.sh --target "$target" "$@"
source_dir=$(sh build/package-macos.sh --target "$target" --print-output-dir)
app="$staging/NABI View.app"
ditto "$source_dir/NABI View.app" "$app"
python3 build/macos/store-icon.py assets/icons/png/nabi-icon-1024.png "$app/Contents/Resources/NabiView.icns"
(umask 077; cp platforms/macos/store.entitlements "$staging/entitlements.plist")
python3 - "$app/Contents/Info.plist" <<'PY'
import os, pathlib, plistlib, re, sys
path = pathlib.Path(sys.argv[1])
info = plistlib.loads(path.read_bytes())
info["CFBundleIdentifier"] = os.environ.get("NABI_MACOS_BUNDLE_ID", "saro.nabi.NabiView")
info["CFBundleShortVersionString"] = re.search(r'^version = "([^"]+)"', pathlib.Path("Cargo.toml").read_text(), re.M)[1]
info["CFBundleVersion"] = os.environ.get("NABI_BUILD_NUMBER", "1")
info["LSApplicationCategoryType"] = "public.app-category.photography"
path.write_bytes(plistlib.dumps(info))
PY
if [ "$signing" = signed ]; then
    (umask 077; security cms -D -i "$NABI_MACOS_PROFILE" > "$staging/profile.plist")
    python3 - "$staging/profile.plist" "$staging/entitlements.plist" <<'PY'
import datetime, os, pathlib, plistlib, sys
profile = plistlib.loads(pathlib.Path(sys.argv[1]).read_bytes())
team = os.environ["NABI_APPLE_TEAM_ID"]
bundle = os.environ["NABI_MACOS_BUNDLE_ID"]
allowed = profile.get("Entitlements", {})
app_id = allowed.get("com.apple.application-identifier")
expected_ids = [f"{prefix}.{bundle}" for prefix in profile.get("ApplicationIdentifierPrefix", [])]
if team not in profile.get("TeamIdentifier", []) or app_id not in expected_ids:
    raise SystemExit("Profile must match the exact Mac bundle ID and team.")
if (profile.get("ProvisionedDevices") or profile.get("ProvisionsAllDevices")
        or allowed.get("get-task-allow") or allowed.get("com.apple.security.get-task-allow")):
    raise SystemExit("Use a Mac App Store distribution profile, not a development/Developer ID profile.")
if profile["ExpirationDate"] <= datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None):
    raise SystemExit("Provisioning profile has expired.")
path = pathlib.Path(sys.argv[2])
entitlements = plistlib.loads(path.read_bytes())
entitlements["com.apple.application-identifier"] = app_id
entitlements["com.apple.developer.team-identifier"] = team
path.write_bytes(plistlib.dumps(entitlements))
PY
    cp "$NABI_MACOS_PROFILE" "$app/Contents/embedded.provisionprofile"
    identity=$NABI_MACOS_APP_IDENTITY
else
    identity=-
fi
if [ "$signing" = signed ]; then set -- --signed; else set --; fi
(umask 077; python3 build/sign-macos-previews.py "$app" --identity "$identity" "$@")
codesign --force --sign "$identity" --entitlements "$staging/entitlements.plist" "$app"
python3 - "$app" <<'PY'
import pathlib, stat, sys
app = pathlib.Path(sys.argv[1])
for path in [app, *app.rglob("*")]:
    if path.is_symlink():
        continue
    mode = path.stat().st_mode
    path.chmod(0o755 if stat.S_ISDIR(mode) or mode & 0o111 else 0o644)
PY
codesign --verify --strict "$app"
python3 build/macos/store-archive.py "$app" "$archive" "$target" "$signing"
if [ "$signing" = signed ]; then
    productbuild --component "$app" /Applications --sign "$NABI_MACOS_INSTALLER_IDENTITY" "$staging/NABI-View.pkg"
    pkgutil --check-signature "$staging/NABI-View.pkg"
fi
rm -f "$staging/profile.plist" "$staging/entitlements.plist"
printf '%s\n' 'nabi-view-store-v1' > "$staging/.nabi-store-output"
python3 - "$staging" "$out" <<'PY'
import os, pathlib, shutil, sys
staging, output = map(pathlib.Path, sys.argv[1:])
backup = output.with_name(f".{output.name}.previous-{os.getpid()}")
if backup.exists() or backup.is_symlink():
    raise SystemExit("Unexpected previous-generation path.")
had_output = output.exists()
if had_output:
    output.rename(backup)
try:
    staging.rename(output)
except BaseException:
    if had_output:
        backup.rename(output)
    raise
if had_output:
    shutil.rmtree(backup)
PY
printf 'Store candidate: %s (%s)\n' "$out" "$signing"
printf '%s\n' 'Sandbox file access and persistent security-scoped bookmarks still require release qualification.'
