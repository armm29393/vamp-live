#!/bin/bash
# Only after changing how the Mac disk image looks: draws its picture again and has Finder lay the window out.
# Keeps both results here (back.tiff, DS_Store) for dist.sh. Needs a Vamp Live.app to show:
#   assets/dmg/layout.sh <folder with Vamp Live.app>
set -euo pipefail
app="$(cd "$1" && pwd)/Vamp Live.app"
cd "$(dirname "$0")/../.."
here=assets/dmg vol="/Volumes/Vamp Live"
[ ! -e "$vol" ] || { echo "eject $vol first" >&2; exit 1; }
work=$(mktemp -d)
swift $here/draw.swift $here/back.tiff
mkdir -p "$work/disk/.background"
cp $here/back.tiff "$work/disk/.background/"
cp -R "$app" "$work/disk/"
ln -s /Applications "$work/disk/Applications"
hdiutil create -quiet -volname "Vamp Live" -srcfolder "$work/disk" -fs HFS+ -format UDRW "$work/rw.dmg"
hdiutil attach -quiet -noautoopen "$work/rw.dmg"
trap 'hdiutil detach -quiet "$vol" || true; rm -rf "$work"' EXIT
osascript <<'END'
with timeout of 40 seconds
    tell application "Finder"
        tell disk "Vamp Live"
            open
            set w to container window
            set current view of w to icon view
            set toolbar visible of w to false
            set statusbar visible of w to false
            set bounds of w to {300, 200, 940, 628}
            set o to icon view options of w
            set arrangement of o to not arranged
            set icon size of o to 112
            set text size of o to 13
            set background picture of o to file ".background:back.tiff"
            set position of item "Vamp Live.app" of w to {160, 146}
            set position of item "Applications" of w to {480, 146}
            close
            open
            update without registering applications
            delay 2
            close
        end tell
    end tell
end timeout
END
sync
for _ in 1 2 3 4 5; do [ -s "$vol/.DS_Store" ] && break; sleep 1; done
cp "$vol/.DS_Store" $here/DS_Store
