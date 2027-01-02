#!/usr/bin/env python3
"""Cut the cloud layer, visibility and precipitation type test files (SPEC-0355), as `make.py`
cuts the others.

Needs `pip install eccodes`. Run: python3 make_layers.py.
"""

import make

make.RUN = "20270101"
make.GFS = make.GFS.replace("20261229", make.RUN)
make.ECMWF = make.ECMWF.replace("20261229", make.RUN)


def main():
    atmos = "atmos/gfs.t00z.pgrb2.0p25.f024"
    write, cut, gfs, ecmwf = make.write, make.cut, make.gfs, make.ecmwf
    write("layers-gfs", [cut(gfs(atmos, f":{name}:24 hour fcst"), make.COAST) for name in (
        "LCDC:low cloud layer", "MCDC:middle cloud layer", "HCDC:high cloud layer",
        "VIS:surface", "CRAIN:surface", "CFRZR:surface", "CICEP:surface", "CSNOW:surface")])
    write("layers-ecmwf", [cut(ecmwf("oper", p), make.COAST)
                           for p in ("lcc", "mcc", "hcc", "ptype")])
    # AIFS gives the layers in percent, and no type.
    make.ECMWF = make.ECMWF.replace("/ifs/", "/aifs-single/")
    write("layers-aifs", [cut(make.ecmwf("oper", p), make.COAST) for p in ("lcc", "mcc", "hcc")])


if __name__ == "__main__":
    main()
