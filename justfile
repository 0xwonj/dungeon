# Justfile for Dungeon local development.
#
# Usage examples:
#   just build stub cli
#   just run-fast stub
#   just test stub cli
#   just lint stub cli

set shell := ["bash", "-c"]
set dotenv-load := true
set positional-arguments := true
set export := true

default_backend := env_var_or_default('ZK_BACKEND', 'stub')

@default:
    just --list

help:
    @echo "Dungeon development commands"
    @echo ""
    @echo "Backends:"
    @echo "  stub      Fast local proving placeholder"
    @echo "  risc0     RISC0 zkVM"
    @echo "  sp1       SP1 zkVM"
    @echo "  arkworks  Placeholder feature"
    @echo ""
    @echo "Common:"
    @echo "  just build stub cli"
    @echo "  just run-fast stub"
    @echo "  just test stub cli"
    @echo "  just lint stub cli"
    @echo "  just check"
    @echo ""
    @echo "Current default backend: {{default_backend}}"

info:
    @echo "Backend: {{default_backend}}"
    @echo "ZK_BACKEND=${ZK_BACKEND:-not set}"
    @echo "RISC0_SKIP_BUILD=${RISC0_SKIP_BUILD:-not set}"
    @echo "RISC0_DEV_MODE=${RISC0_DEV_MODE:-not set}"

build *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" build -p dungeon-client --no-default-features --features "$all_features"

alias b := build

build-release *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" build -p dungeon-client --release --no-default-features --features "$all_features"

build-package package backend=default_backend:
    @just _exec {{backend}} build -p {{package}} --no-default-features --features {{backend}}

run *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" run -p dungeon-client --no-default-features --features "$all_features"

alias r := run

run-fast *features:
    #!/usr/bin/env bash
    set -euo pipefail
    export ENABLE_ZK_PROVING=false
    export ENABLE_PERSISTENCE=false
    just run "$@"

run-release *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" run -p dungeon-client --release --no-default-features --features "$all_features"

test *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" test --workspace --no-default-features --features "$all_features"

alias t := test

test-package package backend=default_backend *args='':
    @just _exec {{backend}} test -p {{package}} --no-default-features --features {{backend}} {{args}}

test-lib *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" test --workspace --no-default-features --features "$all_features" --lib

test-verbose *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" test --workspace --no-default-features --features "$all_features" -- --nocapture

lint *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" clippy --workspace --all-targets --no-default-features --features "$all_features" -- -D warnings

alias l := lint

lint-fix *features:
    #!/usr/bin/env bash
    set -euo pipefail
    read -r backend all_features <<<"$(just _resolve_features "$@")"
    just _exec "$backend" clippy --workspace --all-targets --no-default-features --features "$all_features" --fix --allow-dirty --allow-staged

fmt:
    cargo fmt --all

alias f := fmt

fmt-check:
    cargo fmt --all --check

fmt-lint backend=default_backend: fmt (lint backend "cli")

alias fl := fmt-lint

check backend=default_backend: fmt-check (lint backend "cli") (test backend "cli")

alias c := check

check-all:
    @just _exec stub check --workspace --no-default-features --features cli,stub
    @just _exec risc0 check --workspace --no-default-features --features cli,risc0
    @just _exec sp1 check --workspace --no-default-features --features cli,sp1

lint-all: (lint "stub" "cli") (lint "risc0" "cli") (lint "sp1" "cli")

dev: fmt (lint "stub" "cli") (test "stub" "cli")

pre-commit: fmt (lint "stub" "cli") (test "stub" "cli")

ci: fmt-check check-all (test "stub" "cli")

doc backend=default_backend:
    @just _exec {{backend}} doc --workspace --no-default-features --features cli,{{backend}} --no-deps --open

doc-build backend=default_backend:
    @just _exec {{backend}} doc --workspace --no-default-features --features cli,{{backend}} --no-deps

bench backend=default_backend:
    @just _exec {{backend}} bench --workspace --no-default-features --features cli,{{backend}}

tree package='':
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "$1" ]; then
        cargo tree --workspace
    else
        cargo tree -p "$1"
    fi

update:
    cargo update

tail-logs session='':
    @cargo run -q -p xtask -- tail-logs {{session}}

clean-data *args='':
    @cargo run -q -p xtask -- clean {{args}}

clean-logs:
    @cargo run -q -p xtask -- clean --logs

read-state nonce format='summary':
    @cargo run -q -p xtask -- read-state {{nonce}} --format {{format}}

read-actions nonce='' *args='':
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "$1" ]; then
        cargo run -q -p xtask -- read-actions ${@:2}
    else
        cargo run -q -p xtask -- read-actions "$1" ${@:2}
    fi

clean:
    cargo clean

build-guest:
    cargo build -p zk

rebuild-guest:
    cargo clean -p zk
    cargo build -p zk

install-dev-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    tools=("cargo-watch" "cargo-outdated")
    for tool in "${tools[@]}"; do
        if ! command -v "$tool" > /dev/null 2>&1; then
            cargo install "$tool"
        fi
    done

bootstrap: install-dev-tools
    @echo "Development environment ready"

[private]
_resolve_features *features:
    #!/usr/bin/env bash
    set -euo pipefail

    backend=""
    frontend="cli"
    extra_features=""

    if [ $# -eq 0 ]; then
        backend="{{default_backend}}"
    fi

    for feat in "$@"; do
        case "$feat" in
            risc0|sp1|stub|arkworks)
                if [ -n "$backend" ] && [ "$backend" != "$feat" ]; then
                    echo "multiple-backends" >&2
                    exit 1
                fi
                backend="$feat"
                ;;
            cli)
                frontend="$feat"
                ;;
            gui)
                echo "gui frontend is not available in this workspace" >&2
                exit 1
                ;;
            *)
                if [ -z "$extra_features" ]; then
                    extra_features="$feat"
                else
                    extra_features="$feat,$extra_features"
                fi
                ;;
        esac
    done

    if [ -z "$backend" ]; then
        echo "backend required: choose stub, risc0, sp1, or arkworks" >&2
        exit 1
    fi

    all_features="$frontend,$backend"
    if [ -n "$extra_features" ]; then
        all_features="$extra_features,$all_features"
    fi

    echo "$backend $all_features"

[private]
_exec backend *args:
    #!/usr/bin/env bash
    set -euo pipefail

    backend_name="$1"
    shift

    case "$backend_name" in
        stub)
            echo "Using stub backend"
            ;;
        risc0)
            echo "Using RISC0 backend"
            ;;
        sp1)
            echo "Using SP1 backend (${SP1_PROOF_MODE:-compressed})"
            ;;
        arkworks)
            echo "Using arkworks backend"
            ;;
        *)
            echo "unknown backend: $backend_name" >&2
            exit 1
            ;;
    esac

    cargo "$@"
