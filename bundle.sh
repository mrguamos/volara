#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"

if ! command -v cargo >/dev/null && [ -d /opt/homebrew/opt/rustup/bin ]; then
    PATH=/opt/homebrew/opt/rustup/bin:$PATH
fi
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~"
cargo build --release

app=Volara.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/volara "$app/Contents/MacOS/Volara"
cp Info.plist "$app/Contents/Info.plist"
cp design/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"

pb=/usr/libexec/PlistBuddy
plist="$app/Contents/Info.plist"
$pb -c "Add :CFBundleExecutable string Volara" "$plist"
$pb -c "Add :CFBundlePackageType string APPL" "$plist"
$pb -c "Add :CFBundleIconFile string AppIcon" "$plist"
$pb -c "Add :LSUIElement bool true" "$plist"

name=${VOLARA_SIGN_IDENTITY:-$(cat .sign-identity 2>/dev/null || true)}
identity=-
if [ -n "$name" ]; then
    identity=$(security find-identity -p codesigning | awk -v n="\"$name\"" 'index($0, n) {print $2; exit}')
    : "${identity:?signing identity \"$name\" not found in the keychain}"
else
    echo "no signing identity set, signing ad hoc (macOS will ask for audio permission again after each rebuild)"
fi
codesign --force --sign "$identity" "$app"

installed="/Applications/Volara.app"
rm -rf "$installed"
ditto "$app" "$installed"
echo "installed: $installed"
