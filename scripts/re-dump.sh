#!/usr/bin/env bash
# Regenerate the program part of re-cache/ from the reference install: text
# resources and decompiled packages. docs/local-cache.md lists the rest of that
# folder. Nothing this script writes is ever committed.
#
#   CUBISM_DIR   reference install (default: D:\Installed Software\Live2D Cubism 5.3)
#   JOBS         decompiler processes at a time (default 2)
set -euo pipefail
cd "$(dirname "$0")/.."

CUBISM_DIR=${CUBISM_DIR:-"/mnt/d/Installed Software/Live2D Cubism 5.3"}
JOBS=${JOBS:-2}
LIB=$CUBISM_DIR/app/lib
CACHE=$PWD/re-cache
VF_VERSION=1.12.0
VF_URL=https://repo1.maven.org/maven2/org/vineflower/vineflower/$VF_VERSION/vineflower-$VF_VERSION.jar

[ -f "$LIB/Live2D_Cubism.jar" ] || { echo "no reference install at $CUBISM_DIR" >&2; exit 1; }
mkdir -p "$CACHE/tools" "$CACHE/jar-res"

if [ ! -f "$CACHE/tools/vineflower.jar" ]; then
  tmp=$CACHE/tools/vineflower.jar.part
  curl -fsSL --retry 3 --retry-all-errors -C - -o "$tmp" "$VF_URL"
  echo "$(curl -fsSL --retry 3 "$VF_URL.sha1")  $tmp" | sha1sum -c --quiet
  mv "$tmp" "$CACHE/tools/vineflower.jar"
fi

cp -u "$LIB/Live2D_Cubism.jar" "$CACHE/Live2D_Cubism.jar"
unzip -q -o "$CACHE/Live2D_Cubism.jar" 'res/i18n/*' 'res/values/*' '*.xml' '*.properties' '*.cx' \
  '*.fsh' '*.vsh' -d "$CACHE/jar-res"

# name <tab> regular expression over class names
groups() {
  cat <<'G'
src-model	com/live2d/(serialize|sdk|type|cubism/doc/(gameData|model/(deformer|interpolator|morphTarget|affecter|exporter|io|param|parts|drawable|texture|id|motionSync)))/.*
src-anim	com/live2d/(cubism/doc/(animation|webSocket)|cubism/doc/model/[^/]*$|cubism/doc/model/extension|cubism/process|graphics/psd|graphics/image)(/.*)?
src-viewer	com/live2d/cubism/doc/modeling/ui/viewerForOriginalWorkflow/.*
src-more	com/live2d/(util/(D|d/[^/]*)|cubism/view/(ay|az))
G
}

decompile() {
  mkdir -p "$CACHE/$1"
  nice -n 19 java -Xmx2500m -XX:+UseSerialGC -jar "$CACHE/tools/vineflower.jar" \
    --thread-count=2 --log-level=error "--included-classes=$2" \
    -e="$LIB/kotlin-stdlib-1.7.21.jar" -e="$LIB/Live2DCubismCore.jar" \
    "$CACHE/Live2D_Cubism.jar" "$CACHE/$1"
  # The decompiler copies all resources of the jar, 50 MB each time.
  find "$CACHE/$1" -type f ! -name '*.java' ! -name '*.kt' -delete
  find "$CACHE/$1" -type d -empty -delete
  echo "$1: $(find "$CACHE/$1" \( -name '*.java' -o -name '*.kt' \) | wc -l) files"
}
export -f decompile
export CACHE LIB
groups | tr '\t' '\n' | xargs -d '\n' -n 2 -P "$JOBS" bash -c 'decompile "$1" "$2"' _
