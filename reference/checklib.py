"""Runs the original's driver and the Rust port with the same command and compares.

Every check script in this folder uses it like this:

    check = Check.from_args(__doc__)
    check.same("name of the case", ["ops", "variables"], stdin=b"...")
    sys.exit(check.report())
"""
import argparse
import subprocess
import sys


class Check:
    def __init__(self, cpp, rust, options):
        self.cpp, self.rust, self.options = cpp, rust, options
        self.cases = 0
        self.failed = []

    @classmethod
    def from_args(cls, doc, extra=lambda parser: None):
        parser = argparse.ArgumentParser(description=doc, formatter_class=argparse.RawDescriptionHelpFormatter)
        parser.add_argument("--cpp", required=True, help="driver of the original engine")
        parser.add_argument("--rust", required=True, help="driver of the Rust port")
        parser.add_argument("--data", required=True, help="folder with the EasyRPG test games")
        parser.add_argument("--seed", type=int, default=1, help="for random cases")
        parser.add_argument("--rounds", type=int, default=0, help="number of random cases, 0: the default of the script")
        extra(parser)
        options = parser.parse_args()
        return cls(options.cpp, options.rust, options)

    def run(self, program, args, stdin=b"", timeout=60):
        done = subprocess.run([program, *map(str, args)], input=stdin, capture_output=True, timeout=timeout)
        return done.returncode, done.stdout, done.stderr

    def same(self, name, args, stdin=b"", timeout=60):
        """True when exit code and stdout are the same. Messages on stderr may differ."""
        a = self.run(self.cpp, args, stdin, timeout)
        b = self.run(self.rust, args, stdin, timeout)
        return self.record(name, a[:2], b[:2], a[2], b[2])

    def record(self, name, a, b, a_err=b"", b_err=b""):
        """Compares two results (exit code, output) that were produced elsewhere."""
        self.cases += 1
        if a == b:
            return True
        lines_a, lines_b = a[1].splitlines(), b[1].splitlines()
        where = next((i for i, (x, y) in enumerate(zip(lines_a, lines_b)) if x != y), min(len(lines_a), len(lines_b)))
        pick = lambda lines: lines[where][:300] if where < len(lines) else b"(end)"
        self.failed.append(name)
        if len(self.failed) <= 10:
            print(f"DIFFERENT {name}: exit {a[0]} / {b[0]}, {len(lines_a)} / {len(lines_b)} lines, first at line {where + 1}")
            print(f"  original: {pick(lines_a)!r} {a_err[-200:]!r}")
            print(f"  port:     {pick(lines_b)!r} {b_err[-200:]!r}")
        return False

    def report(self):
        """Exit code: 0 all the same, 1 differences, 2 nothing was compared."""
        print(f"{self.cases} cases, {len(self.failed)} different")
        if not self.cases:
            print("nothing was compared", file=sys.stderr)
            return 2
        return 1 if self.failed else 0
