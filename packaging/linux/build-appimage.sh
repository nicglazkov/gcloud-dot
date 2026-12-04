#!/usr/bin/env bash
# Builds an AppImage for distributions the .deb does not cover.
set -euo pipefail

VERSION="${1:?usage: build-appimage.sh <version> <arch> <target-dir>}"
ARCH="${2:?}"
TARGET_DIR="${3:?}"

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

APPDIR="$STAGE/GCloudDot.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m 0755 "$TARGET_DIR/gcloud-dot" "$APPDIR/usr/bin/gcloud-dot"
install -m 0755 "$TARGET_DIR/gcloud-dot-tray" "$APPDIR/usr/bin/gcloud-dot-tray"
install -m 0644 "$ROOT/packaging/linux/gcloud-dot.desktop" \
                "$APPDIR/gcloud-dot.desktop"
cp "$APPDIR/gcloud-dot.desktop" "$APPDIR/usr/share/applications/"
cp "$ROOT/site/img/appicon.png" "$APPDIR/gcloud-dot.png"
cp "$ROOT/site/img/appicon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/gcloud-dot.png"

# AppRun forwards arguments so one AppImage serves both the tray and the CLI:
#   ./GCloud_Dot.AppImage            starts the tray
#   ./GCloud_Dot.AppImage status     runs the command
# Without this the CLI inside would be unreachable, which matters most on the
# servers where an AppImage is the only practical install.
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
if [ $# -eq 0 ]; then
  exec "$HERE/usr/bin/gcloud-dot-tray"
fi
case "$1" in
  tray) shift; exec "$HERE/usr/bin/gcloud-dot-tray" "$@" ;;
  *)    exec "$HERE/usr/bin/gcloud-dot" "$@" ;;
esac
EOF
chmod +x "$APPDIR/AppRun"

# Pinned release, checked against the sha256 GitHub publishes for the asset.
# The old "continuous" build could change under us between two runs.
TOOL="$STAGE/appimagetool"
TOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
TOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
curl -fsSL -o "$TOOL" "$TOOL_URL"
echo "$TOOL_SHA256  $TOOL" | sha256sum -c - >/dev/null
chmod +x "$TOOL"

# --appimage-extract-and-run avoids needing FUSE, which GitHub runners lack.
ARCH="$ARCH" "$TOOL" --appimage-extract-and-run \
  "$APPDIR" "$ROOT/GCloud_Dot-${VERSION}-${ARCH}.AppImage" >/dev/null
echo "wrote GCloud_Dot-${VERSION}-${ARCH}.AppImage"
