#!/usr/bin/env python3
"""The private-symbol check can go red: on words anywhere, on real binaries on a Mac."""

import importlib.util
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK = os.path.join(HERE, "no-private-symbol-is-linked.py")
spec = importlib.util.spec_from_file_location("check", CHECK)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

ok = True


def case(name, got, want):
    global ok
    same = got == want
    ok &= same
    print(f"  {'ok  ' if same else 'FAIL'} {name}" + ("" if same else f": {got!r}, not {want!r}"))


NM = """                 _realpath$DARWIN_EXTSN
                 _OBJC_CLASS_$_NSString
                 _xpc_connection_resume
                 _xpc_connection_enable_sim2host_4sim
                 ___stack_chk_fail
                 _napi_throw
                 dyld_stub_binder
"""
names = check.undefined(NM)
case("a variant and a class are read by their own names", names,
     {"realpath", "NSString", "xpc_connection_resume", "xpc_connection_enable_sim2host_4sim",
      "__stack_chk_fail", "napi_throw"})
declared = {"realpath", "NSString", "xpc_connection_resume"}
case("one no header declares is named", check.private(names, declared),
     ["xpc_connection_enable_sim2host_4sim"])
case("one the headers declare is not",
     check.private(names, declared | {"xpc_connection_enable_sim2host_4sim"}), [])
case("the frameworks are read off otool", check.frameworks(
    "a:\n\t/System/Library/Frameworks/IOKit.framework/Versions/A/IOKit (x)\n"
    "\t/usr/lib/libSystem.B.dylib (x)\n"), ["System/Library/Frameworks/IOKit.framework"])

case("a comment declares nothing", check.words(
    b"/* fired by pid_suspend\n */ int getpid(void); // not csops\nint abort(void);"),
    {"int", "getpid", "void", "abort"})

# enough public calls that the count does not refuse the subject
PUBLIC = ["puts", "getpid", "getppid", "getuid", "geteuid", "getgid", "getegid", "abort", "rand",
          "random", "clock", "fork", "pause", "sync", "getpagesize", "getdtablesize", "getlogin",
          "tzset", "endpwent", "setpwent", "endgrent", "setgrent"]
SOURCE = ("#include <stdio.h>\n#include <stdlib.h>\n#include <unistd.h>\n#include <time.h>\n"
          "#include <pwd.h>\n#include <grp.h>\n#include <dlfcn.h>\n%s\n"
          "void *volatile kept[64];\nint main(void) { int i = 0;\n"
          + "".join(f"kept[i++] = (void *){n};\n" for n in PUBLIC) + "%s return 0; }\n")
PRIVATE = "xpc_connection_enable_sim2host_4sim"


def judged(folder, name, before, inside, archived=False):
    source, binary = os.path.join(folder, name + ".c"), os.path.join(folder, name)
    with open(source, "w") as f:
        f.write(SOURCE % (before, inside))
    subprocess.run(["xcrun", "clang", "-o", binary, source], check=True)
    if archived:
        subprocess.run(["xcrun", "clang", "-c", "-o", binary + ".o", source], check=True)
        binary += ".a"
        subprocess.run(["xcrun", "ar", "rcs", binary, binary[:-2] + ".o"], check=True)
    run = subprocess.run([sys.executable, CHECK, binary], capture_output=True, text=True)
    return run.returncode, run.stdout.count(f"links {PRIVATE},")


if sys.platform == "darwin":
    with tempfile.TemporaryDirectory() as folder:
        case("a binary that links one is refused by its name",
             judged(folder, "linked", f"void {PRIVATE}(void *);",
                    f"kept[i++] = (void *){PRIVATE};"), (1, 1))
        case("a static library that needs one is too",
             judged(folder, "archived", f"void {PRIVATE}(void *);",
                    f"kept[i++] = (void *){PRIVATE};", archived=True), (1, 1))
        case("a static library that defines the name itself is not",
             judged(folder, "defines", f"void {PRIVATE}(void *p) {{}}",
                    f"kept[i++] = (void *){PRIVATE};", archived=True), (0, 0))
        case("a binary that looks it up is not",
             judged(folder, "looked-up", "", f'kept[i++] = dlsym(RTLD_DEFAULT, "{PRIVATE}");'),
             (0, 0))
        empty = subprocess.run([sys.executable, CHECK], capture_output=True, text=True)
        case("no binary is no answer", empty.returncode, 2)
else:
    print("  the cases on real binaries need a Mac: not run here")
print("=== no-private-symbol-is-linked.test:", "PASS" if ok else "FAIL", "===")
sys.exit(0 if ok else 1)
