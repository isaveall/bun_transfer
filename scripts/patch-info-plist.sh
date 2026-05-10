#!/bin/bash
# patch-info-plist.sh — Inject NSServices and CFBundleDocumentTypes into the
# built .app bundle's Info.plist.
#
# Usage:  bash scripts/patch-info-plist.sh "path/to/文件传输.app"
# Run AFTER `tauri build` completes.

set -euo pipefail

APP_PATH="${1:?Usage: $0 <path-to-app-bundle>}"
PLIST="$APP_PATH/Contents/Info.plist"
BUNDLE_ID="com.xiamu.filetransfer"

if [ ! -f "$PLIST" ]; then
    echo "Error: Info.plist not found at $PLIST"
    exit 1
fi

echo "==> Patching Info.plist: $PLIST"

# ── NSServices ──────────────────────────────────────────────

# Clear existing NSServices if present
/usr/libexec/PlistBuddy -c "Delete :NSServices" "$PLIST" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :NSServices array" "$PLIST"

# --- Service 1: Send Text ---
/usr/libexec/PlistBuddy -c "Add :NSServices:0 dict" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSMessage string handleSendText:userData:error:" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSPortName string $BUNDLE_ID" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSMenuItem dict" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSMenuItem:default string 传输到文件传输" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSSendTypes array" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSSendTypes:0 string public.utf8-plain-text" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:0:NSSendTypes:1 string public.plain-text" "$PLIST"

# --- Service 2: Send Files ---
/usr/libexec/PlistBuddy -c "Add :NSServices:1 dict" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSMessage string handleSendFiles:userData:error:" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSPortName string $BUNDLE_ID" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSMenuItem dict" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSMenuItem:default string 传输到文件传输" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSSendTypes array" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSSendTypes:0 string public.file-url" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :NSServices:1:NSSendTypes:1 string public.filename" "$PLIST"

# ── CFBundleDocumentTypes (Finder "Open With") ──────────────

/usr/libexec/PlistBuddy -c "Delete :CFBundleDocumentTypes" "$PLIST" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes array" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0 dict" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0:CFBundleTypeRole string Viewer" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0:LSHandlerRank string Alternate" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes array" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes:0 string public.data" "$PLIST"
/usr/libexec/PlistBuddy -c "Add :CFBundleDocumentTypes:0:LSItemContentTypes:1 string public.content" "$PLIST"

echo "==> Info.plist patched successfully."
