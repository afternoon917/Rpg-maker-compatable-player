#!/bin/sh
# Runs a build of the driver for rust-anything without its messages on standard error.
# As in reference/check_*.py, these may differ; exit code, standard output and written
# files are compared.
build=$1
shift
exec "$build" "$@" 2>/dev/null
