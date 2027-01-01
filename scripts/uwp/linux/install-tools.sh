#!/usr/bin/env bash
# Fetches the programs scripts/uwp/linux/build-xbox.sh needs besides Rust, pinned, into one folder:
# clang-cl, lld-link, llvm-lib and libclang (bindgen of the ANGLE binding), CMake and Ninja (the
# ProGPU native engine) and cargo-xwin. Nothing is installed in the system.
#
#   scripts/uwp/linux/install-tools.sh <folder>
#
# LLVM_ARCHIVE names an LLVM archive that is already downloaded. Needs curl, tar with zstd and uv.
set -euo pipefail

LLVM_VERSION=23.1.8
LLVM_SHA256=d14d3b1a4aa77813d489e79ea27c9dd8f9d560f6be416ece307dffaf8e3a4c0b
CMAKE_VERSION=4.3.0
NINJA_VERSION=1.13.0
CARGO_XWIN_VERSION=0.23.1

fail() { printf 'install-tools: %s\n' "$*" >&2; exit 1; }

[[ $# -eq 1 && -n "$1" ]] || fail "Usage: $0 <folder>"
mkdir -p "$1"
DIR="$(cd "$1" && pwd)"
STAMP="llvm $LLVM_VERSION, cmake $CMAKE_VERSION, ninja $NINJA_VERSION, cargo-xwin $CARGO_XWIN_VERSION"
if [[ "$(cat "$DIR/versions.txt" 2>/dev/null)" == "$STAMP" ]]; then
  exit 0
fi
for tool in curl tar zstd uv sha256sum; do
  command -v "$tool" >/dev/null || fail "$tool was not found"
done

# --- LLVM ------------------------------------------------------------------------------------------
# The official build, of which the programs by these names, libclang and clang's own headers are kept.
NAME="LLVM-$LLVM_VERSION-Linux-X64"
ARCHIVE="${LLVM_ARCHIVE:-}"
if [[ -z "$ARCHIVE" ]]; then
  ARCHIVE="$DIR/$NAME.tar.zst"
  trap 'rm -f -- "$DIR/$NAME.tar.zst"' EXIT
  echo "Downloading LLVM $LLVM_VERSION (1.1 GB)"
  curl -fsSL --retry 3 -o "$ARCHIVE" \
    "https://github.com/llvm/llvm-project/releases/download/llvmorg-$LLVM_VERSION/$NAME.tar.zst"
fi
echo "$LLVM_SHA256  $ARCHIVE" | sha256sum -c --quiet - || fail "$ARCHIVE has the wrong SHA-256"
MAJOR="${LLVM_VERSION%%.*}"
MEMBERS=("$NAME/lib/clang/$MAJOR/include" "$NAME/lib/libclang.so*")
for program in clang "clang-$MAJOR" clang-cl lld lld-link llvm-ar llvm-lib llvm-mt llvm-ranlib llvm-rc; do
  MEMBERS+=("$NAME/bin/$program")
done
rm -rf -- "${DIR:?}/llvm"
mkdir "$DIR/llvm"
# The archive is packed with a window of 1 GB, which zstd reads only when told to.
tar --use-compress-program='zstd --long=30' -xf "$ARCHIVE" -C "$DIR/llvm" --strip-components=1 \
  --wildcards "${MEMBERS[@]}"

# The CMake project of the ProGPU native engine stops when clang-cl names a compiler runtime library
# that does not exist, and this LLVM has none for Windows. The engine is built as static archives,
# which do not link it, and Rust's compiler_builtins has the helpers for the final link: an empty
# archive does.
RUNTIME="$("$DIR/llvm/bin/clang-cl" --target=x86_64-pc-windows-msvc \
  /clang:--print-libgcc-file-name /clang:--rtlib=compiler-rt)"
if [[ ! -f "$RUNTIME" ]]; then
  mkdir -p "$(dirname "$RUNTIME")"
  "$DIR/llvm/bin/llvm-ar" rcs "$RUNTIME"
fi

# --- CMake, Ninja and cargo-xwin -------------------------------------------------------------------
uv venv --quiet --clear "$DIR/python"
uv pip install --quiet --python "$DIR/python/bin/python" \
  "cmake==$CMAKE_VERSION" "ninja==$NINJA_VERSION" "cargo-xwin==$CARGO_XWIN_VERSION"
# A folder of its own for PATH, without the Python of the environment.
rm -rf -- "${DIR:?}/bin"
mkdir "$DIR/bin"
for program in cmake ninja cargo-xwin; do
  ln -s "../python/bin/$program" "$DIR/bin/$program"
done
for program in "$DIR"/llvm/bin/*; do
  ln -s "../llvm/bin/${program##*/}" "$DIR/bin/${program##*/}"
done
"$DIR/bin/cmake" --version >/dev/null && "$DIR/bin/ninja" --version >/dev/null \
  && "$DIR/bin/cargo-xwin" --version >/dev/null && "$DIR/bin/lld-link" --version >/dev/null
printf '%s\n' "$STAMP" > "$DIR/versions.txt"
echo "Installed in $DIR: $STAMP"
