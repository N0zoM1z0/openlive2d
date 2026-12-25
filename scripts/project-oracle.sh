#!/usr/bin/env bash
# Open a project file with the reference's own serializer and object model,
# let it set up and verify the model, write it again with its own writer, and
# say what it complains about and what it changes.
#
#   CUBISM_DIR=/path/to/install scripts/project-oracle.sh FILE.cmo3 [EDIT...]
#   CUBISM_DIR=/path/to/install scripts/project-oracle.sh FILE.can3
#   scripts/project-oracle.sh --compare A.xml B.xml
#
# An EDIT is one of the reference's own functions, called on the loaded model:
#   add_keys:OBJECT:PARAMETER:V/V    remove_keys:OBJECT:PARAMETER:V/V
#   reverse_keys:OBJECT:PARAMETER    remove_all_keys:OBJECT:PARAMETER
#   move_keys:OBJECT:FROM:TO         change_keys:OBJECT:PARAMETER:OLD/OLD:NEW/NEW
#   delete_parameter:PARAMETER
# They work on warps, parts and glues, not on meshes and rotation deformers.
#
# Environment: ORACLE_NAME, the output folder (default: that of the file); RECOVER=1
# lets the reference repair what it can, instead of stopping at its assertions.
#
# Results are in re-cache/tmp/oracle/out/NAME: input.xml (as stored), setup.xml
# (rewritten after the first setup), open.xml (after verify and the edits),
# saved.cmo3 and log.txt. Returns 0 if there was no complaint, 1 if there was
# one, 3 if the run came upon the reference's license code and was stopped.
#
# Needs re-cache/ from scripts/re-dump.sh, a JDK for javac, and python3. Runs
# the install's own Java, without any window; the user's profile is replaced by
# a folder in re-cache/tmp.
set -euo pipefail
cd "$(dirname "$0")/.."

compare() {
    nice -n 19 python3 -I - "$@" <<'P'
import sys, collections
import xml.etree.ElementTree as ET

HIDDEN = ('xs.n', 'xs.id', 'xs.idx')

def load(path):
    root = ET.parse(path).getroot()
    return root, {e.get('xs.id'): e for e in root.find('shared')}

def text(e):
    words = [f'{k}={v}' for k, v in e.attrib.items() if k not in HIDDEN]
    return ' '.join(words + [(e.text or '').strip()])[:60]

def label(e):
    """The id of an object, to say where a difference is."""
    skip = ('ACDrawableSource', 'ACParameterControllableSource', 'ACDeformerSource', 'CDrawableId', 'CDeformerId')
    for c in e.iter():
        if c.get('idstr'): return '@' + c.get('idstr')
        if c is not e and c.tag not in skip: return ''
    return ''

def key(entry, ids):
    e = next((c for c in entry if c.get('xs.n') == 'key'), entry)
    e = ids.get(e.get('xs.ref'), e)
    return e.tag + ' ' + text(e)

def compare(pa, pb):
    """Walk both object graphs side by side. Ids and the order of <shared> do not matter."""
    (ra, ia), (rb, ib) = load(pa), load(pb)
    found, pair, objects = collections.OrderedDict(), {}, 0
    def note(kind, where, detail):
        found.setdefault((kind, where), [0, detail])[0] += 1
    stack = [(ra.find('main')[0], rb.find('main')[0], 'main', '')]
    while stack:
        a, b, where, name = stack.pop()
        a, b = ia.get(a.get('xs.ref'), a), ib.get(b.get('xs.ref'), b)
        if a.tag != b.tag:
            note('type', where, f'{a.tag} {text(a)} -> {b.tag} {text(b)} {name}')
            continue
        if a.get('xs.id') or b.get('xs.id'):
            if id(a) in pair:
                if pair[id(a)] is not b: note('shared differently', where, f'{a.tag} {name}')
                continue
            pair[id(a)] = b
        objects += 1
        name = label(a) or name
        if a.tag.endswith('Guid') and a.get('uuid') != b.get('uuid'):
            # Edits give new objects random guids.
            note('other guid', a.tag, f"{a.get('uuid')} -> {b.get('uuid')} {name}")
            continue
        for k in sorted((a.attrib.keys() | b.attrib.keys()) - set(HIDDEN)):
            if a.get(k) != b.get(k): note('attribute', f'{a.tag}@{k}', f'{a.get(k)} -> {b.get(k)} {name}')
        ta, tb = (a.text or '').strip(), (b.text or '').strip()
        if ta != tb: note('value', where, f'{ta[:60]!r} -> {tb[:60]!r} {name}')
        ca, cb = list(a), list(b)
        if any(c.get('xs.n') for c in ca + cb):
            fa, fb = {c.get('xs.n'): c for c in ca}, {c.get('xs.n'): c for c in cb}
            for n in sorted(fa.keys() - fb.keys()): note('field dropped', f'{a.tag}.{n}', f'{fa[n].tag} {text(fa[n])} {name}')
            for n in sorted(fb.keys() - fa.keys()): note('field added', f'{a.tag}.{n}', f'{fb[n].tag} {text(fb[n])} {name}')
            both = [n for n in fa if n in fb]
            if both != [n for n in fb if n in fa]: note('field order', a.tag, name)
            stack += [(fa[n], fb[n], f'{a.tag}.{n}', name) for n in reversed(both)]
            continue
        if len(ca) != len(cb): note('length', where, f'{len(ca)} -> {len(cb)} {name}')
        if any(c.tag == 'entry' for c in ca + cb):
            # The order of a hash map changes from run to run.
            ka, kb = {key(c, ia): c for c in ca}, {key(c, ib): c for c in cb}
            for k in sorted(ka.keys() ^ kb.keys()): note('map key', where, f"{k}, only {'before' if k in ka else 'after'} {name}")
            both = [k for k in ka if k in kb]
            ca, cb = [ka[k] for k in both], [kb[k] for k in both]
        stack += [(x, y, where + '[]', name) for x, y in reversed(list(zip(ca, cb)))]
    for (kind, where), (n, detail) in found.items():
        print(f'  {n:6} {kind}: {where}: {detail[:160]}')
    print(f'  {len(found)} kinds of differences, {sum(n for n, _ in found.values())} in all; {objects} objects compared')

a, b = open(sys.argv[1], 'rb').read(), open(sys.argv[2], 'rb').read()
if a == b: print('  equal byte for byte')
else: compare(sys.argv[1], sys.argv[2])
P
}

if [ "${1:-}" = --compare ]; then
    compare "$2" "$3"
    exit
fi
: "${CUBISM_DIR:?set CUBISM_DIR to the Cubism 5.3 folder}"
file=${1:?name a project file}
shift
name=${ORACLE_NAME:-$(basename "${file%.*}")}
app="$CUBISM_DIR/app"
out=re-cache/tmp/oracle
home=re-cache/tmp/oracle-home
dir=$out/out/$name
rm -rf "$dir"
mkdir -p "$dir" "$out/classes" "$home"
w() { wslpath -w "$1"; }

# What the serializer and the model need. Not in the list: everything for the
# license, the network, devices and native windows.
jars=(kotlin-stdlib-1.7.21 kotlin-stdlib-common-1.7.21 kotlin-stdlib-jdk7-1.7.21 kotlin-stdlib-jdk8-1.7.21
    kotlin-reflect-1.7.21 jdom-1.1 log4j-api-2.17.1 log4j-iostreams-2.17.1 commons-lang3-3.13.0
    commons-collections4-4.4 commons-text-1.11.0 commons-beanutils-1.9.4 commons-logging-api
    jogl/jogl-all jogl/gluegen-rt)
build=re-cache/Live2D_Cubism.jar
run="$(w "$out/classes");$(w "$app/lib/Live2D_Cubism.jar")"
for j in "${jars[@]}"; do
    build="$build:$app/lib/$j.jar"
    run="$run;$(w "$app/lib/$j.jar")"
done
if [ oracle/ProjectOracle.java -nt "$out/classes/oracle/ProjectOracle.class" ]; then
    nice -n 19 javac --release 17 -nowarn -cp "$build" -d "$out/classes" oracle/ProjectOracle.java
fi

strict=(-ea:kotlin._Assertions -ea:com.live2d.util.s)
[ -z "${RECOVER:-}" ] || strict=()
h=$(w "$home")
log=org.apache.logging.log4j.simplelog
status=0
# -XX:-UsePerfData: no files in the system's temporary folder. The preferences
# factory does not exist, so that nothing can get at the registry.
APPDATA=$h LOCALAPPDATA=$h USERPROFILE=$h TMP=$h TEMP=$h WSLENV=APPDATA:LOCALAPPDATA:USERPROFILE:TMP:TEMP \
    "$app/jre/bin/java.exe" -Xmx768m -XX:+UseSerialGC -XX:-UsePerfData -Djava.awt.headless=true \
    ${strict[@]+"${strict[@]}"} "-Duser.home=$h" "-Djava.io.tmpdir=$h" -Djava.util.prefs.PreferencesFactory=none \
    -Duser.language=en -Djava.locale.providers=COMPAT,SPI \
    -D$log.level=INFO -D$log.logFile=system.out -D$log.showlogname=false -D$log.showShortLogname=false \
    -cp "$run" oracle.ProjectOracle "$(w "$dir")" "$(w "$file")" "$@" >"$dir/log.txt" 2>&1 || status=$?
sed -i 's/\r$//' "$dir/log.txt"

# Without the stack traces (they stay in log.txt) and what every file causes:
# missing colors, times, and a list view that does not know our stand-ins.
grep -vaE $'^(ERROR|oracle:) +(\t|    )at |^ERROR \tat |FlatLaFUtils|\\(OVER |IRes_Design|StatusLogger|NOT IMPLEMENTED : (Mesh|Rotation) ' \
    "$dir/log.txt" >"$dir/messages.txt" || true
cut -c1-300 "$dir/messages.txt"
if [ $status -eq 0 ] && grep -qaE '^(ERROR|WARN|FATAL)|NOT ACCEPTED' "$dir/messages.txt"; then status=1; fi
if [ -f "$dir/setup.xml" ]; then
    echo "input.xml -> setup.xml: reading, setup and writing"
    compare "$dir/input.xml" "$dir/setup.xml"
    echo "setup.xml -> open.xml: verify${*:+ and edits}"
    compare "$dir/setup.xml" "$dir/open.xml"
elif [ -f "$dir/open.xml" ]; then
    echo "input.xml -> open.xml: reading and writing"
    compare "$dir/input.xml" "$dir/open.xml"
fi
[ $status -ne 0 ] || echo "no complaints"
exit $status
