#!/usr/bin/env bash
# web/build.sh FOLDER: put what every page needs, player.wasm, mascot.js and theatre.js (scenes), into FOLDER
set -euo pipefail
to=$(realpath "${1:?folder}"); cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
rustup target list --installed | grep -q $target || { echo "first: rustup target add $target" >&2; exit 1; }
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-1} nice -n 19 cargo build --profile web --target $target -p l2d-web
cp target/$target/web/l2d_web.wasm "$to/player.wasm"
cp web/mascot.js web/theatre.js "$to/"
ls -la "$to/player.wasm" "$to/mascot.js" "$to/theatre.js"
