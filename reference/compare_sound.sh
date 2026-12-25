#!/bin/bash
# compare_sound.sh ORIGINAL PORT FOLDER [JOBS]
#
# Runs `ORIGINAL sound SCRIPT` and `PORT sound SCRIPT` for every FOLDER/*.txt, several at once
# (JOBS, the number of processors if not given), and compares what they print and their exit
# codes. Prints for each script that differs the first lines that differ, then how many were
# equal. Exit code 1 if anything differs; a program that fails counts as a difference. The
# lists are written by sound_cases.py.
#
# The port decodes OGG and MP3 with other rounding. With TOLERANCE=2 a list where everything but
# the samples is equal, and no sample is further away than that, is only counted as near. When
# many such sounds play at once, their sum can be up to 10 away.
#
# LINES_SHOWN (6) lines are shown for a script, TIME_LIMIT (300) seconds is the most that a
# program may take for one.

# One script, called by the run below
if [ "$1" = --one ]; then
	original=$2 port=$3 work=$4 script=$5
	base=$work/$(basename "$script" .txt)
	timeout "${TIME_LIMIT:-300}" "$original" sound "$script" >"$base.a" 2>/dev/null
	a=$?
	timeout "${TIME_LIMIT:-300}" "$port" sound "$script" >"$base.b" 2>"$base.err"
	b=$?
	if [ $a != 0 ] || [ $b != 0 ] || ! cmp -s "$base.a" "$base.b"; then
		if [ $a = 0 ] && [ $b = 0 ] && [ -n "$TOLERANCE" ]; then
			"$original" sound "$script" --out "$base.ra" >/dev/null 2>&1
			"$port" sound "$script" --out "$base.rb" >/dev/null 2>&1
			away=$(python3 -I "$(dirname "$0")/samples_away.py" "$base".{a,b,ra,rb})
			rm -f "$base.ra" "$base.rb"
			if [ "${away:-none}" != none ] && [ "$away" -le "$TOLERANCE" ]; then
				echo "$away" >"$base.near"
				rm -f "$base.a" "$base.b" "$base.err"
				exit 0
			fi
		fi
		{
			echo "DIFFERENT: $script (exit codes $a and $b)${away:+, samples $away away}"
			diff "$base.a" "$base.b" | grep '^[<>]' | head -n "${LINES_SHOWN:-6}" | cut -c1-200
			[ $b != 0 ] && tail -n 3 "$base.err"
		} >"$base.report"
	fi
	rm -f "$base.a" "$base.b" "$base.err"
	exit 0
fi

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
	echo "usage: compare_sound.sh ORIGINAL PORT FOLDER [JOBS]" >&2
	exit 2
fi
original=$1 port=$2 folder=$3 jobs=${4:-$(nproc)}
for program in "$original" "$port"; do
	if ! command -v "$program" >/dev/null; then
		echo "compare_sound.sh: cannot run $program" >&2
		exit 2
	fi
done

shopt -s nullglob
scripts=("$folder"/*.txt)
if [ ${#scripts[@]} = 0 ]; then
	echo "compare_sound.sh: no scripts in $folder" >&2
	exit 2
fi

work=$(mktemp -d) || exit 2
trap 'rm -rf "$work"' EXIT
printf '%s\0' "${scripts[@]}" |
	xargs -0 -n 1 -P "$jobs" bash "$0" --one "$original" "$port" "$work" || exit 2

different=("$work"/*.report)
[ ${#different[@]} != 0 ] && cat "${different[@]}"
near=("$work"/*.near)
echo "$((${#scripts[@]} - ${#different[@]} - ${#near[@]})) of ${#scripts[@]} equal${TOLERANCE:+, ${#near[@]} near}"
[ ${#different[@]} = 0 ]
