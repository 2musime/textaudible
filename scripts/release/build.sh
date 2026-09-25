#!/usr/bin/env bash
#
# Build the Linux release: .deb and .AppImage for Ubuntu, .rpm for Fedora.
#
# Everything is compiled once, inside Ubuntu 24.04 (NFR-4.3, R-15): the
# binary then needs glibc 2.39 and runs on Ubuntu 24.04+ and Fedora 40+.
# Built on this Fedora 44 machine instead it would need glibc 2.43 and start
# almost nowhere else. The rpm is repacked in a
# Fedora container with rpmbuild so its payload can be compressed quickly.
#
# Nothing is installed on this machine; all work happens in containers.
#
# Usage: scripts/release/build.sh            # writes release/<version>/
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="$(node -p "require('$ROOT/package.json').version")"
OUT="$ROOT/release/$VERSION"
IMAGE="localhost/textaudible-build:ubuntu2404"
FEDORA="registry.fedoraproject.org/fedora:44"
# No relabelling of the source tree for SELinux; it is mounted read-only.
RUN=(podman run --rm --security-opt label=disable)

say() { printf '\n== %s\n' "$*"; }

say "Preflight"
"$ROOT/scripts/fetch-models.sh" --verify >/dev/null 2>&1 \
    || { echo "error: model weights missing or unverified; run scripts/fetch-models.sh" >&2; exit 1; }
"$ROOT/scripts/fetch-onnxruntime.sh" --verify
"$ROOT/scripts/fetch-kokoro-en.sh" --verify
if [ -n "$(git -C "$ROOT" status --porcelain)" ]; then
    echo "warning: the working tree has uncommitted changes; they will be built" >&2
fi
rm -rf "$OUT" && mkdir -p "$OUT/work"

say "Builder image (Ubuntu 24.04)"
podman build -q -t "$IMAGE" -f "$ROOT/scripts/release/Containerfile.ubuntu2404" "$ROOT/scripts/release"

say "Compile and bundle inside Ubuntu 24.04"
"${RUN[@]}" \
    -v "$ROOT:/src:ro" \
    -v "$OUT/work:/out" \
    -v textaudible-cargo-registry:/root/.cargo/registry \
    "$IMAGE" bash -euo pipefail -c '
        tar -C /src --exclude=./target --exclude=./node_modules --exclude=./dist \
            --exclude=./release --exclude=./.git -cf - . | tar -C /build -xf -
        npm ci --no-audit --no-fund
        npx tauri build --bundles deb,appimage
        cp target/release/bundle/deb/*.deb /out/
        cp target/release/bundle/appimage/*.AppImage /out/
        # The rpm is packed from the .deb contents: identical files, and
        # Tauri rpm staging holds only generated files, not the binary.
        dpkg-deb -x /out/*.deb /out/rpm-staged
        ldd --version | head -1 > /out/built-with-glibc.txt
    '

say "Repack the rpm with rpmbuild (Fedora)"
"${RUN[@]}" \
    -v "$ROOT/scripts/release:/spec:ro" \
    -v "$OUT/work:/work" \
    "$FEDORA" bash -euo pipefail -c "
        dnf -q -y install rpm-build >/dev/null 2>&1
        rpmbuild -bb /spec/textaudible.spec \
            --define 'version $VERSION' \
            --define 'staged /work/rpm-staged' \
            --define '_topdir /tmp/rpm' >/dev/null
        cp /tmp/rpm/RPMS/x86_64/*.rpm /work/
    "

say "Collect"
mv "$OUT"/work/*.deb "$OUT"/work/*.AppImage "$OUT"/work/*.rpm "$OUT/"
cp "$OUT/work/built-with-glibc.txt" "$OUT/"
rm -rf "$OUT/work"
(cd "$OUT" && sha256sum *.deb *.rpm *.AppImage > SHA256SUMS)
ls -la "$OUT"
cat "$OUT/SHA256SUMS"
