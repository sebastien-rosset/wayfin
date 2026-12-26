# World Magnetic Model 2025

`WMM.COF` (the coefficients) and `WMM2025_TestValues.txt` (100 reference values) are copied unchanged
from `WMM2025COF.zip`, published by NOAA's National Centers for Environmental Information:
<https://www.ncei.noaa.gov/sites/default/files/2024-12/WMM2025COF.zip>, fetched 2026-12-26.

NOAA states that the World Magnetic Model and its software are in the public domain
(<https://www.ncei.noaa.gov/products/world-magnetic-model>).

SHA-256:

- `WMM.COF`: `dfa8597825af4e0b87ff4198a5b4fb661b3c49f4cd090cd0164e0259b075582f`
- `WMM2025_TestValues.txt`: `e6975b093dddeb6153e0b23cc418425c438167e7c5b1dd795da379cb654f5819`

The program is built with `WMM.COF` in it. It is valid from 2025.0 to 2030.0; replace both files with
the next model's when NOAA publishes it.

## High resolution model

`WMMHR.COF` (degree 133) and `WMMHR2025_TEST_VALUES.txt` are copied unchanged from `WMMHR2025COF.zip`:
<https://www.ncei.noaa.gov/sites/default/files/2025-01/WMMHR2025COF.zip>, fetched 2026-12-26. They are
read by the tests only; the program does not carry them.

SHA-256:

- `WMMHR.COF`: `8851d40e57a1d948cb56d49b837612844890a941f93a73846a122b6c1182d504`
- `WMMHR2025_TEST_VALUES.txt`: `e2cce79cc444ecf1655166c18c1252a841162b7fa4ea240fe94ee6fb8bcdc9de`
