#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LINUX_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_DIR="$(cd "$LINUX_DIR/.." && pwd)"
DIST_DIR="$REPO_DIR/dist"

CARGO_FLAGS=(--release --locked)
for arg in "$@"; do
    case "$arg" in
        --offline) CARGO_FLAGS+=(--offline) ;;
        *) echo "Unknown arg: $arg" >&2; exit 1 ;;
    esac
done

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$LINUX_DIR/Cargo.toml" | head -n1)"
ARCH="$(uname -m)"
case "$ARCH" in
    x86_64)  DEB_ARCH="amd64" ;;
    aarch64) DEB_ARCH="arm64" ;;
    *)       DEB_ARCH="$ARCH" ;;
esac

echo "==> Building HoldOn v$VERSION ($ARCH)..."
cargo build "${CARGO_FLAGS[@]}" --manifest-path "$LINUX_DIR/Cargo.toml"

BIN_PATH="$LINUX_DIR/target/release/holdon"
mkdir -p "$DIST_DIR"

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

# ---------------------------------------------------------------------------
# 1. Universal portable tarball (.tar.gz)
# ---------------------------------------------------------------------------
STAGE_NAME="holdon-${VERSION}-linux-${ARCH}"
STAGE_DIR="$WORK_DIR/$STAGE_NAME"
mkdir -p "$STAGE_DIR/bin" \
         "$STAGE_DIR/share/applications" \
         "$STAGE_DIR/share/icons/hicolor/scalable/apps" \
         "$STAGE_DIR/share/udev" \
         "$STAGE_DIR/share/systemd"

install -m755 "$BIN_PATH" "$STAGE_DIR/bin/holdon"
install -m644 "$SCRIPT_DIR/holdon.desktop" "$STAGE_DIR/share/applications/holdon.desktop"
install -m644 "$LINUX_DIR/assets/holdon.svg" "$STAGE_DIR/share/icons/hicolor/scalable/apps/holdon.svg"
install -m644 "$SCRIPT_DIR/72-holdon-input.rules" "$STAGE_DIR/share/udev/72-holdon-input.rules"
install -m644 "$SCRIPT_DIR/holdon.service" "$STAGE_DIR/share/systemd/holdon.service"
install -m755 "$SCRIPT_DIR/install.sh" "$STAGE_DIR/install.sh"
install -m755 "$SCRIPT_DIR/uninstall.sh" "$STAGE_DIR/uninstall.sh"
install -m644 "$LINUX_DIR/README.md" "$STAGE_DIR/README.md"
install -m644 "$REPO_DIR/LICENSE" "$STAGE_DIR/LICENSE"

TARBALL="$DIST_DIR/${STAGE_NAME}.tar.gz"
tar -C "$WORK_DIR" -czf "$TARBALL" "$STAGE_NAME"
echo "==> Created $TARBALL"

# ---------------------------------------------------------------------------
# 2. Universal single-file self-extracting installer (.run)
# ---------------------------------------------------------------------------
RUN_FILE="$DIST_DIR/${STAGE_NAME}.run"
cat > "$RUN_FILE" <<'HEADER'
#!/usr/bin/env bash
set -euo pipefail
TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT
ARCHIVE_LINE="$(awk '/^__HOLDON_ARCHIVE_BELOW__$/ {print NR + 1; exit 0;}' "$0")"
tail -n +"$ARCHIVE_LINE" "$0" | tar -xzf - -C "$TMPDIR"
PKG_DIR="$(find "$TMPDIR" -mindepth 1 -maxdepth 1 -type d | head -n1)"
exec "$PKG_DIR/install.sh" "$@"
__HOLDON_ARCHIVE_BELOW__
HEADER
cat "$TARBALL" >> "$RUN_FILE"
chmod +x "$RUN_FILE"
echo "==> Created $RUN_FILE"

# ---------------------------------------------------------------------------
# 3. Native .deb package (Ubuntu / Debian / Mint / Pop!_OS)
# ---------------------------------------------------------------------------
if command -v ar >/dev/null 2>&1; then
    DEB_WORK="$WORK_DIR/deb"
    DEB_DATA="$DEB_WORK/data"
    DEB_CTRL="$DEB_WORK/control"
    mkdir -p "$DEB_DATA/usr/bin" \
             "$DEB_DATA/usr/share/applications" \
             "$DEB_DATA/usr/share/icons/hicolor/scalable/apps" \
             "$DEB_DATA/usr/lib/udev/rules.d" \
             "$DEB_DATA/usr/share/doc/holdon" \
             "$DEB_CTRL"

    install -m755 "$BIN_PATH" "$DEB_DATA/usr/bin/holdon"
    install -m644 "$SCRIPT_DIR/holdon.desktop" "$DEB_DATA/usr/share/applications/holdon.desktop"
    install -m644 "$LINUX_DIR/assets/holdon.svg" "$DEB_DATA/usr/share/icons/hicolor/scalable/apps/holdon.svg"
    install -m644 "$SCRIPT_DIR/72-holdon-input.rules" "$DEB_DATA/usr/lib/udev/rules.d/72-holdon-input.rules"
    install -m644 "$REPO_DIR/LICENSE" "$DEB_DATA/usr/share/doc/holdon/copyright"

    INSTALLED_KB="$(du -sk "$DEB_DATA" | awk '{print $1}')"
    cat > "$DEB_CTRL/control" <<EOF
Package: holdon
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Depends: libc6
Maintainer: HoldOn Contributors <https://github.com/manfred-exz/hold-on>
Homepage: https://github.com/manfred-exz/hold-on
Description: Predictable Play/Pause controller and floating Media Picker
 HoldOn turns your hardware Play/Pause key into a predictable controller for
 all MPRIS2 media sessions on Linux (Wayland & X11), with single active
 playback, 2-second continuous-tap source switching, a 5-theme floating
 Media Picker, and instant udev uaccess setup for 500ms long-press.
EOF

    cat > "$DEB_CTRL/postinst" <<'EOF'
#!/bin/sh
set -e
if [ -x /usr/bin/udevadm ]; then
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --subsystem-match=input --action=change >/dev/null 2>&1 || true
    udevadm trigger --name-match=uinput --action=change >/dev/null 2>&1 || true
fi
if [ -x /usr/bin/update-desktop-database ]; then
    update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF
    chmod 755 "$DEB_CTRL/postinst"

    cat > "$DEB_CTRL/postrm" <<'EOF'
#!/bin/sh
set -e
if [ -x /usr/bin/udevadm ]; then
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --subsystem-match=input --action=change >/dev/null 2>&1 || true
fi
exit 0
EOF
    chmod 755 "$DEB_CTRL/postrm"

    printf '2.0\n' > "$DEB_WORK/debian-binary"
    tar --owner=0 --group=0 -C "$DEB_CTRL" -czf "$DEB_WORK/control.tar.gz" .
    tar --owner=0 --group=0 -C "$DEB_DATA" -czf "$DEB_WORK/data.tar.gz" .

    DEB_FILE="$DIST_DIR/holdon_${VERSION}_${DEB_ARCH}.deb"
    rm -f "$DEB_FILE"
    (cd "$DEB_WORK" && ar rcs "$DEB_FILE" debian-binary control.tar.gz data.tar.gz)
    echo "==> Created $DEB_FILE"
fi

# ---------------------------------------------------------------------------
# 4. Native .rpm package (Fedora / RHEL / openSUSE)
# ---------------------------------------------------------------------------
if command -v rpmbuild >/dev/null 2>&1; then
    RPM_TOP="$WORK_DIR/rpmbuild"
    mkdir -p "$RPM_TOP/SOURCES" "$RPM_TOP/SPECS" "$RPM_TOP/RPMS" "$RPM_TOP/BUILD" "$RPM_TOP/SRPMS" "$RPM_TOP/TMP"
    install -m755 "$BIN_PATH" "$RPM_TOP/SOURCES/holdon"
    install -m644 "$SCRIPT_DIR/holdon.desktop" "$RPM_TOP/SOURCES/holdon.desktop"
    install -m644 "$LINUX_DIR/assets/holdon.svg" "$RPM_TOP/SOURCES/holdon.svg"
    install -m644 "$SCRIPT_DIR/72-holdon-input.rules" "$RPM_TOP/SOURCES/72-holdon-input.rules"
    install -m644 "$REPO_DIR/LICENSE" "$RPM_TOP/SOURCES/LICENSE"
    cp "$SCRIPT_DIR/holdon.spec" "$RPM_TOP/SPECS/holdon.spec"

    rpmbuild -bb \
        --define "_topdir $RPM_TOP" \
        --define "_tmppath $RPM_TOP/TMP" \
        --define "pkg_version $VERSION" \
        --define "debug_package %{nil}" \
        --define "_debugsource_packages 0" \
        --define "dist %{nil}" \
        "$RPM_TOP/SPECS/holdon.spec" >/dev/null

    BUILT_RPM="$(find "$RPM_TOP/RPMS" -name '*.rpm' | head -n1)"
    if [[ -n "$BUILT_RPM" ]]; then
        RPM_FILE="$DIST_DIR/$(basename "$BUILT_RPM")"
        cp "$BUILT_RPM" "$RPM_FILE"
        echo "==> Created $RPM_FILE"
    fi
fi

# ---------------------------------------------------------------------------
# 5. SHA256 checksums
# ---------------------------------------------------------------------------
(
    cd "$DIST_DIR"
    shopt -s nullglob
    sha256sum "holdon-$VERSION-"* "holdon_${VERSION}_"* > SHA256SUMS.txt
)
echo ""
echo "==> All Linux packages generated in $DIST_DIR:"
ls -lh "$DIST_DIR"
