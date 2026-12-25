#!/usr/bin/env bash
# Let the reference's solver for animation targets bend arms of our own, and
# keep what comes out in re-cache/oracle/reach, where a test of l2d-project
# looks for it.
#
#   CUBISM_DIR=/path/to/install scripts/reach-oracle.sh
#
# Needs re-cache/ from scripts/re-dump.sh, a JDK for javac, and python3. Runs
# the install's own Java, without any window and with a folder of its own as
# the user's profile.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${CUBISM_DIR:?set CUBISM_DIR to the Cubism 5.3 folder}"
app="$CUBISM_DIR/app"
out=re-cache/oracle/reach
classes=re-cache/tmp/oracle/classes
home=re-cache/tmp/oracle-home
mkdir -p "$out" "$classes" "$home"
w() { wslpath -w "$1"; }

jars=(kotlin-stdlib-1.7.21 kotlin-stdlib-common-1.7.21 kotlin-stdlib-jdk7-1.7.21 kotlin-stdlib-jdk8-1.7.21
    kotlin-reflect-1.7.21 jdom-1.1 log4j-api-2.17.1 log4j-iostreams-2.17.1 commons-lang3-3.13.0
    jogl/jogl-all jogl/gluegen-rt)
build=re-cache/Live2D_Cubism.jar
run="$(w "$classes");$(w "$app/lib/Live2D_Cubism.jar")"
for j in "${jars[@]}"; do
    build="$build:$app/lib/$j.jar"
    run="$run;$(w "$app/lib/$j.jar")"
done
nice -n 19 javac --release 17 -nowarn -cp "$build" -d "$classes" oracle/ProjectOracle.java oracle/ReachOracle.java

# NAME WIDTH HEIGHT JOINTS (VALUE MIN MAX LENGTH TURN)... GOALS (PART X Y)...
python3 -I - >"$out/cases.txt" <<'P'
import random
r = random.Random(7)
def case(name, w, h, joints, goals):
    print(name, w, h, len(joints), *[f'{x:g}' for j in joints for x in j], len(goals), *[f'{x:g}' for g in goals for x in g])
arm = [(0, -30, 30, 300, 1), (5, 0, 60, 220, 1.5), (-1, -40, 40, 100, .8)]
case('near', 1024, 1024, arm, [(2, 700, 300)])
case('far', 1024, 1024, arm, [(2, 100, 400)])
case('there', 1024, 1024, arm, [(2, 512, 200)])
case('end', 2000, 1500, [(30, -30, 30, 500, 1), (60, 0, 60, 300, 1)], [(1, 900, 300)])
long = [(0, -60, 60, 400, 1), (0, -60, 60, 300, 1), (0, -60, 60, 300, 1), (0, -30, 30, 200, 1)]
case('two', 1500, 2000, long, [(1, 900, 1000), (3, 1100, 700)])
for i in range(200):
    n, w, h = r.randint(1, 5), r.choice([800, 1024, 2400]), r.choice([600, 1024, 3000])
    joints = []
    for _ in range(n):
        low, high = -r.choice([1, 10, 30, 90]), r.choice([1, 10, 30, 90])
        joints.append((round(r.uniform(low, high), 2), low, high, round(h * .7 / n * r.uniform(.5, 1.2), 1), round(r.uniform(-60, 60) / max(high, -low), 3)))
    goals = [(r.randrange(n), round(w * r.uniform(.1, .9)), round(h * r.uniform(.1, .9))) for _ in range(r.randint(1, 2))]
    case(f'r{i}', w, h, joints, goals)
P

h=$(w "$home")
APPDATA=$h LOCALAPPDATA=$h USERPROFILE=$h TMP=$h TEMP=$h WSLENV=APPDATA:LOCALAPPDATA:USERPROFILE:TMP:TEMP \
    "$app/jre/bin/java.exe" -Xmx400m -XX:+UseSerialGC -XX:-UsePerfData -Djava.awt.headless=true \
    "-Duser.home=$h" "-Djava.io.tmpdir=$h" -Djava.util.prefs.PreferencesFactory=none \
    -cp "$run" oracle.ReachOracle "$(w "$out/cases.txt")" | tr -d '\r' >"$out/want.txt"
echo "$(wc -l <"$out/want.txt") arms in $out"
