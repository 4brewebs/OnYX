#!/bin/bash
set -e
R=/tmp/onyx-mock-before; W=$R/ws; rm -rf $R; mkdir -p $W $R/home/.onyx; cd $W
git init -q -b main; git config user.email m@example.com; git config user.name mock
cat > stats.py <<'PY'
def average(values):
    """Mean of values; None if empty."""
    return sum(values) / len(values)
PY
printf 'import unittest\nfrom stats import average\n\n\nclass TestAverage(unittest.TestCase):\n    def test_empty(self):\n        self.assertIsNone(average([]))\n' > test_stats.py
printf 'import os\nimport urllib.request\n\nfrom stats import average\n\nAPI_URL = "http://localhost:8000/stats"\n\n\ndef push(values):\n    payload = {"mean": average(values)}\n    return payload\n' > report.py
for f in utils config cli io_helpers conftest fmt version; do printf '"""%s"""\n' $f > $f.py; done
echo "# demo" > README.md; echo "[metadata]" > setup.cfg
printf '__pycache__/\n.onyx/\n' > .gitignore
git add -A; git commit -qm init
printf "[sandbox]\nmax_pids = 65536\n" > $R/home/.onyx/config.toml
