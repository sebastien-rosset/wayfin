Responses of NOAA CO-OPS (`api.tidesandcurrents.noaa.gov`, public domain), fetched 2026-12-31. The
station lists keep two stations each and the fields that are read.

`stations.tcdb` and `newer.tcdb` are written by `make_tcdb.py` from two stations of Open Waters'
database (openwatersio/slackwater-database 1.0.6): Newlyn and Seattle, from TICON-4. Hart-Davis, M.,
Dettmering, D., Seitz, F. (2025), TICON-4, SEANOE, https://doi.org/10.17882/109129, CC BY 4.0;
reduced to the fields that are read; `definitions.json` holds the database's
lines for their constituents (MIT). The other stations in them are copies that must be left out.
