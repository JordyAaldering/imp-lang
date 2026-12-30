#!/usr/bin/env bash
# Usage: memory-runner.sh <test binary> [<argument>...]
# Cargo's test runner for the memory checking scripts: runs each test that the arguments select
# in its own process, several at a time, so that a failure has a log of its own and does not end
# the other tests. Not run by hand.
#
# Environment:
#   IMP_MEMORY_TOOL  the tool that checks the tests: `asan` or `valgrind`
#   IMP_MEMORY_LOGS  absolute path of the log directory, which gets one log per test and a line
#                    per test in `results`: `pass <binary> <test>` or `fail <binary> <test> <log>`
#   IMP_MEMORY_JOBS  number of tests to run at a time
#
# Does not source `lib.sh`, which changes directory: tests read files relative to their package.
set -euo pipefail

# `--one <binary> <test>` runs a single test; the runner calls itself this way.
if [[ "$1" == --one ]]; then
    binary="$2" test="$3"
    name="$(basename "$binary")"
    log="$IMP_MEMORY_LOGS/$name/${test//::/.}.log"
    # The command in front of the test binary.
    case "$IMP_MEMORY_TOOL" in
        asan) tool=() ;; # compiled into the binary
        # Only a definite leak fails: the test harness often causes a `possibly lost` report.
        # Short stacks, so that the start of a log reaches the allocation site of a report. Valgrind
        # reads the last of two equal options, so the user's `VALGRIND_OPTS` wins.
        valgrind)
            export VALGRIND_OPTS="--num-callers=6 ${VALGRIND_OPTS:-}"
            tool=(valgrind --quiet --error-exitcode=99
                --leak-check=full --errors-for-leak-kinds=definite --show-leak-kinds=definite) ;;
        *) echo "memory-runner.sh: unknown tool '$IMP_MEMORY_TOOL'" >&2; exit 1 ;;
    esac
    # Valgrind would write a `vgcore.<pid>` file into the package of a test that dies from a signal.
    ulimit -c 0
    status=0
    "${tool[@]}" "$binary" "$test" --exact >"$log" 2>&1 || status=$?
    if ((status == 0)); then
        if grep -q '1 passed' "$log"; then
            echo "pass $name $test" >>"$IMP_MEMORY_LOGS/results"
            exit 0
        fi
        # An ignored test succeeds without passing, and is not recorded. Any other test that
        # does so ended the process early, and fails.
        if grep -q '1 ignored' "$log"; then exit 0; fi
    fi
    # The test may have ended in the middle of a line.
    if [[ -n "$(tail -c 1 "$log")" ]]; then echo >>"$log"; fi
    echo "exit status $status" >>"$log"
    echo "fail $name $test $log" >>"$IMP_MEMORY_LOGS/results"
    exit 1
fi

binary="$1"
shift
name="$(basename "$binary")"
mkdir -p "$IMP_MEMORY_LOGS/$name"

log="$IMP_MEMORY_LOGS/$name/(listing).log"
if ! list=$("$binary" "$@" --list --format terse 2>"$log"); then
    echo "fail $name (listing) $log" >>"$IMP_MEMORY_LOGS/results"
    exit 1
fi
rm "$log"

sed -n 's/: test$//p' <<<"$list" |
    xargs -r -d '\n' -P "$IMP_MEMORY_JOBS" -I{} "$0" --one "$binary" {} || exit 1
