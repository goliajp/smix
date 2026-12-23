# shellcheck shell=bash
# Keep this machine's directories out of the native libraries we ship.
#
# rustc writes the absolute path of every dependency's source file into the
# library, for panic locations: ~/.cargo and ~/.rustup, so the name of the
# person who built it. Sourced by the scripts that build a shipped library:
#
#   . "$ROOT/scripts/sdk/hide-build-paths.sh"
#   hide_build_paths "$ROOT" <rust target>...
#   cargo build ${HIDE_BUILD_PATHS[@]+"${HIDE_BUILD_PATHS[@]}"} --target ...
#
# A panic then says /cargo/registry/src/<index>/tokio-1.53.0/src/..., and
# /rustc/<commit>/library/... for the standard library, as it does on a
# machine without the rust-src component.
#
# Only Rust sources are covered: nothing in smix-ffi's graph compiles C.
# scripts/dev/no-shipped-library-names-a-home.py reads the built libraries.

# Where several prefixes match rustc takes the last, so the narrower come later.
_hide_build_paths_flags() {
  local root="$1" sysroot commit cargo_home rustup_home pair from real
  sysroot="$(rustc --print sysroot)" || return 1
  commit="$(rustc -vV | sed -n 's/^commit-hash: //p')" || return 1
  [[ -n "$commit" && "$commit" != unknown ]] \
    || { echo "hide-build-paths: rustc -vV names no commit" >&2; return 1; }
  cargo_home="${CARGO_HOME:-$HOME/.cargo}"
  rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
  for pair in \
    "$root=/smix" \
    "$cargo_home=/cargo" \
    "$rustup_home=/rustup" \
    "$sysroot=/rust" \
    "$sysroot/lib/rustlib/src/rust=/rustc/$commit"; do
    from="${pair%=*}"
    printf '%s\n' "--remap-path-prefix=$pair"
    # a home reached through a symlink can be written either way
    if [[ -d "$from" ]]; then
      real="$(cd "$from" && pwd -P)"
      [[ "$real" == "$from" ]] \
        || printf '%s\n' "--remap-path-prefix=$real=${pair##*=}"
    fi
  done
}

# Adds the flags where cargo will read them, whatever flags are already set.
# cargo takes rustflags from one source only: CARGO_ENCODED_RUSTFLAGS, else
# RUSTFLAGS, else every target.* entry together, else build.rustflags.
hide_build_paths() {
  local root="$1" flags flag target list="" sep=$'\x1f' said word
  shift
  flags="$(_hide_build_paths_flags "$root")" || return 1
  HIDE_BUILD_PATHS=()

  if [[ -n "${CARGO_ENCODED_RUSTFLAGS+set}" || -n "${RUSTFLAGS+set}" ]]; then
    if [[ -n "${CARGO_ENCODED_RUSTFLAGS+set}" ]]; then
      list="$CARGO_ENCODED_RUSTFLAGS"
    else
      # cargo splits RUSTFLAGS on spaces and knows no quoting
      while IFS= read -r word; do
        [[ -z "$word" ]] || list="${list:+$list$sep}$word"
      done < <(printf '%s\n' "$RUSTFLAGS" | tr ' ' '\n')
    fi
    while IFS= read -r flag; do
      list="${list:+$list$sep}$flag"
    done <<<"$flags"
    export CARGO_ENCODED_RUSTFLAGS="$list"
    return 0
  fi

  # Reading a config value is behind cargo's unstable gate, on stable too.
  if said="$(RUSTC_BOOTSTRAP=1 cargo -Zunstable-options config get build.rustflags 2>&1)"; then
    echo "hide-build-paths: $said — a target's own flags would hide it from cargo;" \
      "set it as target.<triple>.rustflags or in RUSTFLAGS" >&2
    return 1
  elif [[ "$said" != *"is not set"* ]]; then
    echo "hide-build-paths: cannot read cargo's build.rustflags: $said" >&2
    return 1
  fi

  while IFS= read -r flag; do
    flag="${flag//\\/\\\\}"
    list="${list:+$list, }\"${flag//\"/\\\"}\""
  done <<<"$flags"
  for target in "$@"; do
    HIDE_BUILD_PATHS+=(--config "target.$target.rustflags=[$list]")
  done
}
