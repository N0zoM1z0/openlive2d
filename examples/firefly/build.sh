#!/usr/bin/env bash
# Build the example: pictures, three models and a scene, in OUT (default: ./firefly).
#
#   examples/firefly/build.sh [OUT] [VOICE.wav]
#
# L2D names the tool. With the networks of the reference (L2D_NETWORKS) they
# turn the face; without them it is turned like a ball.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-firefly}
voice=${2:+$(realpath "$2")}
l2d=$(realpath "$(command -v "${L2D:-$here/../../target/release/l2d}")")
networks=${L2D_NETWORKS:-$HOME/.config/l2d/networks}
mkdir -p "$out"
[ -d "$networks" ] && export L2D_NETWORKS=$(realpath "$networks")
cd "$out"
run() { "$l2d" "$@" > last.json || { cat last.json; exit 1; }; }
python3 "$here/draw.py" .
python3 "$here/rig.py" .
ls "${L2D_NETWORKS:-/nowhere}"/*.onnx > /dev/null 2>&1 || cp "$here/face-plain.json" fox-2.json
for name in night firefly; do
    run import $name.svg $name.cmo3 --replace
    run edit $name.cmo3 $name.cmo3 $name.json --replace
done
run import fox.svg fox.cmo3 --replace
for step in 1 2 3 4; do
    run edit fox.cmo3 fox.cmo3 fox-$step.json --replace
done
python3 "$here/scene.py" . ${voice:+"$voice"}
run new scene.can3 scene.json --replace
rm last.json
echo "$PWD/scene.can3"
