#!/usr/bin/env bash
# Build and stage the experimental greeter without touching system services.
set -euo pipefail

if [[ $# != 1 || $1 != /* || $1 == / ]]; then
    echo 'Usage: bash greeter/stage.sh /absolute/path/to/staging-directory' >&2
    exit 2
fi
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
stage=$1
binary="$stage/usr/libexec/axia/axia-greeter"
example="$stage/usr/share/doc/axia-greeter/greetd.example.toml"
readme="$stage/usr/share/doc/axia-greeter/README.md"
notebook="$stage/usr/share/doc/axia-greeter/TESTE-NOTEBOOK.md"
for target in "$binary" "$example" "$readme" "$notebook"; do
    [[ ! -e $target && ! -L $target ]] || { echo "Refusing to overwrite: $target" >&2; exit 1; }
done
profile=${AXIA_GREETER_PROFILE:-release}
case "$profile" in
    release) cargo_args=(--release);;
    debug) cargo_args=();;
    *) echo 'AXIA_GREETER_PROFILE must be release or debug.' >&2; exit 2;;
esac
target_dir=${CARGO_TARGET_DIR:-"$root/rust/target"}
[[ $target_dir == /* ]] || { echo 'CARGO_TARGET_DIR must be absolute.' >&2; exit 2; }
cd "$root"
cargo build --manifest-path rust/Cargo.toml --target-dir "$target_dir" --locked --offline -p axia-greeter "${cargo_args[@]}"
install -D -m 755 "$target_dir/$profile/axia-greeter" "$binary"
install -D -m 644 greeter/greetd.example.toml "$example"
install -D -m 644 greeter/README.md "$readme"
install -D -m 644 greeter/TESTE-NOTEBOOK.md "$notebook"
echo "Greeter staged in $stage; no login service was changed."
