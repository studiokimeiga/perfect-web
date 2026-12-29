#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
here="$root/research/verification/short-circuit-register"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lean --version | grep -F 'version 4.22.0,'
cp "$root/research/verification/short-circuit/ShortCircuit.lean" \
    "$root/research/verification/short-circuit-ssa/Certificate.lean" \
    "$root/research/verification/short-circuit-execution/RawExecution.lean" \
    "$here/RegisterExecution.lean" "$here/Controls.lean" "$tmp/"
export LEAN_PATH="$tmp"
cd "$tmp"
for module in ShortCircuit Certificate RawExecution RegisterExecution; do
    lean -DwarningAsError=true -o "$module.olean" "$module.lean"
done
cat > Audit.lean <<'LEAN'
import RegisterExecution
open Pleris Pleris.Certificate
example (p : Params) (ρ : Env) (c : Code) (e : Expr) (h : validate p e c = true) :
    Register.execute p ρ c = (eval ρ e).map Raw.Concrete.bool :=
  Register.admittedRegisterExecution p e c ρ h
#print axioms Pleris.Certificate.Register.normalizeExtends
#print axioms Pleris.Certificate.Register.normalizationRegisterSound
#print axioms Pleris.Certificate.Register.projectRegisterSound
#print axioms Pleris.Certificate.Register.admittedRegisterExecution
#print axioms Pleris.Certificate.Register.admittedAgreesWithLinear
LEAN
lean -DwarningAsError=true Audit.lean | tee axioms.txt
audit() {
    local name="$1" log="$2"
    if ! grep -Fxq "'$name' does not depend on any axioms" "$log"; then
        if ! grep -Fxq "'$name' depends on axioms: [propext, Quot.sound]" "$log"; then
            grep -Fxq "'$name' depends on axioms: [propext]" "$log"
        fi
    fi
}
for theorem in normalizeExtends normalizationRegisterSound projectRegisterSound admittedRegisterExecution admittedAgreesWithLinear; do
    audit "Pleris.Certificate.Register.$theorem" axioms.txt
done
lean -DwarningAsError=true Controls.lean
echo "9 register semantics and admission controls checked"
if [ "${1:-}" = proof ]; then exit 0; fi
export PLERIS_SSA_ACTUAL="$tmp/Actual.lean"
cd "$root"
cargo test --locked -p pw-core --test formal_short_circuit_ssa export_actual_certificates -- --nocapture
python3 "$here/instantiate.py" "$tmp/Actual.lean" "$tmp/Instances.lean"
cd "$tmp"
lean -DwarningAsError=true Instances.lean | tee instances.txt
for name in $(seq 0 41 | sed 's/^/Case/') Order Renamed; do
    audit "actual_${name}_register" instances.txt
done
test "$(grep -c "^'actual_.*_register' " instances.txt)" = 44
echo "44 actual compiler outputs have universal register-SSA execution theorems"
