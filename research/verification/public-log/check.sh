#!/usr/bin/env bash
# Run from any directory with Lean 4.22.0 available.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp PublicLog.lean cases.tsv "$tmp/"
cd "$tmp"
lean --version
lean --version | grep -F 'version 4.22.0,' >/dev/null
lean -DwarningAsError=true -o PublicLog.olean PublicLog.lean
cat > Audit.lean <<'LEAN'
import PublicLog
example (p s₁ s₂ : Bool) (e : PublicLog.Expr)
    (h : PublicLog.isPublic e = true) :
    PublicLog.eval p s₁ e = PublicLog.eval p s₂ e :=
  PublicLog.publicValue p s₁ s₂ e h
example (p s₁ s₂ : Bool) (c : PublicLog.Cmd)
    (h : PublicLog.safe true c = true) :
    PublicLog.observe p s₁ c = PublicLog.observe p s₂ c :=
  PublicLog.noninterference p s₁ s₂ c h
#print axioms PublicLog.publicValue
#print axioms PublicLog.quiet
#print axioms PublicLog.noninterference
LEAN
LEAN_PATH=. lean -DwarningAsError=true Audit.lean | tee axioms.txt
for theorem in publicValue quiet noninterference; do
    grep -Fxq "'PublicLog.$theorem' does not depend on any axioms" axioms.txt
done
lean --run PublicLog.lean > generated.tsv
diff -u cases.tsv generated.tsv
echo "Verified the theorem interfaces, axiom audit and 119-case fixture"
