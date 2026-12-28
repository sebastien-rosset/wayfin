# SPEC-0201: Reading S-101 base cells

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0020, ADR-0023, ADR-0030
- **Issues:** #713 (tracker #715)

Not implemented: #713

## User story

As a skipper whose hydrographic office publishes S-101 charts, I want the engine to read them as
completely as it reads S-57 charts, or to say that it could not.

## What this is

A second reader, for S-101 base cells (`.000`), that fills the feature model of SPEC-0185. The index,
the route check and the router are built on that model and do not change.

## Sources

- IHO [S-100 edition 5.2.0](https://iho.int/uploads/user/pubs/standards/s-100/S-100_5.2.0_Final_Clean.pdf),
  Part 10a: the ISO/IEC 8211 encoding.
- The IHO S-101 test datasets in `third-party-data/iho/s101-test-datasets/` (66 base cells, product
  editions 1.0 to 2.0.0). Some have known errors, and they are test cells, not charts of real water.

## The model from S-101

- **Header:** the name is the dataset file name without its extension. The edition and update number
  are those of the dataset edition (`10` or `10.2`). S-101 names no producing agency number for a
  dataset (0), no intended usage (absent) and no datum of heights for the whole cell (absent). The
  datum of depths is the vertical datum of the coordinate reference system. The compilation scale is
  the largest `optimumDisplayScale` of the cell's `DataCoverage` features, that is, the smallest
  denominator.
- **Geometry:** points become nodes, curves edges between the points they name, composite curves and
  surfaces runs of edges, multi points soundings. A truncated or suppressed curve keeps that mark.
- **Classes:** each S-101 feature type that means what an S-57 class in SPEC-0185 means is that class,
  under its old and new names (`BuoyLateral` and `LateralBuoy`). `SpanFixed` and `SpanOpening` are
  `Bridge`, as is `Bridge` itself. Everything else is `Other` and keeps its name.
- **Attributes:** every attribute that is not typed is kept with its path: `name`,
  `parent.name`, and `name[2]` for the second of a repeated name. The typed values are filled from
  `depthRangeMinimumValue`, `depthRangeMaximumValue`, `valueOfDepthContour`, `valueOfSounding`, the
  `verticalClearanceValue` of each kind of vertical clearance, the `horizontalClearanceValue`, the
  uncertainties, `waterLevelEffect`, `qualityOfVerticalMeasurement`, `expositionOfSounding`,
  `verticalDatum`, `categoryOfZoneOfConfidenceInData` (the worst, where there are several) and
  `scaleMinimum`. A `DataCoverage` is coverage. `defaultClearanceDepth` is not a sounding.
- **Position quality:** the `SpatialQuality` information type of a point or curve.
- **Links:** `StructureEquipment` gives master and slave, every other association peer.
- **Marks:** what a mark or light shows is read from the S-101 attribute names as well as the S-57
  numbers, so that lateral marks make channel gates.

## Refusals and warnings

As SPEC-0185. A cell is refused when its structure is damaged (also: fewer records than its header
declares, a reference to a record that is not there, a curve that does not begin and end on
its points, a composite curve that refers to a later record, attributes nested more than 16 deep),
when it is over 32 MB or expands to more than four million curve uses, or when it is not what this
spec reads: another product or an edition other than 1.x or 2.x, a revision, a horizontal datum other
than WGS84, or a curve interpolation other than linear, geodesic or loxodromic.

A feature association whose code the cell does not define, or to a feature that is not there, is a
warning and no link. More records than the header declares are read, with a warning.

## Acceptance criteria

1. **Given** a built cell with a point, a curve, a composite curve, a surface with a hole and soundings,
   **then** the model holds their positions, soundings, rings and marks of truncation and suppression.
2. **Given** features of each class named above, **then** each has that class and keeps its name, and
   an unknown name is `Other`.
3. **Given** nested and repeated attributes, **then** the typed values are filled, everything else is
   kept with its path, and an unreadable value is unknown with a warning.
4. **Given** spatial quality, links and a header, **then** they are as described above.
5. **Given** each reason for refusal, **then** the cell is refused and the reason says which.
6. **Given** any bytes, **then** the reader does not panic, and what it builds is bounded by the input.
7. **Given** the 66 test base cells, **then** all are read, each with as many features as it declares.
8. **Given** an S-101 lateral buoy, **then** the marks say its category.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **Attributes keep their nesting as a path in the name.** Alternative: a tree in the model, which
   changes the store format and every consumer. Nothing consumes the nesting yet. Cost if wrong: the
   model changes and stored cells are compiled again (allowed at this stage).
2. **A bridge without a clearance of its own stays a bridge.** Its spans carry the clearances, but
   the bridge may also cover water no span does. A route may be refused under a bridge that could
   pass it. Alternative: drop the bridge when it has spans, which risks a mast. #818.
3. **Geodesic and loxodromic curves are read as the model's straight segments.** The difference is
   under a metre for segments shorter than a few miles. Alternative: densify them.
4. **More records than declared are read.** Nine IHO test cells declare one feature and one surface
   fewer than they hold. Nothing is lost by reading them. Fewer than declared still refuses, as a
   sign of a cut file. Alternative: refuse both, as for S-57, and not read those cells.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 5 | `chart-compiler::s101::tests` | unit, on cells built in the test |
| 6 | `crates/chart-compiler/fuzz` (`s101_cell`) | fuzz |
| 7 | `crates/chart-compiler/tests/s101.rs` | integration |
| 8 | `chart::query::tests` | unit |

## Out of scope

- Update files, S-100 exchange sets (`CATALOG.XML`) and adding S-101 charts to the library: #817.
- Light sectors and other complex light attributes in the marks: #819.
- Portrayal (#712) and encrypted datasets (S-100 Part 15, #714).
