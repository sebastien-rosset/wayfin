#!/bin/sh
# Stands in for chart-compiler in SPEC-0198's tests: `compile --report <folder> <data>`. The
# folder's name says what it does.
case "$(basename "$3")" in
    good)
        printf 'cell\tA\tadded\t0\t\t\t\n'
        printf 'cell\tB\trefused\t1\tChecksum\t\t\tno good\n'
        printf 'done\n'
        ;;
    dies)
        printf 'cell\tA\tadded\t0\t\t\t\n'
        printf 'cell\tB\tadd'
        kill -9 $$
        ;;
    silent) ;;
    junk) printf 'what is this\n' ;;
    lingers)
        printf 'what is this\n'
        exec sleep 60
        ;;
    long) head -c 2000000 /dev/zero | tr '\0' x ;;
    not-a-set) printf 'set\tno catalogue\n' ;;
    no-store) printf 'store\tdamaged\n' ;;
esac
