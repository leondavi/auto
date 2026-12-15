# toolkit

Small helpers shared by the billing, scheduling and reporting services: money, business days,
pages, intervals, durations, slugs, statistics, versions, contacts and CSV lines. One module each,
under toolkit/, with its tests under tests/.

    python3 -m unittest discover -s tests -t .     # every test
    python3 tools/test_module.py toolkit/money.py  # one module's tests
