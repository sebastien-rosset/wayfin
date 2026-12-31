#!/bin/sh
# Stands in for chart-compiler in SPEC-0198's tests: `compile --report <folder> <data>`. The
# folder's name says what it does. It also answers the commands about permits of SPEC-0218.
case "$1" in
    add-raster)
        case "$(basename "$2")" in
            good) printf 'raster\t7\tSound\t25000\t47\t48\t-123\t-122\t9\t12\n' ;;
            notes) printf 'raster-file\tnot a chart\n' ;;
            no-store) printf 'store\tdamaged\n' ;;
            silent) ;;
            junk) printf 'what is this\n' ;;
            hangs) exec sleep 60 ;;
        esac
        exit
        ;;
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
    certificate)
        printf 'certificate\tCN=IHO\t2040\t1\t2\t0\ndone\n'
        exit
        ;;
    install-certificate)
        case "$(basename "$2")" in
            good) printf 'certificate\tCN=IHO\t2040\t1\t2\t0\ndone\n' ;;
            notes) printf 'certificate-file\tnot one\n' ;;
            no-store) printf 'store\tdamaged\n' ;;
            *) printf 'done\n' ;;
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
