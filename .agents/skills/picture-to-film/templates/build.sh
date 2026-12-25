#!/usr/bin/env bash
# From the plates in art/ to the rigged model: ./build.sh winter [--cut]
# Everything it makes is in the folder of the outfit. Without --cut the layers stay as they are.
set -euo pipefail
cd "$(dirname "$0")"
outfit=${1:-winter}
root=$(git rev-parse --show-toplevel)
export L2D=${L2D:-$root/target/release/l2d}
export L2D_NETWORKS=${L2D_NETWORKS:-$root/re-cache/ai} # turn_face needs them
export PYTHONPATH=$root/.agents/skills/picture-to-film/scripts PYTHONDONTWRITEBYTECODE=1
# numpy asks for large arrays again and again; keep them
export MALLOC_MMAP_THRESHOLD_=2000000000 MALLOC_TRIM_THRESHOLD_=4000000000
mkdir -p "$outfit/log"

if [[ "${2:-}" == --cut ]]; then nice python3 cut.py "$outfit"; fi
python3 rig.py "$outfit"
cd "$outfit"
"$L2D" import model.svg raw.cmo3 --replace > log/import.json
python3 -c "import json; print('import notes:', json.load(open('log/import.json'))['notes'])"
cp raw.cmo3 model.cmo3
edit() { "$L2D" edit model.cmo3 model.cmo3 "$1.json" --replace > "log/$1.json" || { cat "log/$1.json"; exit 1; }; }
for step in 1 2 3 4; do edit $step; done
# Pendulums are fitted to motions: those of fit.json, and what was exported from the film to fit/
if ! ls ../fit/*.motion3.json > /dev/null 2>&1; then
  sed "s|MODEL|model.cmo3|" ../fit.json > fit.json
  "$L2D" new fit.can3 fit.json --replace > log/fit.json
  "$L2D" export fit.can3 ../fit > log/fit-export.json
fi
python3 -c "
import glob, json
print(json.dumps([{'do': 'fit_physics', 'motions': sorted(glob.glob('../fit/*.motion3.json'))}]))" > 5.json
edit 5
rm -rf runtime
"$L2D" export model.cmo3 runtime --name "$outfit" > log/export.json
"$L2D" check model.cmo3 "runtime/$outfit.moc3" | grep -E '"ok"|problem'
"$L2D" report model.cmo3 | python3 -c "
import json, sys
for g in json.load(sys.stdin)['gaps']:
    print('gap', g['between'], 'shows', g['shows'], 'at', g['at'], g['width'], 'x', g['length'])"
