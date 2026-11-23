import sys
from pathlib import Path

# make the shared host library importable
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "flipper_apps" / "common"))
