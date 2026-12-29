#!/usr/bin/env bash
# Builds, packages and signs one Xbox sample on a Linux machine: the developer fast path of the
# workflow xbox-uwp.yml. CI stays the final check; this script skips its clippy, import audit and
# certification kit.
#
#   scripts/uwp/linux/build-xbox.sh --app catalog|renderers [--profile <cargo profile>] [--no-debug-server]
#
# The profile defaults to xbox-test, as in CI. The output folder (printed at the end) holds the signed .msix and the <identity>.cer of its test
# certificate, the layout scripts/uwp/console/deploy-xbox.sh --app <app> <dir> takes.
#
# Environment (all optional):
#   FERROUI_LOCAL_BUILD_DIR  build output, Skia archive, test certificates, packages
#                            (default: target/xbox-local in the repository)
#   XWIN_DIR                 cargo-xwin cache with the splatted MSVC CRT and Windows SDK (it holds
#                            xwin/crt and xwin/sdk; default: ~/.cache/cargo-xwin, filled on first use)
#   XWIN_VERSION             Visual Studio manifest cargo-xwin takes the CRT from (default: 18). The
#                            Skia archive of CI is compiled with the STL of the runner's Visual
#                            Studio, which calls vectorized helpers (__std_min_element_f_, ...) the
#                            CRT of VS 17 (14.44) lacks; keep one cache directory per version.
#   MSIX_TOOLS_DIR           folder with msix-build/bin/makemsix (+ msix-build/lib/libmsix.so) and
#                            osslsigncode-build/osslsigncode; MAKEMSIX and OSSLSIGNCODE name the
#                            programs directly instead (default: found on PATH)
#   FERROUI_XWIN_IMAGE       podman image of scripts/uwp/linux/Containerfile (default:
#                            localhost/ferroui-xwin:2, built on first use)
#   FERROUI_REPO             <owner>/<name> on GitHub that has the Skia artifact (default: origin)
#   SKIA_RUN_ID              the workflow run to take the Skia archive from (default: the newest
#                            one that has the artifact skia-binaries-x86_64-pc-windows-msvc-static)
set -euo pipefail

fail() { printf 'build-xbox: %s\n' "$*" >&2; exit 1; }

APP=""
PROFILE=xbox-test
DEBUG_SERVER=true
while (( $# )); do
  case "$1" in
    --app) APP="${2:-}"; shift 2 || fail "--app needs a value" ;;
    --no-debug-server) DEBUG_SERVER=false; shift ;;
    --profile) PROFILE="${2:-}"; shift 2 || fail "--profile needs a value" ;;
    *) fail "Usage: $0 --app catalog|renderers [--profile <cargo profile>] [--no-debug-server]" ;;
  esac
done
case "$APP" in
  catalog) SLUG=control-catalog-xbox; SAMPLE=ControlCatalog.Xbox; LOGOS=catalog ;;
  renderers) SLUG=xbox-renderer-probe; SAMPLE=XboxRendererProbe; LOGOS=controller ;;
  *) fail "Usage: $0 --app catalog|renderers [--profile <cargo profile>] [--no-debug-server]" ;;
esac
[[ -n "$PROFILE" ]] || fail "--profile needs a value"
CARGO_FEATURES=()
if [[ "$APP" == catalog && "$PROFILE" == xbox-test && "$DEBUG_SERVER" == true ]]; then
  CARGO_FEATURES=(--features debug-server)
else
  DEBUG_SERVER=false
fi
# CI builds xbox-test (release optimisation and panic = abort, no LTO) with line tables for the PDB.
PROFILE_ENV="$(tr a-z- A-Z_ <<<"$PROFILE")"

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
TARGET=x86_64-pc-windows-msvc
BUILD="${FERROUI_LOCAL_BUILD_DIR:-$ROOT/target/xbox-local}"
XWIN="${XWIN_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin}"
IMAGE="${FERROUI_XWIN_IMAGE:-localhost/ferroui-xwin:2}"
CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
mkdir -p "$BUILD" "$XWIN"
BUILD="$(cd "$BUILD" && pwd)"
XWIN="$(cd "$XWIN" && pwd)"

MAKEMSIX="${MAKEMSIX:-}"
OSSLSIGNCODE="${OSSLSIGNCODE:-}"
if [[ -n "${MSIX_TOOLS_DIR:-}" ]]; then
  MAKEMSIX="${MAKEMSIX:-$MSIX_TOOLS_DIR/msix-build/bin/makemsix}"
  OSSLSIGNCODE="${OSSLSIGNCODE:-$MSIX_TOOLS_DIR/osslsigncode-build/osslsigncode}"
  export LD_LIBRARY_PATH="$MSIX_TOOLS_DIR/msix-build/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
MAKEMSIX="${MAKEMSIX:-makemsix}"
OSSLSIGNCODE="${OSSLSIGNCODE:-osslsigncode}"
for tool in "$MAKEMSIX" "$OSSLSIGNCODE" podman gh openssl python3 unzip; do
  command -v "$tool" >/dev/null || fail "$tool was not found (see the environment at the top of $0)"
done

START=$SECONDS
step() { printf '\n== %s (%ss)\n' "$*" "$((SECONDS - START))"; }

# --- The build image -------------------------------------------------------------------------------
if ! podman image exists "$IMAGE"; then
  step "Building the image $IMAGE"
  podman build -t "$IMAGE" -f "$ROOT/scripts/uwp/linux/Containerfile" "$ROOT/scripts/uwp/linux"
fi

# --- Skia with the static C runtime ------------------------------------------------------------------
# CI compiles it once (no published binary has /MT) and uploads the archive as an artifact; the key of
# the archive is in its file name, which skia-bindings expands from {key} in SKIA_BINARIES_URL.
SKIA_DIR="$BUILD/skia"
SKIA_ARTIFACT=skia-binaries-x86_64-pc-windows-msvc-static
mkdir -p "$SKIA_DIR"
if ! compgen -G "$SKIA_DIR/skia-binaries-*.tar.gz" >/dev/null; then
  step "Downloading the Skia archive"
  if [[ -n "${FERROUI_REPO:-}" ]]; then
    REPO="$FERROUI_REPO"
  else
    REPO="$(git -C "$ROOT" remote get-url origin | sed -E 's#^(https://github\.com/|git@github\.com:)##; s#\.git$##')"
  fi
  RUN="${SKIA_RUN_ID:-}"
  if [[ -z "$RUN" ]]; then
    RUN="$(gh api "repos/$REPO/actions/artifacts?name=$SKIA_ARTIFACT&per_page=20" \
      --jq '[.artifacts[] | select(.expired | not)] | sort_by(.created_at) | last | .workflow_run.id // empty')"
    [[ -n "$RUN" ]] || fail "no run of $REPO has the artifact $SKIA_ARTIFACT yet (set SKIA_RUN_ID, or run xbox-uwp.yml)"
  fi
  TMP_SKIA="$(mktemp -d "$SKIA_DIR/.download.XXXXXX")"
  gh run download -R "$REPO" "$RUN" --name "$SKIA_ARTIFACT" --dir "$TMP_SKIA"
  found="$(find "$TMP_SKIA" -name 'skia-binaries-*.tar.gz' | head -n1)"
  [[ -n "$found" ]] || fail "the artifact $SKIA_ARTIFACT of the run $RUN has no skia-binaries-*.tar.gz"
  mv "$found" "$SKIA_DIR/"
  rm -rf -- "$TMP_SKIA"
fi
SKIA_BINARIES_URL="file://$SKIA_DIR/skia-binaries-{key}.tar.gz"

# --- Build -----------------------------------------------------------------------------------------
# Same flags as CI: the static C runtime for the target only (build scripts keep theirs), line tables
# for the profile. The container has clang-cl, lld-link, llvm-lib and libclang; cargo-xwin sets the include and
# library paths of the xwin CRT/SDK. The host's sccache wrapper and mold link flag are not in the
# image, so both are turned off for the run. Every path is mounted at its host path.
# The build script of the ProGPU native engine calls CMake itself, so it gets the toolchain file
# cargo-xwin writes through CMake's own environment variable, and the full path of the compiler (CMake
# reads a bare name on its command line as a file of the source folder); its WebGPU header is kept with
# the build.
#
# bindgen reads the variable with the target's own spelling before the one cargo-xwin sets, which
# lacks the target: wgpu-native has bindgen evaluate macros of the MSVC headers (UINT32_MAX) in a
# second pass that knows the target only from these arguments.
BINDGEN_ARGS="--target=$TARGET -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH -I$XWIN/xwin/crt/include"
for folder in ucrt um shared winrt; do BINDGEN_ARGS+=" -I$XWIN/xwin/sdk/include/$folder"; done
step "Building $SLUG ($PROFILE, $TARGET)"
# A killed or interrupted script must not leave the build running: stopping the podman client does not
# stop the container, so it gets a name and is stopped on exit.
CONTAINER="ferroui-xbox-build-$$"
# Parts of the cargo and rustup homes may be symlinks to another disk (registry, toolchains); their
# targets are mounted at their own paths so the links resolve inside the container too.
LINKED_MOUNTS=()
for link in "$CARGO_DIR"/* "$RUSTUP_DIR"/*; do
  if [[ -L "$link" ]]; then
    target="$(readlink -f "$link")"
    LINKED_MOUNTS+=(-v "$target:$target")
  fi
done
trap 'podman stop -i -t 5 "$CONTAINER" >/dev/null 2>&1 || true' EXIT
trap 'exit 130' INT TERM HUP
podman run --rm --name "$CONTAINER" --security-opt label=disable \
  -v "$ROOT:$ROOT" -v "$BUILD:$BUILD" -v "$XWIN:$XWIN" \
  -v "$CARGO_DIR:$CARGO_DIR" -v "$RUSTUP_DIR:$RUSTUP_DIR" "${LINKED_MOUNTS[@]}" \
  -w "$ROOT" \
  -e CARGO_HOME="$CARGO_DIR" -e RUSTUP_HOME="$RUSTUP_DIR" \
  -e PATH="$CARGO_DIR/bin:/usr/local/bin:/usr/bin" \
  -e CARGO_TARGET_DIR="$BUILD/target" \
  -e XWIN_CACHE_DIR="$XWIN" \
  -e XWIN_VERSION="${XWIN_VERSION:-18}" \
  -e XWIN_ACCEPT_LICENSE=1 \
  -e RUSTC_WRAPPER= \
  -e CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS= \
  -e CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
  -e FERROUI_PDFIUM_DOWNLOAD=0 \
  -e CMAKE_TOOLCHAIN_FILE="$XWIN/cmake/clang-cl/$TARGET-toolchain.cmake" \
  -e PROGPU_NATIVE_CXX_COMPILER=/usr/bin/clang-cl \
  -e PROGPU_NATIVE_CACHE="$BUILD/progpu-native" \
  -e "BINDGEN_EXTRA_CLANG_ARGS_$TARGET=$BINDGEN_ARGS" \
  -e "CARGO_PROFILE_${PROFILE_ENV}_DEBUG=line-tables-only" \
  -e CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-auto}" \
  -e SKIA_BINARIES_URL="$SKIA_BINARIES_URL" \
  "$IMAGE" \
  cargo xwin build --locked --profile "$PROFILE" --target "$TARGET" -p "$SLUG" "${CARGO_FEATURES[@]}"

PROFILE_DIR="$PROFILE"
[[ "$PROFILE" == dev ]] && PROFILE_DIR=debug
EXE="$BUILD/target/$TARGET/$PROFILE_DIR/$SLUG.exe"
[[ -f "$EXE" ]] || fail "the build left no $EXE"

# --- Package layout --------------------------------------------------------------------------------
# As in CI: the executable (ANGLE, HarfBuzz and Skia are linked statically), the logos, and the manifest
# with a version stamped in.
#
# A local build is its own package: identity <Name>.Local and display name "<name> (local)", so it
# installs next to the CI build of the same sample instead of over it, and neither blocks the other's
# updates (deploy-xbox.sh never uninstalls). Version 0.2.<days since 2026-01-01>.<minute of the day,
# UTC>: every field stays below 65536 (until the year 2205) and it rises with every build a minute or
# more apart, so each local build replaces the previous local one.
step "Laying out the package"
NOW="$(date -u +%s)"
DAYS=$(( (NOW - 1767225600) / 86400 ))
MINUTE=$(( (NOW % 86400) / 60 ))
VERSION="0.2.$DAYS.$MINUTE"
PKG="$BUILD/package/$SLUG"
LAYOUT="$PKG/layout"
OUT="$BUILD/out/$SLUG"
rm -rf -- "$LAYOUT" "$OUT"
mkdir -p "$LAYOUT" "$OUT"
cp "$EXE" "$LAYOUT/"
python3 -I "$ROOT/scripts/uwp/make-logos.py" "$LAYOUT/Assets" "$LOGOS"
read -r IDENTITY PUBLISHER < <(python3 -I - "$ROOT/samples/$SAMPLE/AppxManifest.xml" "$LAYOUT/AppxManifest.xml" "$VERSION" "$DEBUG_SERVER" <<'PY'
import re
import sys
import xml.etree.ElementTree as ET

source, target, version, debug_server = sys.argv[1:]
text = open(source, encoding="utf-8").read()
# Keep the source markup outside the identity, display names and optional test capabilities.
text, count = re.subn(r'(<Identity\b[^>]*?\bVersion=")[^"]*(")', lambda m: m.group(1) + version + m.group(2), text, count=1)
if count != 1:
    sys.exit("no <Identity Version=...> in " + source)
text, count = re.subn(r'(<Identity\b[^>]*?\bName=")([^"]*)(")', lambda m: m.group(1) + m.group(2) + ".Local" + m.group(3), text, count=1)
if count != 1:
    sys.exit("no <Identity Name=...> in " + source)
text = re.sub(r'(<DisplayName>)([^<]*)(</DisplayName>)', lambda m: m.group(1) + m.group(2) + " (local)" + m.group(3), text, count=1)
text = re.sub(r'(<uap:VisualElements\b[^>]*?\bDisplayName=")([^"]*)(")', lambda m: m.group(1) + m.group(2) + " (local)" + m.group(3), text, count=1)
if debug_server == "true":
    text = text.replace('IgnorableNamespaces="uap"', '''xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap"''', 1)
    text = text.replace("</Package>", """  <Capabilities>
    <Capability Name="privateNetworkClientServer" />
    <rescap:Capability Name="inputInjectionBrokered" />
  </Capabilities>
</Package>""", 1)
open(target, "w", encoding="utf-8", newline="").write(text)
ns = "{http://schemas.microsoft.com/appx/manifest/foundation/windows10}"
identity = ET.fromstring(text.encode("utf-8")).find(ns + "Identity")
assert identity.attrib["Version"] == version
print(identity.attrib["Name"], identity.attrib["Publisher"])
PY
)
echo "Package identity: $IDENTITY, $PUBLISHER, version $VERSION"

# --- Test certificate ------------------------------------------------------------------------------
# Self-signed, subject = the manifest Publisher, code signing usage; made once per identity and kept
# with the build output (never in the repository). The console trusts it through the .cer that
# deploy-xbox.sh installs with the package.
CERTS="$BUILD/certs"
KEY="$CERTS/$IDENTITY.key"
CRT="$CERTS/$IDENTITY.pem"
mkdir -p "$CERTS"
chmod 700 "$CERTS"
if [[ ! -f "$KEY" || ! -f "$CRT" ]] || ! openssl x509 -in "$CRT" -noout -checkend 86400 >/dev/null; then
  step "Creating the test certificate for $PUBLISHER"
  # Publisher is an RFC 4514 name such as "CN=FerroUI Xbox Sample"; openssl's -subj wants /CN=...
  SUBJ="/$(python3 -I -c 'import sys; print("/".join(reversed([p.strip() for p in sys.argv[1].split(",")])))' "$PUBLISHER")"
  (umask 077; openssl req -x509 -newkey rsa:3072 -sha256 -nodes -days 365 \
    -keyout "$KEY" -out "$CRT" -subj "$SUBJ" \
    -addext "keyUsage=critical,digitalSignature" \
    -addext "extendedKeyUsage=codeSigning" \
    -addext "basicConstraints=critical,CA:FALSE" 2>/dev/null)
fi
SUBJECT="$(openssl x509 -in "$CRT" -noout -subject -nameopt RFC2253)"
[[ "${SUBJECT#subject=}" == "$PUBLISHER" ]] || fail "certificate subject ${SUBJECT#subject=} is not the Publisher $PUBLISHER"

# --- Pack and sign ---------------------------------------------------------------------------------
step "Packing and signing"
MSIX="$OUT/${IDENTITY}_${VERSION}_x64.msix"
UNSIGNED="$PKG/unsigned.msix"
rm -f -- "$UNSIGNED"
"$MAKEMSIX" pack -d "$LAYOUT" -p "$UNSIGNED"
"$OSSLSIGNCODE" sign -certs "$CRT" -key "$KEY" -in "$UNSIGNED" -out "$MSIX"
rm -f -- "$UNSIGNED"
openssl x509 -in "$CRT" -outform DER -out "$OUT/$IDENTITY.cer"
"$OSSLSIGNCODE" verify -CAfile "$CRT" -in "$MSIX" >/dev/null || fail "the signature of $MSIX does not verify"

step "Done"
ls -l "$OUT"
echo "$OUT"
