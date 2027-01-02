#!/bin/bash
# Makes the apps to hand out, on a Mac: dist/VampLive-macOS.dmg, and for Windows dist/VampLive-Windows-Setup.exe and the same
# program without an installer in dist/VampLive-Windows.zip. The installer is made with makensis (brew install makensis).
#   ./dist.sh          both
#   ./dist.sh mac      only macOS (Apple and Intel chips in one app)
#   ./dist.sh windows  only Windows 10/11, 64 bit
# With a certificate from Apple in the keychain ("Developer ID Application: …", for members of the Apple Developer Program) the
# Mac app is signed with it and looked through by Apple, so nobody is warned when they open it. Apple wants a key for that, which
# `xcrun notarytool store-credentials vamp-live` keeps. SIGN_AS names another certificate, or none if it is empty, and NOTARY
# another key.
# On a Windows computer `cargo build --release` makes the program as well. It is called livestems there and in target/,
# as the app was at first; only here does it get the name people see.
set -euo pipefail
cd "$(dirname "$0")"
what="${1:-both}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist target/tools

# Where a mistake happened is told by the place of the source, and the libraries' sources lie in the home folder, which has a
# person's name. The programs say ~ instead.
hide="--remap-path-prefix=$HOME=~"
nameless() {
    if LC_ALL=C grep -qaF "$HOME" "$1"; then
        echo "dist.sh: $1 tells where it was built" >&2
        exit 1
    fi
}

# Apple's computers look for anything bad in the file, which takes minutes. What they found then goes into the file itself, for
# those who open it without the Internet.
looked_through() {
    local id
    xcrun notarytool submit "$1" --keychain-profile "$notary" --wait --output-format json > "$1.json"
    id=$(plutil -extract id raw "$1.json")
    if [ "$(plutil -extract status raw "$1.json")" != Accepted ]; then
        xcrun notarytool log "$id" --keychain-profile "$notary" >&2
        exit 1
    fi
    xcrun stapler staple -q "$1"
    spctl --assess --type open --context context:primary-signature "$1"
}

mac() {
    local signer notary="${NOTARY:-vamp-live}"
    signer="${SIGN_AS-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)".*/\1/p' | head -1)}"
    # said now, and not after everything is compiled
    if [ -n "$signer" ] && ! xcrun notarytool history --keychain-profile "$notary" > /dev/null; then
        echo "dist.sh: no key for Apple. Keep one with: xcrun notarytool store-credentials $notary" >&2
        echo "Or make an app for this computer only: SIGN_AS= ./dist.sh mac" >&2
        exit 1
    fi
    export MACOSX_DEPLOYMENT_TARGET=11.0
    export CARGO_ENCODED_RUSTFLAGS="$hide"
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    cargo build --release --target aarch64-apple-darwin --target x86_64-apple-darwin
    local work app
    work=$(mktemp -d)
    app="$work/Vamp Live.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/Vamp Live" target/{aarch64,x86_64}-apple-darwin/release/livestems
    nameless "$app/Contents/MacOS/Vamp Live"
    cp assets/icon/icon.icns "$app/Contents/Resources/"
    cp assets/font/OFL.txt "$app/Contents/Resources/Thai font license.txt"
    python3 licenses.py {aarch64,x86_64}-apple-darwin > "$app/Contents/Resources/Licenses.txt"
    cat > "$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Vamp Live</string>
<key>CFBundleDisplayName</key><string>Vamp Live</string>
<key>CFBundleIdentifier</key><string>app.vamplive.player</string>
<key>CFBundleExecutable</key><string>Vamp Live</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Lets a phone on the same network control the show, when you switch that on.</string>
</dict></plist>
END
    if [ -n "$signer" ]; then
        # Apple asks for the hardened runtime. The app needs no exception from it
        codesign --force --timestamp --options runtime --sign "$signer" "$app"
    else
        # signed for this computer only: other Macs ask before the first start
        codesign --force --sign - "$app"
    fi
    codesign --verify --strict "$app"
    # a disk image to drag the app out of; assets/dmg/layout.sh made its picture and the places of the icons
    local disk="$work/disk" at="$work/at"
    mkdir -p "$disk/.background" "$at"
    mv "$app" "$disk/"
    ln -s /Applications "$disk/Applications"
    cp assets/dmg/back.tiff "$disk/.background/"
    cp assets/dmg/DS_Store "$disk/.DS_Store"
    cp assets/icon/icon.icns "$disk/.VolumeIcon.icns"
    hdiutil create -quiet -volname "Vamp Live" -srcfolder "$disk" -fs HFS+ -format UDRW "$work/rw.dmg"
    hdiutil attach -quiet -nobrowse -mountpoint "$at" "$work/rw.dmg"
    # says that the disk has an icon of its own
    xattr -wx com.apple.FinderInfo 0000000000000000040000000000000000000000000000000000000000000000 "$at"
    hdiutil detach -quiet "$at"
    hdiutil convert -quiet "$work/rw.dmg" -format UDZO -imagekey zlib-level=9 -o "$work/VampLive.dmg"
    hdiutil verify -quiet "$work/VampLive.dmg"
    if [ -n "$signer" ]; then
        codesign --timestamp --sign "$signer" "$work/VampLive.dmg"
        looked_through "$work/VampLive.dmg"
    fi
    mv -f "$work/VampLive.dmg" dist/VampLive-macOS.dmg
    rm -rf "$work"
}

windows() {
    # said now, and not after everything is compiled
    command -v makensis > /dev/null || { echo "dist.sh: no makensis. Get it with: brew install makensis" >&2; exit 1; }
    # a compiler for Windows, kept inside target/ and checked before use
    local tag=20261215 sum=b4351e7d29b9b0a706802a29e9006b0c617e06608d8d781d521d463c783bf46c
    local kit="$PWD/target/tools/llvm-mingw" t=x86_64-pc-windows-gnullvm
    if [ ! -x "$kit/bin/x86_64-w64-mingw32-clang" ]; then
        local dl="$PWD/target/tools/llvm-mingw.tar.xz"
        curl -fL -o "$dl" "https://github.com/mstorsjo/llvm-mingw/releases/download/$tag/llvm-mingw-$tag-ucrt-macos-universal.tar.xz"
        echo "$sum  $dl" | shasum -a 256 -c
        mkdir -p "$kit"
        tar xf "$dl" -C "$kit" --strip-components 1
        rm "$dl"
    fi
    rustup target add $t
    # last in PATH: the Mac's own compiler still builds what runs here
    export PATH="$PATH:$kit/bin"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
    export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
    export CXX_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang++
    export AR_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-ar
    export BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnullvm="--target=x86_64-w64-mingw32 '--sysroot=$kit/x86_64-w64-mingw32'"
    # everything inside the one file, so nothing has to be installed first
    export CXXSTDLIB_x86_64_pc_windows_gnullvm="static=c++"
    # parted by \x1f, because the folder's name may have spaces in it
    export CARGO_ENCODED_RUSTFLAGS=$'-Ctarget-feature=+crt-static\x1f-Lnative='"$kit/x86_64-w64-mingw32/lib"$'\x1f'"$hide"
    cargo build --release --target $t
    local work
    work=$(mktemp -d)
    mkdir "$work/Vamp Live"
    cp target/$t/release/livestems.exe "$work/Vamp Live/Vamp Live.exe"
    nameless "$work/Vamp Live/Vamp Live.exe"
    cp assets/font/OFL.txt "$work/Vamp Live/Thai font license.txt"
    python3 licenses.py $t > "$work/Vamp Live/Licenses.txt"
    rm -f dist/VampLive-Windows.zip dist/VampLive-Windows-Setup.exe
    makensis -V2 -INPUTCHARSET UTF8 -DVERSION="$version" -DSRC="$work/Vamp Live" -DOUT="$PWD/dist/VampLive-Windows-Setup.exe" assets/windows/setup.nsi
    (cd "$work" && zip -qr -X VampLive-Windows.zip "Vamp Live")
    mv "$work/VampLive-Windows.zip" dist/
    rm -rf "$work"
}

case "$what" in
    mac) mac ;;
    windows) windows ;;
    both) (mac); (windows) ;;
    *) echo "dist.sh [mac|windows]" >&2; exit 2 ;;
esac
ls -lh dist
