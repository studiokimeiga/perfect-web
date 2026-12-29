"""Generate universal register-execution theorem instances from the Rust export.

Do not reconstruct any source or SSA from expected answers. Parse the exact
existing positive certificate line into the original three arguments.
"""
import re
import sys
from pathlib import Path


def balanced(text: str, opening: str, closing: str):
    if not text.startswith(opening):
        raise ValueError(f"expected {opening}: {text}")
    depth = 0
    for i, ch in enumerate(text):
        if ch == opening:
            depth += 1
        elif ch == closing:
            depth -= 1
            if depth == 0:
                return text[: i + 1], text[i + 1 :].strip()
    raise ValueError("unbalanced certificate")


actual = Path(sys.argv[1]).read_text().splitlines()
assert actual[0] == "import Certificate"
out = ["import RegisterExecution", "open Pleris Pleris.Certificate"]
names = set()
for line in actual[1:]:
    match = re.fullmatch(
        r"theorem (actual_\w+) : Pleris\.Certificate\.validate (.+) = true := by decide",
        line,
    )
    if not match:
        raise ValueError(f"unsupported certificate: {line}")
    name, args = match.groups()
    assert name not in names
    names.add(name)
    p, tail = balanced(args, "⟨", "⟩")
    e, tail = balanced(tail, "(", ")")
    c, tail = balanced(tail, "(", ")")
    assert not tail
    out.append(line)
    out.append(
        f"theorem {name}_register (ρ : Env) : "
        f"Register.execute {p} ρ {c} = (eval ρ {e}).map Raw.Concrete.bool := "
        f"Register.admittedRegisterExecution {p} {e} {c} ρ {name}"
    )
    out.append(f"#print axioms {name}_register")
assert names == {f"actual_Case{i}" for i in range(42)} | {"actual_Order", "actual_Renamed"}
Path(sys.argv[2]).write_text("\n".join(out) + "\n")
