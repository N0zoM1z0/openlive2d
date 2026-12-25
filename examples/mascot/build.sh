#!/usr/bin/env bash
# Build the example from its picture: a project, motions and the files players
# load, in OUT (default: ./mascot).
#
#   examples/mascot/build.sh [OUT]
#
# L2D names the tool. With the networks of the reference (L2D_NETWORKS) they
# turn the face; without them it is turned like a ball.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-mascot}
l2d=$(command -v "${L2D:-$here/../../target/release/l2d}")
l2d=$(realpath "$l2d")
networks=${L2D_NETWORKS:-$HOME/.config/l2d/networks}
mkdir -p "$out"
[ -d "$networks" ] && export L2D_NETWORKS=$(realpath "$networks")
cd "$out"
run() { "$l2d" "$@" > last.json || { cat last.json; exit 1; }; }
face=2-face-plain.json
ls "${L2D_NETWORKS:-/nowhere}"/*.onnx > /dev/null 2>&1 && face=2-face.json
run import "$here/mascot.svg" mascot.cmo3 --replace
for step in 1-deformers.json $face 3-rig.json 4-physics.json; do
    run edit mascot.cmo3 mascot.cmo3 "$here/$step" --replace
done
rm -rf runtime
run export mascot.cmo3 runtime --name mascot
run new mascot.can3 "$here/motions.json" --replace
run export mascot.can3 runtime/motions
run edit runtime/mascot.model3.json runtime/mascot.model3.json "$here/runtime.json" --replace
rm last.json
echo "$PWD/runtime/mascot.model3.json"
