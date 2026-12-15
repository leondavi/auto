#!/usr/bin/env python3
"""Run one module's tests, or every module's.

    python3 tools/test_module.py toolkit/<module>.py   # tests/test_<module>.py
    python3 tools/test_module.py --all                 # every test
"""
import os, sys, unittest
sys.path.insert(0, os.getcwd())
args = sys.argv[1:]
if args == ["--all"]:
    pattern = "test_*.py"
elif len(args) == 1 and args[0].endswith(".py"):
    pattern = "test_" + os.path.basename(args[0])
    if not os.path.isfile(os.path.join("tests", pattern)):
        print(f"no tests/{pattern}"); sys.exit(2)
else:
    print(__doc__.strip()); sys.exit(2)
suite = unittest.defaultTestLoader.discover("tests", pattern=pattern, top_level_dir=".")
ok = unittest.TextTestRunner(verbosity=1).run(suite).wasSuccessful()
sys.exit(0 if ok else 1)
