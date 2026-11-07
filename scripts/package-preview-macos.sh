#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "error: the macOS preview bundle requires macOS" >&2
    exit 1
fi

./scripts/assert-no-ci.sh
CARGO_NET_OFFLINE=true cargo build --locked -p acro-platform-macos --example interactive_demo

source="$root/target/debug/examples/interactive_demo"
app="$root/target/AcroliumPreview.app"
contents="$app/Contents"
executable="$contents/MacOS/AcroliumPreview"
plist="$contents/Info.plist"
bundle_identifier=dev.acrolium.preview

if [ ! -f "$source" ]; then
    echo "error: Cargo did not produce the interactive demo executable" >&2
    exit 1
fi

for path in "$app" "$contents" "$contents/MacOS" "$executable" "$plist"; do
    if [ -L "$path" ]; then
        echo "error: refusing to write through a symbolic link: $path" >&2
        exit 1
    fi
done

mkdir -p "$contents/MacOS"
cp "$source" "$executable"
chmod 755 "$executable"
cat >"$plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>AcroliumPreview</string>
  <key>CFBundleIdentifier</key><string>dev.acrolium.preview</string>
  <key>CFBundleName</key><string>Acrolium Preview</string>
  <key>CFBundleDisplayName</key><string>Acrolium Preview</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>0.0.1</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

/usr/bin/plutil -lint "$plist" >/dev/null

assert_plist_value() {
    key=$1
    expected=$2
    actual=$(/usr/libexec/PlistBuddy -c "Print :$key" "$plist")
    if [ "$actual" != "$expected" ]; then
        echo "error: unexpected $key in $plist: $actual" >&2
        exit 1
    fi
}

assert_plist_value CFBundleExecutable AcroliumPreview
assert_plist_value CFBundleIdentifier "$bundle_identifier"
assert_plist_value CFBundlePackageType APPL
assert_plist_value CFBundleVersion 0.0.1

if [ ! -d "$app" ] || [ ! -d "$contents/MacOS" ] || [ ! -f "$executable" ] || [ -L "$executable" ] || [ ! -x "$executable" ]; then
    echo "error: the preview app bundle is incomplete: $app" >&2
    exit 1
fi

if ! cmp -s "$source" "$executable"; then
    echo "error: bundled executable differs from Cargo output: $executable" >&2
    exit 1
fi

/usr/bin/codesign --force --sign - --identifier "$bundle_identifier" --timestamp=none "$app"
/usr/bin/codesign --verify --strict "$app"

signature_details=$(/usr/bin/codesign --display --verbose=4 "$app" 2>&1)
signature_identifier=$(printf '%s\n' "$signature_details" | /usr/bin/awk -F= '$1 == "Identifier" { print substr($0, index($0, "=") + 1); exit }')
if [ "$signature_identifier" != "$bundle_identifier" ]; then
    echo "error: unexpected signature identifier: $signature_identifier" >&2
    exit 1
fi

echo "Built and validated ad-hoc signed $app ($bundle_identifier)"
