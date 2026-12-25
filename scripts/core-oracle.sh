#!/usr/bin/env bash
# Evaluate models with the reference's Cubism Core and keep the results in
# re-cache/oracle/out, where the evaluator's tests look for them.
#
#   CUBISM_DIR=/path/to/install scripts/core-oracle.sh [POSES] [FILE.moc3 ...]
#
# Needs a JDK for javac and runs the install's own Java, without any window.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${CUBISM_DIR:?set CUBISM_DIR to the Cubism 5.3 folder}"
poses=${1:-24}
shift || true
app="$CUBISM_DIR/app"
out=re-cache/oracle
jar=$out/core.jar
mkdir -p "$out/out" "$out/classes"
[ -f "$jar" ] || cp "$app/lib/Live2DCubismCore.jar" "$jar"
if [ oracle/CoreOracle.java -nt "$out/classes/CoreOracle.class" ]; then
    javac --release 17 -cp "$jar" -d "$out/classes" oracle/CoreOracle.java
fi
if [ $# -eq 0 ]; then
    mapfile -t files < <(find re-cache/samples -name '*.moc3' | sort)
else
    files=("$@")
fi
for f in "${files[@]}"; do
    name=$(basename "$f" .moc3)
    printf '%s: ' "$name"
    "$app/jre/bin/java.exe" -Xmx256m -XX:+UseSerialGC -Djava.awt.headless=true \
        "-Djava.library.path=$(wslpath -w "$app/dll64")" \
        -cp "$(wslpath -w "$jar");$(wslpath -w "$out/classes")" CoreOracle \
        "$(wslpath -w "$out/out")\\$name.bin" "$(wslpath -w "$f")" "$poses" | tr -d '\r'
done
