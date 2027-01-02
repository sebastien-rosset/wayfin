# IHO portrayal catalogues and symbols

Intended contents: the S-101 Portrayal Catalogue (rules, symbols, colour profiles), the S-52
Annex A:100 presentation library for S-57 ENCs, and the IHO test datasets the portrayal tests use.
Source: the IHO Geospatial Information Registry (registry.iho.int) and the IHO standards page.

Terms: the IHO copyright notice on its publications. No part may be reproduced or commercially
exploited without written permission; distribution for general information is allowed on a
cost-recovery basis only (issue #25, ADR-0011). The IHO has not been asked yet. These files are kept
here because the repository is private; do not publish them.

| Folder | Source | Edition | Date fetched |
| --- | --- | --- | --- |
| `s101-portrayal-catalogue-2.0.0/` | https://github.com/iho-ohi/S-101_Portrayal-Catalogue, tag `v2.0.0`, commit `b20cef5234b787bebb497e1f0c852142357f3757`, folder `PortrayalCatalog` (the `portrayal_catalogue.xml`, Lua rules, symbols, colour profiles, area fills, line styles and alert catalogue) | S-101 Portrayal Catalogue 2.0.0 (the edition listed for S-101 Ed.2.0.0 on the IHO S100Resources page; `main` is already at 2.1.0) | 2026-12-20 |
| `s101-test-datasets/` | https://github.com/iho-ohi/S-101-Test-Datasets, folder `S-101_Test_DataSets` (cells, docs, exchange sets), commit `6fbc77360695ba75db9b460b604cb865caaaa8f4` | work in progress toward S-101 Edition 2.0.0; some cells have known errors (the IHO README says so) | 2026-12-20 |

Neither GitHub repository has a licence file, so the terms are the IHO notice above. The tests that
need these files read them from these folders.

## Not here

- **S-52 Annex A:100 Edition 5.0.0** (the presentation library for S-57 ENCs). The IHO says it is
  supplied as part of the package for those who sign up to the S-100 Security Scheme, so it is not
  a public download. Needed only if the S-57 path uses it (the open question in ADR-0011).
- The **S-164** test datasets: `mise run data:s164` fetches the exchange sets that the tests read
  into `target/test-data/s164/`, from the working group's repository
  https://github.com/iho-ohi/S-164-Sub-Group at the commit in `sources.json`. They are not committed,
  because they are IHO material (#40).
- The **S-158** test datasets and the older S-101 1.2 cells.
