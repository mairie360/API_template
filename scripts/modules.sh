# shellcheck shell=bash

# Module passes of the ZAP scan (security_test.sh) and the k6 load test (performance_test.sh),
# sourced by both scripts and by scripts/test-modules.sh (MAIR-1406). The template runs the whole
# API in one pass, named `server`. An API that splits its passes per module (Mairie360_API) lists
# its modules in tests/modules.json and reads them here with `jq -r 'keys_unsorted[]'`; the
# selection below stays the same.

# Prints every module, one per line.
all_modules() {
    echo server
}

# Prints the modules a run must test, one per line. TEST_MODULES (set by the CI matrix, one module
# per job) wins; otherwise the script's own variable given as $1 (SECURITY_MODULES or PERF_MODULES,
# kept for local use); otherwise every module. Names are separated by commas or spaces and `all`
# means every module. An unknown name fails (non-zero, message on stderr) instead of running nothing.
select_modules() {
    local requested="${TEST_MODULES:-${1:-}}"
    local known
    known="$(all_modules)" || return 1
    requested="${requested//,/ }"
    local name selected="" every=""
    for name in $requested; do
        # Keep reading: a misspelled name next to `all` must still fail.
        if [ "$name" = "all" ]; then
            every=1
            continue
        fi
        if ! grep -qxF -- "$name" <<< "$known"; then
            echo "Unknown module '$name' (known: $(paste -sd ' ' <<< "$known"))" >&2
            return 1
        fi
        grep -qxF -- "$name" <<< "$selected" || selected="$selected$name"$'\n'
    done
    if [ -n "$every" ] || [ -z "$selected" ]; then
        printf '%s\n' "$known"
    else
        printf '%s' "$selected"
    fi
}
