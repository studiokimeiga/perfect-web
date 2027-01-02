#!/usr/bin/env bash
# Run from any directory with Lean 4.22.0 on PATH.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp ShortCircuit.lean cases.tsv "$tmp/"
cd "$tmp"
lean --version
lean --version | grep -F 'version 4.22.0,' >/dev/null
lean -DwarningAsError=true -o ShortCircuit.olean ShortCircuit.lean
cat > Audit.lean <<'LEAN'
import ShortCircuit
example (ρ : Pleris.Env) (e : Pleris.Expr) :
    Pleris.run ρ (Pleris.lower e) = Pleris.eval ρ e := Pleris.preserves ρ e
example (ρ : Pleris.Env) (e : Pleris.Expr) :
    Pleris.executed ρ (Pleris.lower e) = Pleris.visits ρ e := Pleris.preservesVisits ρ e
#print axioms Pleris.preserves
#print axioms Pleris.preservesVisits
LEAN
LEAN_PATH=. lean -DwarningAsError=true Audit.lean | tee axioms.txt
grep -Fxq "'Pleris.preserves' does not depend on any axioms" axioms.txt
grep -Fxq "'Pleris.preservesVisits' does not depend on any axioms" axioms.txt
lean --run ShortCircuit.lean > generated.tsv
diff -u cases.tsv generated.tsv
