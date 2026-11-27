#!/bin/sh
# Joins the parts of the large test files into large/ (which git ignores).
# GitHub refuses files over 100 MB, so large files are stored in parts.
set -eu
cd "$(dirname "$0")"
mkdir -p large
for first in *.part1; do
    [ -e "$first" ] || continue
    name="${first%.part1}"
    if [ -e "large/$name" ]; then
        echo "large/$name exists"
        continue
    fi
    cat "$name".part[0-9]* > "large/$name.tmp"
    mv "large/$name.tmp" "large/$name"
    echo "joined large/$name"
done
sha256sum -c SHA256SUMS
