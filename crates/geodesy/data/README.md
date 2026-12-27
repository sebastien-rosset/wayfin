# World Magnetic Model 2025

`WMM.COF` (the coefficients) and `WMM2025_TestValues.txt` (100 reference values) are copied unchanged
from `WMM2025COF.zip`, published by NOAA's National Centers for Environmental Information:
<https://www.ncei.noaa.gov/sites/default/files/2024-12/WMM2025COF.zip>, fetched 2026-12-26.

NOAA states that the World Magnetic Model and its software are in the public domain
(<https://www.ncei.noaa.gov/products/world-magnetic-model>).

SHA-256:

- `WMM.COF`: `dfa8597825af4e0b87ff4198a5b4fb661b3c49f4cd090cd0164e0259b075582f`
- `WMM2025_TestValues.txt`: `e6975b093dddeb6153e0b23cc418425c438167e7c5b1dd795da379cb654f5819`

The program is built with `WMM.COF` in it. It is valid from 2025.0 to 2030.0; when NOAA publishes the next
model, add it and keep this one for the recordings of its years.

`WMM.COF` and `WMMHR.COF` are also what `magnetic update` fetches (SPEC-0174):
`.github/workflows/magnetic.yml` publishes them when a change to them reaches `main`.

## High resolution model

`WMMHR.COF` (degree 133) and `WMMHR2025_TEST_VALUES.txt` are copied unchanged from `WMMHR2025COF.zip`:
<https://www.ncei.noaa.gov/sites/default/files/2025-01/WMMHR2025COF.zip>, fetched 2026-12-26. They are
read by the tests only; the program does not carry them.

SHA-256:

- `WMMHR.COF`: `8851d40e57a1d948cb56d49b837612844890a941f93a73846a122b6c1182d504`
- `WMMHR2025_TEST_VALUES.txt`: `e2cce79cc444ecf1655166c18c1252a841162b7fa4ea240fe94ee6fb8bcdc9de`

## Earlier models

For dates before 2025. The program is built with both coefficient files in it.

- `WMM2015v2.COF`: `WMM.COF` of `WMM2015v2COF.zip`, renamed:
  <https://www.ngdc.noaa.gov/geomag/WMM/data/WMM2015/WMM2015v2COF.zip>.
- `WMM2015v2_TEST_VALUES.txt`: NOAA publishes these as `TestValues2015v2.pdf` only. These are its first
  table, the text taken with `pdftotext -layout` and two header lines added.
- `WMM2020.COF` (`WMM.COF`, renamed) and `WMM2020_TEST_VALUES.txt`, from `WMM2020COF.zip`:
  <https://www.ngdc.noaa.gov/geomag/WMM/data/WMM2020/WMM2020COF.zip>.

Fetched 2026-12-26. NOAA states that the model is in the public domain.

SHA-256:

- `WMM2015v2.COF`: `8f801e9ee4fcf8903daff9ebfbe6de3c9b746d4f7aa1ae1d76be07e352845ece`
- `WMM2015v2_TEST_VALUES.txt`: `b57fe22a5b1de9dc98ed05ff0d61ca555c39e13dde8c07ad39cb0825a7881f9e`
- `WMM2020.COF`: `e65453b7d2ed34ae30f6f7361aaec403e103c2abf59ee46393bd4c4f880c4fa8`
- `WMM2020_TEST_VALUES.txt`: `3cc17a96f185c55115b4d1e37ae0cc321efbedc173eb5922e21e05229afbfee6`
