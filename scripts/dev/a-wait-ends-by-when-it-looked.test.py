#!/usr/bin/env python3
"""The gate refuses each spelling of "now against the deadline" it exists
for, passes a wait that judges by when its look began, and does not call
a tree clean when it read no source of one of the languages."""

import os
import re
import subprocess
import sys
import tempfile

GATE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "a-wait-ends-by-when-it-looked.py")

FILES = {
    "Rust": "crates/x/src/lib.rs",
    "Kotlin": "android-runner/sdk/src/main/kotlin/App.kt",
    "TypeScript": "npm/smix-rn/src/App.ts",
    "Swift": "swift-bridge/Sources/SmixSDK/App.swift",
}

CASES = [
    ("Rust", "checks the clock after the look", "if std::time::Instant::now() >= deadline { return false; }\n", True),
    ("Rust", "checks the clock before the look", "while Instant::now() < deadline { look(); }\n", True),
    ("Rust", "the deadline on the left", "if deadline <= Instant::now() { break; }\n", True),
    ("Rust", "a named deadline", "if Instant::now() >= settle_deadline { break; }\n", True),
    ("Rust", "judges by when the look began", "let look = deadline.look();\nif deadline.passed_by(look) { break; }\n", False),
    ("Rust", "a began taken before the look", "let began = Instant::now();\nif began >= deadline { break; }\n", False),
    ("Rust", "only in a comment", "// once Instant::now() >= deadline the old code gave up\n", False),
    ("Rust", "a tail expression that opens with a dereference", "fn over(deadline: &Instant) -> bool {\n    *deadline <= Instant::now()\n}\n", True),
    ("Rust", "reads a deadline through a dereference on the right",
     "fn over(deadline: &Instant) -> bool {\n    Instant::now() >= * deadline\n}\n", True),
    ("Rust", "ignores the rest of the outer block comment",
     "/* outer /* inner */ Instant::now() >= deadline */\n", False),
    ("Rust", "an unmatched quote inside a comment cannot hide later comment boundaries",
     '/* " */ /* Instant::now() >= deadline */ let marker = "text";\n', False),
    ("Rust", "a string with a block comment opener",
     'let marker = "/*";\n* deadline <= Instant::now()\n', True),
    ("Rust", "code after a block comment on its line", "/* why */ if Instant::now() >= deadline { return false; }\n", True),
    ("Rust", "only in a block comment", "/* once\n * Instant::now() >= deadline\n */\n", False),
    ("Kotlin", "asks after the look", "while (true) {\n    look()\n    if (deadline.hasPassedNow()) break\n}\n", True),
    ("Kotlin", "binds the answer after the look",
     "while (true) {\n    look()\n    val last = deadline.hasPassedNow()\n    if (last) break\n}\n", True),
    ("Kotlin", "asks as the loop's condition", "while (deadline.hasNotPassedNow()) {\n    look()\n}\n", True),
    ("Kotlin", "binds the answer before the look",
     "while (true) {\n    val last = deadline.hasPassedNow()\n    look()\n    if (last) break\n}\n", False),
    ("Kotlin", "only in a doc comment", "/**\n * once deadline.hasPassedNow() it gave up\n */\n", False),
    ("TypeScript", "asks after the look", "while (true) {\n  await look()\n  if (Date.now() >= deadline) break\n}\n", True),
    ("TypeScript", "asks across lines after the look",
     "while (true) {\n  await look()\n  if (Date.now()\n      >= deadline) break\n}\n", True),
    ("TypeScript", "asks across a comment after the look",
     "while (true) {\n  await look()\n  if (deadline /* reason */ <=\n      Date.now()) break\n}\n", True),
    ("TypeScript", "a look in the first binding comes before the comparison",
     "while (true) {\n  const last = (await look(), Date.now() >= deadline)\n}\n", True),
    ("TypeScript", "binds the answer on the first statement across lines",
     "while (true) {\n  const last =\n    Date.now()\n      >= deadline\n  await look()\n}\n", False),
    ("TypeScript", "binds a typed boolean on the first statement",
     "while (true) {\n  const last: boolean = Date.now() >= deadline\n  await look()\n}\n", False),
    ("TypeScript", "binds a typed boolean after the look",
     "while (true) {\n  await look()\n  const last: boolean = Date.now() >= deadline\n}\n", True),
    ("TypeScript", "reads a late check after a regex containing a comment opener",
     "while (true) {\n  const marker = /[/*]/\n  await look()\n  if (Date.now() >= deadline) break\n}\n", True),
    ("TypeScript", "reads a late check after a regex in a return expression",
     "function pattern() { return /[/*]/ }\n"
     "while (true) {\n  await look()\n  if (Date.now() >= deadline) break\n}\n", True),
    ("TypeScript", "reads a late check after a regex in an open expression",
     "const patterns = [/[/*]/]\n"
     "while (true) {\n  await look()\n  if (Date.now() >= deadline) break\n}\n", True),
    ("TypeScript", "ignores a clock comparison inside a regex after an escaped slash",
     r"const marker = /\/Date.now() >= deadline/" + "\n", False),
    ("TypeScript", "reads a late check after division and a line comment",
     "while (true) {\n  const ratio = (elapsed / count) // ms / look\n"
     "  await look()\n  if (Date.now() >= deadline) break\n}\n", True),
    ("TypeScript", "does not mask a late check between division operators",
     "while (true) {\n  await look()\n  if (elapsed / Date.now() >= deadline / rate) break\n}\n", True),
    ("TypeScript", "asks in the catch",
     "while (true) {\n  try {\n    return await look()\n  } catch (e) {\n    if (!absent || Date.now() >= deadline) throw e\n  }\n}\n", True),
    ("TypeScript", "binds the answer before the look",
     "while (true) {\n  const last = !(Date.now() < deadline) // why\n  await look()\n  if (last) break\n}\n", False),
    ("Swift", "marks a look after it", "while true {\n    look()\n    if budget.spent(by: budget.look()) { break }\n}\n", True),
    ("Swift", "binds the mark after the look",
     "while true {\n    look()\n    let began = budget.look()\n    if budget.spent(by: began) { break }\n}\n", True),
    ("Swift", "compares the clock", "while Date() < deadline {\n    look()\n}\n", True),
    ("Swift", "marks the look before it",
     "while true {\n    let began = budget.look()\n    look()\n    if budget.spent(by: began) { break }\n}\n", False),
]


def run_on(sources: dict[str, str]) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as tmp:
        for rel, body in sources.items():
            path = os.path.join(tmp, rel)
            os.makedirs(os.path.dirname(path))
            with open(path, "w") as fh:
                fh.write(body)
        r = subprocess.run([sys.executable, GATE], env={**os.environ, "SMIX_GATE_ROOT": tmp},
                           capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr


failures = []
passed = 0


def expect(name: str, ok: bool, said: str) -> None:
    global passed
    if ok:
        passed += 1
        print(f"  {name}")
    else:
        failures.append(f"{name}\n{said}")


for language, name, body, must_refuse in CASES:
    code, said = run_on({**dict.fromkeys(FILES.values(), "\n"), FILES[language]: body})
    if must_refuse:
        ok = code == 1 and f"- {FILES[language]}:" in said and "read nothing" not in said
    else:
        ok = code == 0 and "1 Rust, 1 Kotlin, 1 TypeScript, 1 Swift files" in said
    expect(f"{language}: {name} → {'refused' if must_refuse else 'allowed'}", ok, said)

for language, rel in FILES.items():
    code, said = run_on({other: "\n" for other in FILES.values() if other != rel})
    expect(f"a tree with no {language} source → refused (reading air)",
           code == 1 and re.findall(r"no (\w+) source under", said) == [language], said)

if failures:
    print("a-wait-ends-by-when-it-looked.test: FAIL")
    for f in failures:
        print(f"  - {f}")
    sys.exit(1)
print(f"a-wait-ends-by-when-it-looked.test: {passed} cases pass")
