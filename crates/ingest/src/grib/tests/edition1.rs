//! SPEC-0288: GRIB edition 1. The files are in `tests/grib1/` (see its `README.md`).

use std::collections::HashMap;

use super::super::{Field, Quantity, Refusal, Skip, read};

fn file(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/grib1/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn fields(bytes: &[u8]) -> Vec<Field> {
    let forecast = read(bytes).unwrap();
    forecast.fields().map(Result::unwrap).collect()
}

/// The quantity of a parameter of table 2, and what its values are multiplied by.
fn of(parameter: u8) -> Option<(Quantity, f64)> {
    let radians = std::f64::consts::PI / 180.0;
    Some(match parameter {
        2 => (Quantity::Pressure, 1.0),
        33 => (Quantity::WindEastward, 1.0),
        34 => (Quantity::WindNorthward, 1.0),
        100 => (Quantity::WaveHeight, 1.0),
        107 => (Quantity::PrimaryWaveDirection, radians),
        108 => (Quantity::PrimaryWavePeriod, 1.0),
        _ => return None,
    })
}

/// Criteria 1 to 3: a real reply is read as ecCodes reads it, with the fields that are not read
/// counted.
#[test]
fn real_replies_are_read_as_eccodes_reads_them() {
    for name in ["saildocs-gfs", "saildocs-waves"] {
        let bytes = file(&format!("{name}.grb"));
        let expected = String::from_utf8(file(&format!("{name}.expected"))).unwrap();
        let mut by_key: HashMap<_, _> = fields(&bytes)
            .into_iter()
            .map(|field| ((field.quantity as u8, field.valid), field))
            .collect();
        let mut skipped = 0;
        for line in expected.lines() {
            let words: Vec<_> = line.split(' ').collect();
            let Some((quantity, scale)) = of(words[0].parse().unwrap()) else {
                skipped += 1;
                continue;
            };
            let number = |at: usize| words[at].parse::<usize>().unwrap();
            let field = by_key
                .remove(&(quantity as u8, words[1].parse().unwrap()))
                .unwrap_or_else(|| panic!("{name}: {line}"));
            let (rows, columns) = (number(2), number(3));
            assert_eq!((field.grid.rows, field.grid.columns), (rows, columns));
            let missing = field.values.iter().filter(|value| value.is_none()).count();
            assert_eq!(missing, number(4), "{line}");
            let sum: f64 = field.values.iter().flatten().map(|&v| f64::from(v)).sum();
            let wanted = words[5].parse::<f64>().unwrap() * scale;
            assert!(
                (sum - wanted).abs() <= 1e-6 * wanted.abs() + 1e-2,
                "{line}: {sum}"
            );
            let points = [(0, 0), (1, 2), (rows - 1, columns - 1), (rows - 2, 1)];
            for ((row, column), word) in points.into_iter().zip(&words[6..]) {
                let value = field.values[row * columns + column];
                match word.parse::<f64>() {
                    Ok(wanted) => {
                        let got = f64::from(value.unwrap());
                        assert!((got - wanted * scale).abs() < 1e-2, "{line}: {got}");
                    }
                    Err(_) => assert_eq!(value, None, "{line}"),
                }
            }
        }
        assert!(by_key.is_empty(), "{name}: more fields than ecCodes");
        let forecast = read(&bytes).unwrap();
        let counted: usize = forecast.skipped().iter().map(|(_, count)| count).sum();
        assert_eq!(counted, skipped, "{name}");
    }
}

/// Criterion 1: where the grid is and which run it is of.
#[test]
fn a_reply_says_where_its_grid_is_and_which_run_it_is_of() {
    let field = &fields(&file("saildocs-gfs.grb"))[0];
    assert!((field.grid.south.degrees() - 34.0).abs() < 1e-9);
    assert!((field.grid.west.degrees() + 122.0).abs() < 1e-9);
    assert!((field.grid.latitude_step.degrees() - 0.25).abs() < 1e-9);
    assert!((field.grid.longitude_step.degrees() - 0.25).abs() < 1e-9);
    assert_eq!(field.identity.centre, 7);
    // 18 UTC on 15 February 2025.
    assert_eq!(field.identity.run, 1_739_642_400);
}

/// Criterion 4: a file that is cut short or has a wrong length is refused, and no bytes panic.
#[test]
fn a_damaged_edition_1_file_is_refused_and_nothing_panics() {
    let good = file("saildocs-waves.grb");
    assert_eq!(read(&good[..100]).err(), Some(Refusal::Truncated));
    let mut long = good.clone();
    long[4] = 0x80;
    assert_eq!(read(&long).err(), Some(Refusal::BadLength));
    let first = usize::from(good[6]) | usize::from(good[5]) << 8;
    // Every byte of the first messages turned over, one at a time.
    for at in 0..first * 8 {
        for bit in [0x01, 0x80, 0xFF] {
            let mut damaged = good[..first * 8].to_vec();
            damaged[at] ^= bit;
            if let Ok(forecast) = read(&damaged) {
                let _ = forecast.fields().count();
            }
        }
    }
}

/// Criterion 3: ecCodes' sample of a temperature aloft is read and has nothing that is kept.
#[test]
fn a_quantity_the_engine_does_not_read_is_counted() {
    let path = format!("{}/tests/grib2/edition1.grib", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(path).unwrap();
    let forecast = read(&bytes).unwrap();
    assert_eq!(forecast.fields().count(), 0);
    assert_eq!(forecast.skipped().iter().map(|(_, n)| n).sum::<usize>(), 1);
    assert!(matches!(
        forecast.skipped()[0].0,
        Skip::Quantity | Skip::Level | Skip::Grid | Skip::Product
    ));
}

/// An edition 1 message of one field, built section by section.
#[derive(Clone)]
struct Built {
    product: [u8; 28],
    grid: [u8; 32],
    bitmap: Option<Vec<u8>>,
    data: Vec<u8>,
}

fn three(value: i64) -> [u8; 3] {
    let sign = if value < 0 { 0x80_0000 } else { 0 };
    let bytes = (u32::try_from(value.unsigned_abs()).unwrap() | sign).to_be_bytes();
    [bytes[1], bytes[2], bytes[3]]
}

impl Built {
    /// Pressure at sea level, on 3 columns by 2 rows from 10 degrees south and 20 west, northward,
    /// with the values 1 to 6 in 8 bits each; run at 2025-02-15 18:00.
    fn new() -> Self {
        let mut product = [0; 28];
        product[..3].copy_from_slice(&three(28));
        product[3..8].copy_from_slice(&[2, 7, 81, 255, 0x80]);
        product[8..12].copy_from_slice(&[2, 102, 0, 0]);
        product[12..18].copy_from_slice(&[25, 2, 15, 18, 0, 1]);
        product[18] = 6;
        product[24] = 21;
        let mut grid = [0; 32];
        grid[..3].copy_from_slice(&three(32));
        grid[6..10].copy_from_slice(&[0, 3, 0, 2]);
        grid[10..13].copy_from_slice(&three(-10_000));
        grid[13..16].copy_from_slice(&three(-20_000));
        grid[17..20].copy_from_slice(&three(-9_000));
        grid[20..23].copy_from_slice(&three(-18_000));
        grid[23..27].copy_from_slice(&[0x03, 0xE8, 0x03, 0xE8]);
        grid[27] = 0x40;
        let mut data = vec![0; 11];
        data[10] = 8;
        data.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        Self {
            product,
            grid,
            bitmap: None,
            data,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut data = self.data.clone();
        let length = three(i64::try_from(data.len()).unwrap());
        data[..3].copy_from_slice(&length);
        let mut product = self.product;
        if self.bitmap.is_some() {
            product[7] |= 0x40;
        }
        let mut body = product.to_vec();
        if product[7] & 0x80 != 0 {
            body.extend_from_slice(&self.grid);
        }
        body.extend(self.bitmap.iter().flatten());
        body.extend(data);
        let mut message = b"GRIB".to_vec();
        message.extend(three(i64::try_from(body.len() + 12).unwrap()));
        message.push(1);
        message.extend(body);
        message.extend(b"7777");
        message
    }

    /// The field that is read, or why it is not.
    fn read(&self) -> Result<Result<Field, Skip>, Refusal> {
        let mut bytes = self.bytes();
        // Wind is kept only when both its parts are there.
        if let 33 | 34 = self.product[8] {
            let mut other = self.clone();
            other.product[8] = 67 - other.product[8];
            bytes.extend(other.bytes());
        }
        let forecast = read(&bytes)?;
        Ok(match forecast.skipped().first() {
            Some((reason, _)) => Err(*reason),
            None => Ok(forecast.fields().next().unwrap()?),
        })
    }

    fn field(&self) -> Field {
        self.read().unwrap().unwrap()
    }

    fn values(&self) -> Vec<Option<f32>> {
        self.field().values
    }
}

/// Criteria 1 and 3: each parameter is kept at the levels it means something at, and no other.
#[test]
fn a_parameter_is_kept_at_its_level() {
    use Quantity::{Gust, Pressure, WaveHeight, WindEastward, WindNorthward};
    let read = |table, centre, parameter, kind, level| {
        let mut built = Built::new();
        built.product[3] = table;
        built.product[4] = centre;
        built.product[8..12].copy_from_slice(&[parameter, kind, 0, level]);
        built.read().unwrap().map(|field| field.quantity)
    };
    for table in [1, 2, 3] {
        assert_eq!(read(table, 7, 33, 105, 10), Ok(WindEastward));
    }
    for table in [0, 4, 129] {
        assert_eq!(read(table, 7, 33, 105, 10), Err(Skip::Quantity));
    }
    assert_eq!(read(2, 98, 34, 105, 10), Ok(WindNorthward));
    for (kind, level) in [(105, 2), (1, 0), (100, 10)] {
        assert_eq!(read(2, 7, 33, kind, level), Err(Skip::Level));
        assert_eq!(read(2, 7, 34, kind, level), Err(Skip::Level));
    }
    assert_eq!(read(2, 7, 2, 102, 0), Ok(Pressure));
    assert_eq!(read(2, 7, 2, 1, 0), Err(Skip::Level));
    assert_eq!(read(2, 7, 180, 1, 0), Ok(Gust));
    assert_eq!(read(2, 7, 180, 105, 10), Ok(Gust));
    assert_eq!(read(2, 7, 180, 102, 0), Err(Skip::Level));
    // The gust's number is NCEP's own.
    assert_eq!(read(2, 98, 180, 1, 0), Err(Skip::Quantity));
    assert_eq!(read(2, 7, 100, 1, 0), Ok(WaveHeight));
    assert_eq!(read(2, 7, 100, 102, 0), Ok(WaveHeight));
    assert_eq!(read(2, 7, 100, 105, 10), Err(Skip::Level));
    assert_eq!(read(2, 7, 11, 105, 2), Err(Skip::Quantity));
}

/// Criteria 1 and 3: the time of a value comes from the run, the unit and the kind of time range.
#[test]
fn a_time_is_counted_in_its_unit() {
    let after = |unit, p1, p2, range| {
        let mut built = Built::new();
        built.product[17..21].copy_from_slice(&[unit, p1, p2, range]);
        built
            .read()
            .unwrap()
            .map(|field| field.valid - field.identity.run)
    };
    assert_eq!(Built::new().field().identity.run, 1_739_642_400);
    for (unit, seconds) in [
        (0, 60),
        (1, 3_600),
        (2, 86_400),
        (10, 10_800),
        (11, 21_600),
        (12, 43_200),
        (254, 1),
    ] {
        assert_eq!(after(unit, 5, 9, 0), Ok(5 * seconds), "unit {unit}");
    }
    assert_eq!(after(3, 5, 0, 0), Err(Skip::Product));
    // An analysis is of the run's own time, and a long forecast takes both octets.
    assert_eq!(after(1, 5, 9, 1), Ok(0));
    assert_eq!(after(1, 1, 2, 10), Ok(258 * 3_600));
    // An accumulation.
    assert_eq!(after(1, 0, 6, 4), Err(Skip::Product));
}

/// Criteria 1 and 3: the grid is where its corners say, and another kind of grid is not read.
#[test]
fn a_grid_of_latitude_and_longitude_is_placed_and_others_are_not() {
    let field = Built::new().field();
    assert!((field.grid.south.degrees() + 10.0).abs() < 1e-9);
    assert!((field.grid.west.degrees() + 20.0).abs() < 1e-9);
    assert!((field.grid.longitude_step.degrees() - 1.0).abs() < 1e-9);
    let skipped = |change: fn(&mut Built)| {
        let mut built = Built::new();
        change(&mut built);
        built.read().unwrap().map(drop)
    };
    assert_eq!(skipped(|b| b.grid[5] = 4), Err(Skip::Grid));
    assert_eq!(skipped(|b| b.grid[6..8].fill(0xFF)), Err(Skip::Grid));
    assert_eq!(skipped(|b| b.grid[8..10].fill(0xFF)), Err(Skip::Grid));
    // Rows that alternate, and other flags of the scanning mode.
    assert_eq!(skipped(|b| b.grid[27] |= 0x10), Err(Skip::Grid));
    assert_eq!(skipped(|b| b.product[7] = 0), Err(Skip::Grid));

    let mut none = Built::new();
    none.grid[7] = 0;
    assert_eq!(none.read().err(), Some(Refusal::BadPointCount));

    // One column has no step between its ends: its increment says, unless it is left out.
    let mut column = Built::new();
    column.grid[6..8].copy_from_slice(&[0, 1]);
    column.data.truncate(13);
    assert!((column.field().grid.longitude_step.degrees() - 1.0).abs() < 1e-9);
    column.grid[23..25].fill(0xFF);
    assert!(column.field().grid.longitude_step.degrees().abs() < 1e-9);
}

/// Criteria 2 to 4: values are unpacked with their scales and bitmap, and other packings counted.
#[test]
fn values_are_unpacked_with_their_scales_and_bitmap() {
    let all = |values: &[f32]| values.iter().map(|&v| Some(v)).collect::<Vec<_>>();
    // Row 0 is the south one, as the file scans northward.
    assert_eq!(Built::new().values(), all(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]));

    let mut scaled = Built::new();
    // A binary scale of 2^1, a decimal scale of 10^-1 and a reference of -10 as IBM writes it.
    scaled.data[4..6].copy_from_slice(&[0, 1]);
    scaled.product[26..28].copy_from_slice(&[0, 1]);
    scaled.data[6..10].copy_from_slice(&[0xC1, 0xA0, 0, 0]);
    assert_eq!(scaled.values(), all(&[-0.8, -0.6, -0.4, -0.2, 0.0, 0.2]));
    // Negative scales are a sign and a magnitude.
    scaled.data[4..6].copy_from_slice(&[0x80, 1]);
    scaled.product[26..28].copy_from_slice(&[0x80, 1]);
    scaled.data[6..10].fill(0);
    assert_eq!(scaled.values(), all(&[5.0, 10.0, 15.0, 20.0, 25.0, 30.0]));

    let mut holes = Built::new();
    // Points 0, 2 and 5 have values; the last two bits are padding.
    holes.bitmap = Some(vec![0, 0, 7, 0, 0, 0, 0b1010_0111]);
    holes.data.truncate(14);
    assert_eq!(
        holes.values(),
        [Some(1.0), None, Some(2.0), None, None, Some(3.0)]
    );
    holes.bitmap = Some(vec![0, 0, 6, 0, 0, 0]);
    assert_eq!(holes.read().err(), Some(Refusal::BadLength));
    // A bitmap that the centre keeps elsewhere.
    holes.bitmap = Some(vec![0, 0, 7, 0, 0, 1, 0xFF]);
    assert_eq!(holes.read().map(|f| f.map(drop)), Ok(Err(Skip::Product)));

    let mut second_order = Built::new();
    second_order.data[3] = 0x40;
    assert_eq!(
        second_order.read().map(|f| f.map(drop)),
        Ok(Err(Skip::Product))
    );

    let mut over = Built::new().bytes();
    over[4..7].copy_from_slice(&three(0x80_0000));
    assert_eq!(read(&over).err(), Some(Refusal::BadLength));
}
