#!/bin/sh
# The phone's fonts made again (make.py), in a virtual environment with
# fontTools and skia-pathops of its own, made for the run and removed after it. FROM names
# a directory with the releases already fetched.
# Usage: crates/render/fonts/make.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
venv=$(mktemp -d)
trap 'rm -rf "$venv"' EXIT
python3 -m venv "$venv"
"$venv/bin/pip" install -q fonttools==4.68.0 skia-pathops==0.9.2
if [ -n "${FROM:-}" ]; then
    "$venv/bin/python" -I "$here/make.py" --from "$FROM"
else
    "$venv/bin/python" -I "$here/make.py"
fi
