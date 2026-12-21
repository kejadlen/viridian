default: all

fmt:
    cargo fmt --all

check:
    cargo check --workspace

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

coverage:
    ./bin/coverage

mutants:
    #!/usr/bin/env bash
    set -uo pipefail
    cargo mutants --timeout-multiplier 3 -j4
    rc=$?
    # A timeout outranks a miss in the exit code, so 3 can hide missed mutants.
    if [ "$rc" -eq 3 ] && [ -s mutants.out/missed.txt ]; then
        exit 2
    fi
    # 0 = all caught, 3 = timeouts (infinite loops from mutants, still caught).
    if [ "$rc" -eq 0 ] || [ "$rc" -eq 3 ]; then
        exit 0
    fi
    exit "$rc"

obsidian-build:
    cd obsidian && npm ci && npm run build

# Links the plugin into a vault's plugins folder; enable it in Obsidian after.
obsidian-install vault="gardens/ai": obsidian-build
    #!/usr/bin/env bash
    set -euo pipefail
    plugins="{{vault}}/.obsidian/plugins"
    link="$plugins/viri"
    if [ -e "$link" ] && [ ! -L "$link" ]; then
        echo "error: $link exists and isn't a symlink; move it aside first" >&2
        exit 1
    fi
    mkdir -p "$plugins"
    ln -sfn "{{justfile_directory()}}/obsidian" "$link"
    echo "Linked $link; enable Viri under Settings → Community plugins."

all: fmt clippy test coverage
