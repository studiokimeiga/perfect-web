#!/usr/bin/env bash
# Run from any directory with Lean 4.22.0 on PATH.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp Labels.lean cases.tsv "$tmp/"
cd "$tmp"
lean --version
lean --version | grep -F 'version 4.22.0,' >/dev/null
lean -DwarningAsError=true -o Labels.olean Labels.lean
# The statement is written out again here, so a weaker one does not pass
# under the same name.
cat > Audit.lean <<'LEAN'
import Labels
open Pleris.Labels
example {R : Type} [BEq R] [LawfulBEq R] (blocked : R → Bool) (n : Nat)
    (inputs : List (Nat × List R)) (p : Stmt)
    (h : accepts blocked n inputs p = true) (σ τ : Nat → Int)
    (agree : ∀ x, (∀ l, (x, l) ∈ inputs → open_ blocked l = true) → σ x = τ x)
    (r q : Ran) (d : exec p σ = some r) (e : exec p τ = some q) : r.out = q.out :=
  accepted blocked n inputs p h σ τ agree r q d e
#print axioms Pleris.Labels.accepted
LEAN
LEAN_PATH=. lean -DwarningAsError=true Audit.lean | tee axioms.txt
grep -Fxq "'Pleris.Labels.accepted' does not depend on any axioms" axioms.txt
lean --run Labels.lean > generated.tsv
diff -u cases.tsv generated.tsv
echo "cases.tsv is what the model writes: $(grep -c '^checked' cases.tsv) rows of verdicts, $(grep -c '^run' cases.tsv) of runs"
