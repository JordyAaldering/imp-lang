#!/usr/bin/env bash
# Usage: scripts/memory-asan.sh [-p <package>]... [<test filter>]...
# Runs the tests under AddressSanitizer: the stdlib and examples (part `native`), `imp_lang`
# (part `jit`) and `imp`, with its debug checks on and off (parts `imp-on` and `imp-off`).
# Without `-p`, all packages; a test runs if it matches any of the filters. Needs the `nightly`
# toolchain and `llvm-symbolizer` (on the `PATH`, or in `ASAN_SYMBOLIZER_PATH`). Build output and
# logs are below `target/memory/`.
source "$(dirname "$0")/lib.sh"

memory_native_packages
all=("${native[@]}" imp_lang imp)

memory_args "$@"
memory_check_packages "${all[@]}"
selected() { [[ " ${packages[*]} " == *" $1 "* ]]; }

# `rustup run` fails on a missing toolchain, where `cargo +<toolchain>` would download it.
version=$(rustup run nightly rustc -vV 2>/dev/null) ||
    die "no nightly toolchain (rustup toolchain install nightly)"
host=$(sed -n 's/^host: //p' <<<"$version")
symbolizer="${ASAN_SYMBOLIZER_PATH:-$(command -v llvm-symbolizer || true)}"
[[ -f "$symbolizer" && -x "$symbolizer" ]] ||
    die "no llvm-symbolizer (put it on the PATH or set ASAN_SYMBOLIZER_PATH)"
# Tests run in their package's directory, so a relative path would not be found. `-s` keeps the
# name of a symlink.
symbolizer=$(realpath -s "$symbolizer")

# Parts are run at once; `parts` names the runs of Cargo, each with its own logs and results.
native_args=()
for p in "${native[@]}"; do
    if selected "$p"; then native_args+=(-p "$p"); fi
done
parts=() count=0
if ((${#native_args[@]})); then parts+=(native); count=$((count + 1)); fi
if selected imp_lang; then parts+=(jit); count=$((count + 1)); fi
if selected imp; then parts+=(imp-on imp-off); count=$((count + 1)); fi
jobs=$(($(nproc) / count))
((jobs)) || jobs=1

export ASAN_SYMBOLIZER_PATH="$symbolizer"
export CARGO_BUILD_JOBS="$jobs" IMP_MEMORY_JOBS="$jobs" IMP_MEMORY_TOOL=asan
# Would take precedence over `RUSTFLAGS`.
unset CARGO_ENCODED_RUSTFLAGS
memory_reset_logs "${parts[@]}"

# cargo_test <part> <target dir> <rustflags> <asan options> <debug assertions> <cargo args>...
# Builds and runs the tests of one part. Leaves a file `failed` in its logs if Cargo fails.
cargo_test() {
    local log="$MEMORY_LOGS/$1"
    CARGO_TARGET_DIR="target/memory/asan-$2" RUSTFLAGS="$3" ASAN_OPTIONS="$4" \
        CARGO_PROFILE_DEV_DEBUG_ASSERTIONS="$5" IMP_MEMORY_LOGS="$log" \
        cargo +nightly test --locked --no-fail-fast --tests --target "$host" \
        --config "target.$host.runner=[\"$ROOT/scripts/memory-runner.sh\"]" \
        "${@:6}" -- "${filters[@]}" >"$log/cargo.log" 2>&1 || touch "$log/failed"
}

sanitize="-Zsanitizer=address"
abort="abort_on_error=1"
# Background jobs ignore an interrupt, so stop the whole process group.
trap 'trap - INT TERM; kill 0' INT TERM
rustup run nightly rustc --version
for part in "${parts[@]}"; do
    case "$part" in
        native) cargo_test native native "$sanitize --cfg imp_asan" "$abort:detect_leaks=1" \
            false "${native_args[@]}" & ;;
        jit) cargo_test jit jit "$sanitize --cfg imp_asan -Clink-arg=-rdynamic" \
            "$abort:allocator_may_return_null=1:detect_leaks=0" true -p imp_lang & ;;
        imp-on)
            # One after the other, as they share a target directory.
            for mode in on:true off:false; do
                cargo_test "imp-${mode%:*}" imp "$sanitize" "$abort:detect_leaks=1" \
                    "${mode#*:}" -p imp --features imp/serde
            done & ;;
    esac
done
wait

# The lines of a failed test's log that say what went wrong.
excerpt() {
    # A panic's message is on the lines after `panicked at`.
    awk '/panicked at/ { after = 4 }
        after-- > 0 || /ERROR:|^(READ|WRITE) of|^ *#[0-4] / ||
        /leak of|created by|freed by|allocated by/ {
            print
            found = 1
        }
        END { exit !found }' "$1" || tail -n 10 "$1"
}

memory_summary excerpt "${parts[@]}"
# A test that reads or writes outside an array on purpose exists only if the code is checked, so
# without filters it must have run.
self_check() {
    grep -qE "^(pass|fail) [^ ]+ ([^ ]+::)?$2( |$)" "$MEMORY_LOGS/$1/results" || {
        echo "$1: the self-check $2 did not run"
        rc=1
    }
}
if ((${#filters[@]} == 0)); then
    if selected imp_lang; then self_check jit asan_reports_an_invalid_read; fi
    if selected stdlib; then self_check native asan_reports_an_invalid_write; fi
fi

exit $rc
