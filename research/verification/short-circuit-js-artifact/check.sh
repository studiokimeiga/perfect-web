#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
here="$root/research/verification/short-circuit-js-artifact"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lean --version | grep -F 'version 4.22.0,'
cp "$root/research/verification/short-circuit/ShortCircuit.lean" \
    "$root/research/verification/short-circuit-ssa/Certificate.lean" \
    "$root/research/verification/short-circuit-execution/RawExecution.lean" \
    "$root/research/verification/short-circuit-register/RegisterExecution.lean" \
    "$here/JsArtifact.lean" "$tmp/"
export LEAN_PATH="$tmp"
cd "$tmp"
for module in ShortCircuit Certificate RawExecution RegisterExecution JsArtifact; do
    lean -DwarningAsError=true -DmaxRecDepth=100000 -o "$module.olean" "$module.lean"
done
cat > Audit.lean <<'LEAN'
import JsArtifact
open Pleris Pleris.Certificate Pleris.Certificate.JsArtifact
example (component text : Bytes) (p : Params) (code : Code) (e : Expr) (ρ : Env)
    (h : matchesArtifact component text p code = true) (hv : validate p e code = true) :
    decodedExecution component text ρ = some ((eval ρ e).map Raw.Concrete.bool) :=
  artifactSound component text p e code ρ h hv
#print axioms Pleris.Certificate.JsArtifact.matched
#print axioms Pleris.Certificate.JsArtifact.artifactSound
LEAN
audit() {
    local name="$1" log="$2"
    if ! grep -Fxq "'$name' does not depend on any axioms" "$log"; then
        if ! grep -Fxq "'$name' depends on axioms: [propext, Quot.sound]" "$log"; then
            grep -Fxq "'$name' depends on axioms: [propext]" "$log"
        fi
    fi
}
lean -DwarningAsError=true Audit.lean | tee axioms.txt
for theorem in matched artifactSound; do
    audit "Pleris.Certificate.JsArtifact.$theorem" axioms.txt
done
if [ "${1:-}" = proof ]; then exit 0; fi
export PLERIS_SSA_ACTUAL="$tmp/Actual.lean"
export PLERIS_JS_ARTIFACTS="$tmp/js"
cd "$root"
cargo test --locked -p pw-core --test formal_short_circuit_ssa -- --exact export_actual_certificates --nocapture
python3 "$here/artifact_check.py" baseline "$root" "$tmp" "$PLERIS_SSA_ACTUAL" "$PLERIS_JS_ARTIFACTS"
cd "$tmp"
lean -DwarningAsError=true Instances.lean | tee instances.txt
for name in $(seq 0 41 | sed 's/^/Case/') Order Renamed; do
    audit "actual_${name}_jsSound" instances.txt
done
test "$(grep -c "^'actual_.*_jsSound' " instances.txt)" = 44
test "$(grep -c '^theorem reject_' Instances.lean)" = 8
echo "44 exact JS modules decoded and certified; 8 corrupted module controls rejected"
if ! lean -DwarningAsError=true Oracle.lean > oracle.tsv; then
    cat oracle.tsv >&2
    exit 1
fi
node "$here/run.mjs" "$PLERIS_JS_ARTIFACTS" "$tmp/oracle.tsv" "$tmp/manifest.json"
python3 "$here/artifact_check.py" fault "$root" "$tmp" "$PLERIS_SSA_ACTUAL" "$PLERIS_JS_ARTIFACTS"
