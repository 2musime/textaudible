#!/usr/bin/env bash
#
# Install each package in a clean container and prove it can run there:
# every shared library resolves, and the application starts and stays up.
#
# Usage: scripts/release/test.sh [version]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="${1:-$(node -p "require('$ROOT/package.json').version")}"
DIR="$ROOT/release/$VERSION"
RUN=(podman run --rm --security-opt label=disable -v "$DIR:/pkg:ro")

# Starts under a virtual display. Still running after 20 s counts as a pass:
# a missing library or a crash at start ends it sooner.
LAUNCH='
    missing=$(ldd /usr/bin/textaudible-app | grep "not found" || true)
    if [ -n "$missing" ]; then echo "MISSING LIBRARIES:"; echo "$missing"; exit 1; fi
    timeout 20 xvfb-run -a /usr/bin/textaudible-app >/tmp/app.log 2>&1 && code=0 || code=$?
    if [ "$code" != 124 ]; then echo "exited early ($code):"; tail -20 /tmp/app.log; exit 1; fi
    echo "libraries resolve, application starts"
'

fail=0
check() {
    local label="$1"; shift
    printf '%-30s ' "$label"
    if out=$("$@" 2>&1); then echo "ok ($(echo "$out" | tail -1))"; else echo "FAIL"; echo "$out" | tail -25 | sed "s/^/    /"; fail=1; fi
}

# 22.04 must refuse the package cleanly, not install an app that cannot start.
check "Ubuntu 22.04 (refuses)" "${RUN[@]}" "docker.io/library/ubuntu:22.04" bash -uo pipefail -c "
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update >/dev/null
    # Not -qq: that hides the reason, and the reason is what is checked.
    if apt-get install -y /pkg/Textaudible_${VERSION}_amd64.deb >/tmp/apt.log 2>&1; then
        echo 'installed on 22.04, but it needs glibc 2.39'; exit 1
    fi
    grep -q 'Depends: libc6 (>= 2.39)' /tmp/apt.log || { tail -5 /tmp/apt.log; exit 1; }
    echo 'apt refuses: needs libc6 2.39'"

for ubuntu in 24.04; do
    check "Ubuntu $ubuntu (.deb)" "${RUN[@]}" "docker.io/library/ubuntu:$ubuntu" bash -euo pipefail -c "
        export DEBIAN_FRONTEND=noninteractive
        apt-get -qq update >/dev/null
        apt-get -qq install -y xvfb xauth /pkg/Textaudible_${VERSION}_amd64.deb >/dev/null
        test -f /usr/share/metainfo/io.github.2musime.textaudible.metainfo.xml
        test -f /usr/share/icons/hicolor/128x128/apps/textaudible-app.png
        $LAUNCH"
done

for fedora in 43 44; do
    check "Fedora $fedora (.rpm)" "${RUN[@]}" "registry.fedoraproject.org/fedora:$fedora" bash -euo pipefail -c "
        dnf -q -y install xorg-x11-server-Xvfb xauth /pkg/textaudible-${VERSION}-1.x86_64.rpm >/dev/null
        rpm -q textaudible
        $LAUNCH"
done

check "AppImage (Ubuntu 24.04)" "${RUN[@]}" "docker.io/library/ubuntu:24.04" bash -euo pipefail -c "
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update >/dev/null
    apt-get -qq install -y xvfb xauth >/dev/null
    # AppImages never bundle the graphics and font stack (OpenGL, X11, Mesa,
    # fonts): it must match the machine's own drivers, and every desktop has
    # it. A bare container does not, so install exactly that set and no more,
    # so a library the AppImage genuinely lacks still fails the test.
    apt-get -qq install -y libgl1 libegl1 libgles2 libx11-6 libx11-xcb1 libxcb1 libdrm2 \
        libgbm1 libexpat1 libfontconfig1 libfreetype6 libfribidi0 libharfbuzz0b >/dev/null
    cp /pkg/Textaudible_${VERSION}_amd64.AppImage /tmp/app && chmod +x /tmp/app
    cd /tmp && ./app --appimage-extract >/dev/null
    timeout 20 xvfb-run -a /tmp/squashfs-root/AppRun >/tmp/app.log 2>&1 && code=0 || code=\$?
    if [ \"\$code\" != 124 ]; then echo \"exited early (\$code):\"; tail -20 /tmp/app.log; exit 1; fi
    echo 'application starts'"

check "SHA256SUMS" bash -c "cd '$DIR' && sha256sum -c SHA256SUMS --quiet && echo verified"

exit $fail
