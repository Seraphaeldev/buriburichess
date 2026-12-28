# Desktop packaging

buriburichess is a GUI app on Linux and macOS. No runtime assets are needed
besides the executable: the twelve piece sprites and the embedded subset font
are compiled into the binary and decoded into textures once at startup.

## Linux (install for the current user)

```bash
bash packaging/install-linux.sh
```

This builds a release binary, installs it to `~/.local/bin`, installs the icon
at the standard hicolor sizes, and writes a `.desktop` entry to
`~/.local/share/applications`. It then refreshes the desktop database where
supported. The game should appear in the application menu as **buriburichess**
and can also be started with `gtk-launch buriburichess`.

Required system libraries: X11, Xcursor, Xi, Xinerama and ALSA development
packages at build time, and their runtime counterparts when launched.

### Arch Linux

`PKGBUILD` builds from a source tarball whose top-level directory is
`buriburichess-0.1.0`. Put the `PKGBUILD` and the tarball in the same build
directory:

```bash
mkdir -p /tmp/buri-pkg
cp packaging/PKGBUILD /tmp/buri-pkg/
cd ..
cp -r buriburichess buriburichess-0.1.0
tar --exclude=target -czf /tmp/buri-pkg/buriburichess-0.1.0.tar.gz buriburichess-0.1.0
cd /tmp/buri-pkg && makepkg -si
```

## macOS

Build on a Mac (the `.app` format needs `iconutil` and `lipo` from Xcode
tools):

```bash
bash packaging/macos/build-app.sh
mv target/buriburichess.app /Applications/
```

For a universal app covering Apple Silicon and Intel:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash packaging/macos/build-app.sh aarch64-apple-darwin x86_64-apple-darwin
```

The script builds each target, combines them with `lipo`, and creates the app
bundle with the icon from `packaging/icons/macos/buriburichess.iconset`.

### Alternative: cargo-bundle

`Cargo.toml` already contains `[package.metadata.bundle]`, so `cargo-bundle`
can produce the same `.app` (and Linux `.deb` / AppImage):

```bash
cargo install cargo-bundle
cargo bundle --release --format osx
# Linux: cargo bundle --release --format deb
# Universal macOS:
cargo bundle --release -t aarch64-apple-darwin -t x86_64-apple-darwin
```

Code signing and notarization are not configured; you need an Apple Developer
ID and the signing fields described in the cargo-bundle docs to distribute the
app outside your own machine.

## Icons

The user-designed logo `assets/branding/buriburichess-logo.svg` is the source of
truth, kept verbatim. `packaging/icons/buriburichess.svg` is the app icon
derived from it: the full-bleed backdrop becomes a rounded square and the
artwork is centred with padding. PNGs in `packaging/icons/hicolor/` are for
Linux and the set in `packaging/icons/macos/buriburichess.iconset` is for
`iconutil`; `assets/branding/window-icon.rgba` holds the 16/32/64 px bitmaps
compiled into the window itself. The script regenerates all of these
(ImageMagick required):

```bash
python3 assets/branding/regenerate.py
```

Windows packaging is intentionally out of scope.
