#!/bin/sh
# Stands in for chart-compiler in SPEC-0198's tests: `compile --report <folder> <data>`. The
# folder's name says what it does. It also answers the commands about permits of SPEC-0218.
case "$1" in
    user-permit)
        printf 'user-permit\tABC\ndone\n'
        exit
        ;;
    permits)
        printf 'permit\tA\tPM\t2026\t1\t2\texpired\ndone\n'
        exit
        ;;
    add-permits)
        case "$(basename "$2")" in
            good) printf 'record\tA\t\nrecord\tB\tno good\ndone\n' ;;
            notes) printf 'permit-file\tno list\n' ;;
            unknown) printf 'credentials\tnone\n' ;;
            no-store) printf 'store\tdamaged\n' ;;
            *) printf 'record\tA\t\n' ;;
        esac
        exit
        ;;
esac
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
    slow)
        printf 'cell\tA\tadded\t0\t\t\t\n'
        exec sleep 60
        ;;
    hangs) exec sleep 60 ;;
    slow-three)
        printf 'cell\tA\tadded\t0\t\t\t\ncell\tA\tadded\t0\t\t\t\ncell\tA\tadded\t0\t\t\t\n'
        exec sleep 60
        ;;
    junk) printf 'what is this\n' ;;
    lingers)
        printf 'what is this\n'
        exec sleep 60
        ;;
    long) head -c 2000000 /dev/zero | tr '\0' x ;;
    not-a-set) printf 'set\tno catalogue\n' ;;
    no-store) printf 'store\tdamaged\n' ;;
esac
