# ADR-0006: Compiled chart store

- **Date:** 2026-12-20

## Decision

Charts are compiled once by `chart-compiler` into SQLite (3.54+, never below 3.53, WAL mode), in one
file for all cells. The store has the features that queries and checks read, and will have the display
tiles beside them. Mariner settings are applied at render time as shader
inputs. ADR-0014 splits this: `chart` defines each settings-dependent style rule and its CPU
reference; `chart-render` evaluates it on the GPU. Raster charts are stored as WebP tile pyramids.

- **Cells.** Every cell is kept, including overlapping cells of different scales, with all the
  attributes of its features, so its coverage, data quality and depth contours are there too. A cell
  is added, replaced or removed whole, in one transaction.
- **Geometry** is WGS84 in integers of 1e-7 degrees (about 1 cm), which holds an ENC's positions
  exactly. Long lines and large areas are cut into pieces, each with its own box in an R*-tree. The
  shared nodes and edges of the source are not kept: a feature's pieces hold its positions.
- **Version.** The store states its schema version. It is never migrated: an engine or compiler that
  meets another version leaves the file as it is and says so, and the charts are compiled again from
  the source cells.
- **Code.** The store's schema, writing and reading are in `database` with the other SQLite stores
  (ADR-0032). `chart-compiler` may use that crate, as `engine` does.

The routing index (ADR-0020) is not stored: the `chart` crate builds it from these features for the
passage area when a route is solved, and hazard distances are computed from the features when a leg
is tested. Display quilting and routing source selection are independent.

## Open

The vector display tile scheme, and how tiles quantise and hold geometry. Record them here before the
first vector tile is compiled. The raster tile scheme is ADR-0049.
