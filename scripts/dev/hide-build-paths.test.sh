#!/usr/bin/env bash
# Does scripts/sdk/hide-build-paths.sh map a build path away, and keep the
# flags that were already set?
#
# Builds a two-crate project of its own, in a directory with a space in its
# name, once per place cargo reads rustflags from. The library must hold
# neither the directory nor lack what the flag already set turns on.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=../sdk/hide-build-paths.sh
. "$ROOT/scripts/sdk/hide-build-paths.sh"

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP:?}"' EXIT
HOUSE="$TMP/a person"
# a dependency outside the workspace: rustc is given its absolute path, as
# it is for a registry crate
mkdir -p "$HOUSE/app/src" "$HOUSE/dep/src"
printf '[package]\nname = "dep"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n' > "$HOUSE/dep/Cargo.toml"
printf '[lints.rust]\nunexpected_cfgs = "allow"\n' >> "$HOUSE/dep/Cargo.toml"
cat > "$HOUSE/dep/src/lib.rs" <<'RS'
#[no_mangle]
pub fn where_it_was_built() -> &'static str { concat!("built at ", file!()) }
#[cfg(mine)]
#[no_mangle]
pub fn the_flag_was_kept() -> &'static str { "the flag was kept" }
RS
printf '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n[dependencies]\ndep = { path = "../dep" }\n' > "$HOUSE/app/Cargo.toml"
printf 'pub use dep::*;\n' > "$HOUSE/app/src/lib.rs"

TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
UPPER="$(printf '%s' "$TRIPLE" | tr 'a-z-' 'A-Z_')"
export CARGO_TARGET_DIR="$TMP/target"
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTFLAGS "CARGO_TARGET_${UPPER}_RUSTFLAGS"
cd "$HOUSE/app"
failed=0

# built <label> [hide]: builds, and prints the library's path
built() {
  rm -rf "${CARGO_TARGET_DIR:?}"
  if [[ "${2:-}" == hide ]]; then
    hide_build_paths "$HOUSE" "$TRIPLE" || return 1
  else
    HIDE_BUILD_PATHS=()
  fi
  cargo build -q --offline ${HIDE_BUILD_PATHS[@]+"${HIDE_BUILD_PATHS[@]}"} --target "$TRIPLE" || return 1
  LIB="$(find "$CARGO_TARGET_DIR/$TRIPLE" -name 'libdep-*.rlib' | head -1)"
  [[ -s "$LIB" ]] || { echo "  FAIL $1: built no library"; return 1; }
}

holds() { LC_ALL=C grep -aqF "$1" "$LIB"; }

check() { # label, in a subshell with its own environment
  if ! built "$1" hide; then echo "  FAIL $1: did not build"; return 1; fi
  if holds "a person/dep"; then echo "  FAIL $1: the library holds the build path"; return 1; fi
  holds "built at /smix/dep/src/lib.rs" || { echo "  FAIL $1: the mapped path is not there"; return 1; }
  holds "the flag was kept" || { echo "  FAIL $1: the flag already set was lost"; return 1; }
  echo "  ok   $1"
}

built "without hiding" || failed=1
if holds "a person/dep/src/lib.rs"; then
  echo "  ok   without hiding, the library holds the build path"
else
  echo "  FAIL without hiding, the library holds no build path: this project shows nothing"; failed=1
fi

( export RUSTFLAGS="--cfg  mine"; check "RUSTFLAGS" ) || failed=1
( export CARGO_ENCODED_RUSTFLAGS="--cfg"$'\x1f'"mine"; check "CARGO_ENCODED_RUSTFLAGS" ) || failed=1
( export "CARGO_TARGET_${UPPER}_RUSTFLAGS=--cfg mine"; check "a target's variable" ) || failed=1

mkdir .cargo
printf '[target.%s]\nrustflags = ["--cfg", "mine"]\n' "$TRIPLE" > .cargo/config.toml
( check "a target's entry in the config" ) || failed=1

printf '[build]\nrustflags = ["--cfg", "mine"]\n' > .cargo/config.toml
if said="$(hide_build_paths "$HOUSE" "$TRIPLE" 2>&1)"; then
  echo "  FAIL build.rustflags: accepted, and cargo would drop them"; failed=1
elif [[ "$said" != *"build.rustflags"*"mine"* ]]; then
  echo "  FAIL build.rustflags: refused without naming them: $said"; failed=1
else
  echo "  ok   build.rustflags are refused by name"
fi

if (( failed )); then echo "=== hide-build-paths.test: FAIL ==="; exit 1; fi
echo "=== hide-build-paths.test: PASS ==="
