# SPEC-0278: What a chart picture leaves out

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** part of #712

## User story

As a developer of the chart display, I want to switch parts of a chart picture off and to have the
depth figures of a picture stay apart, so that the crew can read what matters to them.

## What this is

A request may name layers to leave out. A layer is some of the viewing groups of the S-101
Portrayal Catalogue:

| Layer | Viewing groups | What goes |
| --- | --- | --- |
| soundings | 33010 | Spot soundings; the labels of depth contours stay |
| lights | 27070 | Light flares and sectors |
| light-sectors | 27070 | The legs, arcs and rings only (SPEC-0279) |
| information | 90020, 90021, 90022 | The boxes that say there is more to read |
| restricted-areas | 26010, 26040 | Restricted areas and submarine transit lanes |
| caution-areas | 26150 | Caution areas |
| shallow-pattern | 90000 | The pattern over water shallower than the safety contour |
| data-quality | 90010 | How well the depths are surveyed |

The catalogue has the last two off until a navigator selects them, so a new request leaves them
out. Nothing else is left out unless asked. No layer holds a danger, a buoy or a beacon.

The current arrows (SPEC-0277) are drawn only when asked for, so they need no layer.

Depth figures drawn closer together than one of them takes would not be read. Of those, the
shallowest is drawn.

## Acceptance criteria

1. **Given** a request that hides a layer, **then** nothing of its viewing groups is drawn, also
   where an instruction names several groups.
2. **Given** a request that hides nothing, **then** nothing is left out for a layer.
3. **Given** depth figures that would lie over one another, **then** the shallowest is drawn and the
   others are not, and the answer counts those left out.
4. **Given** depth figures apart, **then** all are drawn.
5. **Given** a depth figure left out for its scale minimum, **then** it takes no other one's place.
6. **Given** the command line, **then** `--hide LAYER,LAYER` names the layers as the table does, and
   another name is refused.
7. **Given** a new request, **then** the shallow pattern and data quality are left out; on the
   command line, `--show LAYER,LAYER` draws them.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Light sectors and other arcs, which are not drawn yet: #1192.
- Keeping the layers a crew chose as a setting.
