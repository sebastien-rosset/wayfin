#!/bin/sh
# Stands in for chart-compiler in SPEC-0285's tests: `compile --report <zip> <data>`. It notes the
# file it was given in <data>/compiled, and refuses a cell whose name starts with USBAD.
name=$(basename "$3" .zip)
echo "$name" >> "$4/compiled"
case "$name" in
    USBAD*) printf 'cell\t%s\trefused\t0\tChecksum\t\t\tno good\n' "$name" ;;
    *) printf 'cell\t%s\tadded\t0\t\t\t\n' "$name" ;;
esac
printf 'done\n'
