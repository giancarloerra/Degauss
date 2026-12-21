#!/usr/bin/env bash
# Build release-pinned RA Main with the existing Degauss frontend integration.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 1 || -e "$1" ]]; then
    echo "Usage: $0 NEW_OUTPUT_DIRECTORY (must not already exist)" >&2
    exit 1
fi
mkdir -p "$1"
build_root="$(cd "$1" && pwd)"
source_pin=ecb68b761d0da9bd628a4b98b99ef3d6470c96c6
archive_sha=842924dc1c0f5662e5cb9f68327223ee26b6ea359e7b475865601c694a734c06
curl --fail --location --silent --show-error \
    "https://codeload.github.com/odelot/Main_MiSTer/tar.gz/${source_pin}" \
    -o "$build_root/upstream.tar.gz"
actual_sha="$(shasum -a 256 "$build_root/upstream.tar.gz" | awk '{print $1}')"
[[ "$actual_sha" == "$archive_sha" ]] || { echo "RA source checksum mismatch" >&2; exit 1; }
ca_sha=427c064216761a1e72a8b30f0d954d08cb6e4435a82091fb865afd20c8497285
curl --fail --location --silent --show-error \
    https://curl.se/ca/cacert-2026-11-05.pem \
    -o "$build_root/MiSTer_RA_Degauss.cacert.pem"
actual_ca_sha="$(shasum -a 256 "$build_root/MiSTer_RA_Degauss.cacert.pem" | awk '{print $1}')"
[[ "$actual_ca_sha" == "$ca_sha" ]] || { echo "CA bundle checksum mismatch" >&2; exit 1; }
mkdir "$build_root/source"
tar -xzf "$build_root/upstream.tar.gz" --strip-components=1 -C "$build_root/source"
cd "$build_root/source"
# The pinned release contains its achievement dependency. Never build the
# upstream Makefile's permitted no-rcheevos variant as an RA replacement.
test -s lib/rcheevos/include/rc_client.h
test -s lib/rcheevos/src/rc_client.c
patch --fuzz=0 -p1 < "$here/support/ra-main/frontend.patch"
patch --fuzz=0 -p1 < "$here/support/ra-main/tls.patch"
patch --fuzz=0 -p1 < "$here/support/ra-main/controller.patch"
patch --fuzz=0 -p1 < "$here/support/ra-main/mgl-pages.patch"
patch --fuzz=0 -p1 < "$here/support/ra-main/crt-only.patch"
patch --fuzz=0 -p1 < "$here/support/ra-main/media.patch"
image=degauss-ra-main-build:bookworm-gcc10
# Rebuild from the checked-in recipe (Docker may reuse matching layers), rather
# than trusting whatever an existing local image tag happens to reference.
docker build -t "$image" "$here/support/ra-main"
# Exercise Linux input, terminal and TLS boundaries in the same build environment
# on every host, including macOS. No substitute platform headers are needed.
docker run --rm --network none -v "$PWD:/src:ro" -w /src \
    -u "$(id -u):$(id -g)" "$image" bash -ec '
python3 tests/run-ra-controller-tests.py
python3 tests/run-ra-debug-log-tests.py
python3 tests/run-degauss-controls-tests.py
bash tests/run-degauss-physical-cd-tests.sh
bash tests/run-degauss-shortcut-tests.sh
bash tests/run-degauss-video-tests.sh
python3 tests/run-degauss-media-tests.py
python3 tests/run-degauss-shadow-mask-tests.py
python3 tests/run-degauss-yc-tests.py
python3 tests/run-degauss-core-menu-tests.py
python3 tests/run-degauss-mgl-page-tests.py
python3 tests/run-degauss-crt-only-tests.py
python3 tests/run-degauss-analog-timing-tests.py
python3 tests/degauss_script_handover_test.py
python3 tests/degauss_native_scripts_test.py
python3 tests/run-ra-http-tests.py
'
docker run --rm --network none -v "$PWD:/src" -w /src \
    -u "$(id -u):$(id -g)" "$image" \
    make BASE=arm-linux-gnueabihf \
    CC="arm-linux-gnueabihf-gcc-10 -mcpu=cortex-a9 -mfpu=neon -mfloat-abi=hard" \
    V=1 2>&1 | tee "$build_root/build.log"
grep -q -- '-DHAS_RCHEEVOS=1' "$build_root/build.log"
test -s bin/lib/rcheevos/src/rc_client.c.o
docker run --rm --network none -v "$PWD:/src:ro" "$image" \
    arm-linux-gnueabihf-nm -C /src/bin/MiSTer.elf > "$build_root/symbols.txt"
for symbol in ' T rc_client_create$' ' T achievements_init\(\)$' \
    ' T __wrap_rc_evaluate_trigger$' ' T __wrap_rc_evaluate_lboard$' \
    ' T degauss_should_take_menu\(' ' T degauss_shortcut_handle_keyboard_event\('; do
    grep -Eq "$symbol" "$build_root/symbols.txt"
done
docker run --rm --network none -v "$PWD:/src:ro" "$image" \
    arm-linux-gnueabihf-readelf --version-info /src/bin/MiSTer.elf > "$build_root/abi-versions.txt"
python3 - "$build_root/abi-versions.txt" <<'PYABI'
import pathlib
import re
import sys
text = pathlib.Path(sys.argv[1]).read_text()
for namespace, limit in (("GLIBC", (2, 31)), ("GLIBCXX", (3, 4, 28))):
    versions = {tuple(map(int, value.split(".")))
                for value in re.findall(namespace + r"_([0-9]+(?:\.[0-9]+)+)", text)}
    if not versions or max(versions) > limit:
        raise SystemExit(f"RA Main ABI check failed: {namespace} requirements {sorted(versions)} exceed {limit} or are missing")
PYABI
cp bin/MiSTer "$build_root/MiSTer_RA_Degauss"
shasum -a 256 "$build_root/MiSTer_RA_Degauss"
printf 'RA Main source: %s\nDegauss integration base: 809893ddb8e3f7f40797579e0ed8178b03d558f8\n' \
    "$source_pin" > "$build_root/SOURCE-PINS.txt"
printf 'Degauss frontend patch SHA256: %s\n' "$(shasum -a 256 "$here/support/ra-main/frontend.patch" | awk '{print $1}')" >> "$build_root/SOURCE-PINS.txt"
printf 'Degauss MGL pages patch SHA256: %s\n' "$(shasum -a 256 "$here/support/ra-main/mgl-pages.patch" | awk '{print $1}')" >> "$build_root/SOURCE-PINS.txt"
printf 'Degauss CRT-only patch SHA256: %s\n' "$(shasum -a 256 "$here/support/ra-main/crt-only.patch" | awk '{print $1}')" >> "$build_root/SOURCE-PINS.txt"
printf 'Degauss media patch SHA256: %s\n' "$(shasum -a 256 "$here/support/ra-main/media.patch" | awk '{print $1}')" >> "$build_root/SOURCE-PINS.txt"
printf 'CA bundle: curl Mozilla 2026-11-05 (MPL-2.0), SHA256 %s\n' "$ca_sha" >> "$build_root/SOURCE-PINS.txt"
# Keep corresponding patched source and its build instructions with the binary.
mkdir -p "$build_root/rebuild/scripts" "$build_root/rebuild/support"
cp "$here/scripts/build-ra-main.sh" "$here/scripts/package-ra-main.py" "$build_root/rebuild/scripts/"
cp -R "$here/support/ra-main" "$build_root/rebuild/support/ra-main"
python3 "$here/scripts/package-ra-main.py" "$build_root"
printf 'Built %s\n' "$build_root/MiSTer_RA_Degauss"
