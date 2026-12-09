"""Blender entry for a forge test: sets sys.path, then runs the test file."""

import os
import runpy
import sys

here = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [here, os.path.abspath(os.path.join(here, "..", ".."))]
runpy.run_path(sys.argv[sys.argv.index("--") + 1], run_name="__main__")
