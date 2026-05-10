#!/bin/bash
# refresh-launch-services.sh — Re-sign and register the app with Launch Services.
#
# Usage:  bash scripts/refresh-launch-services.sh "path/to/文件传输.app"

set -euo pipefail

APP_PATH="${1:?Usage: $0 <path-to-app-bundle>}"

if [ ! -d "$APP_PATH" ]; then
    echo "Error: App bundle not found at $APP_PATH"
    exit 1
fi

echo "==> Re-signing binaries with ad-hoc signature..."

# Sign all dylibs and frameworks inside the bundle first
find "$APP_PATH/Contents" -type f \( -name "*.dylib" -o -name "*.framework" \) 2>/dev/null | while read -r f; do
    codesign --force --sign - "$f" 2>/dev/null || true
done

# Sign the main executable
find "$APP_PATH/Contents/MacOS" -type f 2>/dev/null | while read -r f; do
    codesign --force --sign - --entitlements "$(dirname "$0")/../src-tauri/entitlements.plist" "$f" 2>/dev/null || \
    codesign --force --sign - "$f"
done

# Sign the whole bundle
codesign --force --sign - "$APP_PATH"

echo "==> Refreshing Launch Services database..."
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP_PATH"

echo "==> Done. App registered with Launch Services."
