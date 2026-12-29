#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
here="$root/research/verification/short-circuit-execution"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lean --version | grep -F 'version 4.22.0,'
cp "$root/research/verification/short-circuit/ShortCircuit.lean" \
    "$root/research/verification/short-circuit-ssa/Certificate.lean" \
    "$here/RawExecution.lean" "$here/Trace.lean" "$tmp/"
export LEAN_PATH="$tmp"
cd "$tmp"
for module in ShortCircuit Certificate RawExecution; do
    lean -DwarningAsError=true -o "$module.olean" "$module.lean"
done
cat > Audit.lean <<'LEAN'
import RawExecution
open Pleris Pleris.Certificate Pleris.Certificate.Raw
example (p : Params) (ρ : Env) (c : Code) (e : Expr) (h : validate p e c = true) :
    execute p ρ c = (eval ρ e).map Concrete.bool := admittedExecution p e c ρ h
#print axioms Pleris.Certificate.Raw.realizeFlag
#print axioms Pleris.Certificate.Raw.realizeX
#print axioms Pleris.Certificate.Raw.realizeY
#print axioms Pleris.Certificate.Raw.readCommutes
#print axioms Pleris.Certificate.Raw.readIntCommutes
#print axioms Pleris.Certificate.Raw.readBoolCommutes
#print axioms Pleris.Certificate.Raw.readIntNone
#print axioms Pleris.Certificate.Raw.binaryCommutes
#print axioms Pleris.Certificate.Raw.branchCommutes
#print axioms Pleris.Certificate.Raw.addRealize
#print axioms Pleris.Certificate.Raw.gtRealize
#print axioms Pleris.Certificate.Raw.normalizationSound
#print axioms Pleris.Certificate.Raw.projectSound
#print axioms Pleris.Certificate.Raw.admittedExecution
LEAN
lean -DwarningAsError=true Audit.lean | tee axioms.txt
lean -DwarningAsError=true Trace.lean
echo "8 concrete short-circuit result/trace control examples checked"
for theorem in normalizationSound projectSound admittedExecution; do
    if ! grep -Fxq "'Pleris.Certificate.Raw.$theorem' does not depend on any axioms" axioms.txt; then
        grep -Fxq "'Pleris.Certificate.Raw.$theorem' depends on axioms: [propext, Quot.sound]" axioms.txt
    fi
done
if [ "${1:-}" = proof ]; then exit 0; fi
export PLERIS_SSA_ACTUAL="$tmp/Actual.lean"
cd "$root"
cargo test --locked -p pw-core --test formal_short_circuit_ssa export_actual_certificates -- --nocapture
python3 "$here/instantiate.py" "$tmp/Actual.lean" "$tmp/Instances.lean"
cd "$tmp"
lean -DwarningAsError=true Instances.lean | tee instances.txt
# Require every named instance, with no dependency outside the exact audited
# Lean logical-axiom allowlist. Never admit sorryAx, a custom axiom or choice.
for name in $(seq 0 41 | sed 's/^/Case/') Order Renamed; do
    if ! grep -Fxq "'actual_${name}_execution' does not depend on any axioms" instances.txt; then
        grep -Fxq "'actual_${name}_execution' depends on axioms: [propext, Quot.sound]" instances.txt
    fi
done
test "$(grep -c "^'actual_.*_execution' " instances.txt)" = 44
echo "44 actual compiler outputs have universal projected-SSA execution theorems"
