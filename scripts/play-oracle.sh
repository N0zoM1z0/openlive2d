#!/usr/bin/env bash
# Play scripts with the reference's runtime classes and keep the parameters of
# every frame in re-cache/oracle/play, where the player's tests look for them.
#
#   CUBISM_DIR=/path/to/install scripts/play-oracle.sh
#
# Needs re-cache/ from scripts/re-dump.sh, a JDK for javac, and python3. Runs
# the install's own Java, without any window.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${CUBISM_DIR:?set CUBISM_DIR to the Cubism 5.3 folder}"
app="$CUBISM_DIR/app"
out=re-cache/oracle
mkdir -p "$out/classes"
[ -f "$out/core.jar" ] || cp "$app/lib/Live2DCubismCore.jar" "$out/core.jar"
# Only the runtime classes, so that Java does not open the large jar.
[ -f "$out/framework.jar" ] || python3 -I - re-cache/Live2D_Cubism.jar "$out/framework.jar" <<'P'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as a, zipfile.ZipFile(sys.argv[2], "w") as b:
    for name in a.namelist():
        if name.startswith("com/live2d/sdk/cubism/a/"):
            b.writestr(name, a.read(name))
P
if [ oracle/PlayOracle.java -nt "$out/classes/PlayOracle.class" ]; then
    javac --release 17 -Xlint:-unchecked -cp "$out/core.jar" -d "$out/classes" oracle/PlayOracle.java
fi
python3 -I tools/re/play_scripts.py
w() { wslpath -w "$1"; }
"$app/jre/bin/java.exe" -Xmx256m -XX:+UseSerialGC -Djava.awt.headless=true \
    "-Djava.library.path=$(w "$app/dll64")" \
    -cp "$(w "$out/core.jar");$(w "$out/framework.jar");$(w "$out/classes")" PlayOracle \
    "$(w re-cache)" "$(w "$out/play")" | tr -d '\r'
