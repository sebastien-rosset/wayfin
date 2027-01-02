#!/bin/sh
# Stands in for chart-compiler while it unpacks a set and says nothing (SPEC-0269):
# `compile --report <zip> <data>`.
: > "$4/unpacking"
exec sleep 60
