#!/usr/bin/env bash
# Run from any directory. The default includes the actual production compiler.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
here="$root/research/verification/short-circuit-ssa"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lean --version
lean --version | grep -F 'version 4.22.0,' >/dev/null
cp "$root/research/verification/short-circuit/ShortCircuit.lean" "$here/Certificate.lean" "$tmp/"
export LEAN_PATH="$tmp"
cd "$tmp"
lean -DwarningAsError=true -o ShortCircuit.olean ShortCircuit.lean
lean -DwarningAsError=true -o Certificate.olean Certificate.lean
cat > Audit.lean <<'LEAN'
import Certificate
open Pleris Pleris.Certificate
example (p : Params) (e : Expr) (c : Code) (h : validate p e c = true) :
    project p c = some (lower e) := accepted p e c h
example (p : Params) (e : Expr) (c : Code) (h : validate p e c = true) (ρ : Env) :
    (project p c).map (run ρ) = some (eval ρ e) := resultSound p e c h ρ
example (p : Params) (e : Expr) (c : Code) (h : validate p e c = true) (ρ : Env) :
    (project p c).map (executed ρ) = some (visits ρ e) := visitsSound p e c h ρ
#print axioms Pleris.Certificate.accepted
#print axioms Pleris.Certificate.resultSound
#print axioms Pleris.Certificate.visitsSound
LEAN
lean -DwarningAsError=true Audit.lean | tee axioms.txt
for theorem in accepted resultSound visitsSound; do
    grep -Fxq "'Pleris.Certificate.$theorem' does not depend on any axioms" axioms.txt
done
if [ "$#" -gt 0 ] && [ "$1" = proof ]; then
    exit 0
fi
export PLERIS_SSA_ACTUAL="$tmp/Actual.lean"
export PLERIS_SSA_CORRUPTED="$tmp/Corrupted.lean"
cd "$root"
cargo test --locked -p pw-core --test formal_short_circuit_ssa -- --nocapture
cd "$tmp"
test "$(grep -c '^theorem actual_' Actual.lean)" = 44
test "$(grep -c '^theorem reject_' Corrupted.lean)" = 7
lean -DwarningAsError=true Actual.lean
lean -DwarningAsError=true Corrupted.lean
echo "Lean kernel: 44 actual checked HIR/SSA certificates accepted; 7 corrupted actual IR certificates rejected"
python3 "$here/compiler_fault.py" "$root" "$tmp"
