#!/usr/bin/env python3
"""Cut the cloud and precipitation test files (SPEC-0304), as `make.py` cuts the others.

Needs `pip install eccodes`. Run: python3 make_sky.py.
"""

from make import COAST, HERE, cut, ecmwf, gfs, write


def main():
    atmos = "atmos/gfs.t00z.pgrb2.0p25.f024"
    write("sky-gfs", [cut(gfs(atmos, key), COAST) for key in (
        ":TCDC:entire atmosphere:24 hour fcst", ":PRATE:surface:24 hour fcst",
        ":APCP:surface:0-1 day acc")])
    # Means over an interval and a layer of cloud, none of which is read.
    not_read = [cut(gfs(atmos, key), COAST) for key in (
        ":TCDC:entire atmosphere:18-24 hour ave", ":PRATE:surface:18-24 hour ave",
        ":LCDC:low cloud layer:24 hour fcst")]
    (HERE / "sky-not-read.grib2").write_bytes(b"".join(not_read))
    write("sky-ecmwf", [cut(ecmwf("oper", p), COAST) for p in ("tcc", "tprate")])
    # AIFS gives the cloud in percent and rain only as a total.
    import make
    make.ECMWF = make.ECMWF.replace("/ifs/", "/aifs-single/")
    write("sky-aifs", [cut(ecmwf("oper", p), COAST) for p in ("tcc", "tp")])


if __name__ == "__main__":
    main()
