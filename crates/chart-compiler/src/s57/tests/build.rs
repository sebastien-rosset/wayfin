//! ISO 8211 files made in tests.

pub const UT: u8 = 0x1f;
pub const FT: u8 = 0x1e;

/// A record of the fields, each with its terminator already on it.
pub fn record(identifier: u8, fields: &[(&str, &[u8])]) -> Vec<u8> {
    let mut directory = Vec::new();
    let mut area = Vec::new();
    for (tag, data) in fields {
        directory.extend(format!("{tag}{:05}{:06}", data.len(), area.len()).bytes());
        area.extend_from_slice(data);
    }
    directory.push(FT);
    let base = 24 + directory.len();
    let length = base + area.len();
    // The leader: length, level, identifier, three more characters and the control length, the base
    // address, three spaces, then the sizes of length (5), position (6), a reserved 0 and tag (4).
    let identifier = char::from(identifier);
    let mut record = format!("{length:05}3{identifier}E1 09{base:05} ! 5604").into_bytes();
    assert_eq!(record.len(), 24);
    record.extend(directory);
    record.extend(area);
    record
}

/// A file: a data descriptive record and the records.
pub fn file(records: &[Vec<u8>]) -> Vec<u8> {
    let mut file = record(b'L', &[("0000", &[b'0', FT])]);
    for record in records {
        file.extend_from_slice(record);
    }
    file
}

/// The length of the first record of a file.
pub fn length_of_first(file: &[u8]) -> usize {
    std::str::from_utf8(&file[..5]).unwrap().parse().unwrap()
}

/// A catalogue record.
pub fn catd(index: usize, name: &str, crc: &str) -> Vec<u8> {
    let mut field = format!("CD{:010}{name}", index + 1).into_bytes();
    for part in ["", "V01X01"] {
        field.push(UT);
        field.extend(part.bytes());
    }
    field.push(UT);
    field.extend(b"BIN");
    for part in ["", "", "", "", crc, ""] {
        field.extend(part.bytes());
        field.push(UT);
    }
    field.push(FT);
    let number = format!("{index:05}\x1e");
    record(b'D', &[("0001", number.as_bytes()), ("CATD", &field)])
}

/// Vector record names.
pub const ISOLATED: u8 = 110;
pub const CONNECTED: u8 = 120;
pub const EDGE: u8 = 130;

/// The multiplication factors of the cells built here.
pub const COMF: u32 = 10_000_000;
pub const SOMF: u32 = 10;

/// A cell being built. Vector records come before features, as in real cells.
#[derive(Clone)]
pub struct CellFile {
    pub dsid: Dsid,
    pub dspm: Dspm,
    pub vectors: Vec<Vector>,
    pub features: Vec<Feature>,
    /// Added to the counts that DSSI declares.
    pub miscount: u32,
    /// Tags of the header fields to leave out.
    pub omit: Vec<&'static str>,
    /// Records put after the header as they are.
    pub extra: Vec<Vec<u8>>,
}

#[derive(Clone)]
pub struct Dsid {
    /// DSNM, the name of the data set.
    pub name: &'static str,
    pub exchange_purpose: u8,
    pub product: u8,
    pub edition: &'static str,
    pub attribute_level: u8,
    pub national_level: u8,
    pub update: &'static str,
    pub usage: u8,
}

#[derive(Clone)]
pub struct Dspm {
    pub horizontal_datum: u8,
    pub depth_units: u8,
    pub height_units: u8,
    pub position_units: u8,
    pub coordinate_units: u8,
    pub comf: u32,
    pub somf: u32,
    pub vertical_datum: u8,
    pub sounding_datum: u8,
    pub scale: u32,
}

#[derive(Clone, Default)]
pub struct Vector {
    pub kind: u8,
    pub id: u32,
    /// Latitude and longitude in degrees.
    pub points: Vec<(f64, f64)>,
    /// Latitude, longitude and depth.
    pub soundings: Vec<(f64, f64, f64)>,
    /// Kind, identifier and topology indicator (1 begins, 2 ends).
    pub ends: Vec<(u8, u32, u8)>,
    pub attributes: Vec<(u16, &'static str)>,
    pub instruction: u8,
    /// Fields added as they are.
    pub extra: Vec<(&'static str, Vec<u8>)>,
}

#[derive(Clone, Default)]
pub struct Feature {
    pub id: u32,
    /// Feature object identifier number.
    pub number: u32,
    pub primitive: u8,
    pub class: u16,
    pub attributes: Vec<(u16, &'static str)>,
    /// National attributes, as their bytes at the declared level.
    pub national: Vec<(u16, Vec<u8>)>,
    /// Kind, identifier, orientation, usage and mask.
    pub spatial: Vec<(u8, u32, u8, u8, u8)>,
    /// Feature identifier number and relationship.
    pub links: Vec<(u32, u8)>,
    pub instruction: u8,
    /// Fields added as they are.
    pub extra: Vec<(&'static str, Vec<u8>)>,
}

impl Default for CellFile {
    fn default() -> Self {
        Self {
            dsid: Dsid {
                name: "XX5TEST1.000",
                exchange_purpose: 1,
                product: 1,
                edition: "03.1",
                attribute_level: 1,
                national_level: 1,
                update: "0",
                usage: 5,
            },
            dspm: Dspm {
                horizontal_datum: 2,
                depth_units: 1,
                height_units: 1,
                position_units: 1,
                coordinate_units: 1,
                comf: COMF,
                somf: SOMF,
                vertical_datum: 16,
                sounding_datum: 12,
                scale: 12_000,
            },
            vectors: Vec::new(),
            features: Vec::new(),
            miscount: 0,
            omit: Vec::new(),
            extra: Vec::new(),
        }
    }
}

impl CellFile {
    pub fn node(&mut self, kind: u8, id: u32, latitude: f64, longitude: f64) {
        self.vectors.push(Vector {
            kind,
            id,
            points: vec![(latitude, longitude)],
            instruction: 1,
            ..Vector::default()
        });
    }

    pub fn edge(&mut self, id: u32, start: u32, end: u32, between: &[(f64, f64)]) {
        self.vectors.push(Vector {
            kind: EDGE,
            id,
            points: between.to_vec(),
            ends: vec![(CONNECTED, start, 1), (CONNECTED, end, 2)],
            instruction: 1,
            ..Vector::default()
        });
    }

    pub fn feature(&mut self, feature: Feature) {
        let id = u32::try_from(self.features.len() + 1).unwrap();
        self.features.push(Feature {
            id,
            number: if feature.number == 0 {
                id
            } else {
                feature.number
            },
            instruction: 1,
            ..feature
        });
    }

    fn count(&self, kind: u8) -> u32 {
        u32::try_from(self.vectors.iter().filter(|v| v.kind == kind).count()).unwrap()
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut records = vec![self.identification(), self.parameters()];
        records.retain(|record| !record.is_empty());
        records.extend(self.extra.iter().cloned());
        records.extend(self.vectors.iter().map(|v| vector(v, &self.dspm)));
        records.extend(
            self.features
                .iter()
                .map(|f| feature(f, self.dsid.national_level)),
        );
        file(&records)
    }

    fn identification(&self) -> Vec<u8> {
        let d = &self.dsid;
        let mut id = vec![10];
        id.extend(1_u32.to_le_bytes());
        id.extend([d.exchange_purpose, d.usage]);
        for text in [d.name, "3", d.update] {
            id.extend(text.bytes());
            id.push(UT);
        }
        id.extend(b"2026120120261202");
        id.extend(d.edition.bytes());
        id.push(d.product);
        id.extend([UT, UT, 1]);
        id.extend(550_u16.to_le_bytes());
        id.extend([UT, FT]);
        let mut structure = vec![2, d.attribute_level, d.national_level];
        let features = u32::try_from(self.features.len()).unwrap() + self.miscount;
        for count in [
            0,
            0,
            features,
            0,
            self.count(ISOLATED),
            self.count(CONNECTED),
            self.count(EDGE),
            0,
        ] {
            structure.extend(count.to_le_bytes());
        }
        structure.push(FT);
        let mut fields: Vec<(&str, &[u8])> =
            vec![("0001", &[1, 0, FT]), ("DSID", &id), ("DSSI", &structure)];
        fields.retain(|(tag, _)| !self.omit.contains(tag));
        record(b'D', &fields)
    }

    fn parameters(&self) -> Vec<u8> {
        if self.omit.contains(&"DSPM") {
            return Vec::new();
        }
        let p = &self.dspm;
        let mut data = vec![20];
        data.extend(1_u32.to_le_bytes());
        data.extend([p.horizontal_datum, p.vertical_datum, p.sounding_datum]);
        data.extend(p.scale.to_le_bytes());
        data.extend([
            p.depth_units,
            p.height_units,
            p.position_units,
            p.coordinate_units,
        ]);
        data.extend(p.comf.to_le_bytes());
        data.extend(p.somf.to_le_bytes());
        data.extend([UT, FT]);
        record(b'D', &[("0001", &[2, 0, FT]), ("DSPM", &data)])
    }
}

fn name(kind: u8, id: u32) -> Vec<u8> {
    let mut name = vec![kind];
    name.extend(id.to_le_bytes());
    name
}

#[allow(clippy::cast_possible_truncation)]
fn scaled(value: f64, factor: u32) -> [u8; 4] {
    ((value * f64::from(factor)).round() as i32).to_le_bytes()
}

fn attributes(list: &[(u16, &str)]) -> Vec<u8> {
    let mut field = Vec::new();
    for (code, text) in list {
        field.extend(code.to_le_bytes());
        // ISO 8859-1: one byte a character.
        field.extend(text.chars().map(|c| u8::try_from(u32::from(c)).unwrap()));
        field.push(UT);
    }
    field.push(FT);
    field
}

fn vector(v: &Vector, dspm: &Dspm) -> Vec<u8> {
    let mut id = name(v.kind, v.id);
    id.extend([1, 0, v.instruction, FT]);
    let mut fields: Vec<(&str, Vec<u8>)> = vec![("0001", vec![3, 0, FT]), ("VRID", id)];
    if !v.attributes.is_empty() {
        fields.push(("ATTV", attributes(&v.attributes)));
    }
    if !v.ends.is_empty() {
        let mut pointers = Vec::new();
        for &(kind, id, topology) in &v.ends {
            pointers.extend(name(kind, id));
            pointers.extend([255, 255, topology, 255]);
        }
        pointers.push(FT);
        fields.push(("VRPT", pointers));
    }
    if !v.points.is_empty() {
        let mut points = Vec::new();
        for &(latitude, longitude) in &v.points {
            points.extend(scaled(latitude, dspm.comf));
            points.extend(scaled(longitude, dspm.comf));
        }
        points.push(FT);
        fields.push(("SG2D", points));
    }
    if !v.soundings.is_empty() {
        let mut points = Vec::new();
        for &(latitude, longitude, depth) in &v.soundings {
            points.extend(scaled(latitude, dspm.comf));
            points.extend(scaled(longitude, dspm.comf));
            points.extend(scaled(depth, dspm.somf));
        }
        points.push(FT);
        fields.push(("SG3D", points));
    }
    fields.extend(v.extra.iter().cloned());
    borrowed(&fields)
}

fn borrowed(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let fields: Vec<(&str, &[u8])> = fields.iter().map(|(tag, d)| (*tag, d.as_slice())).collect();
    record(b'D', &fields)
}

fn feature(f: &Feature, national_level: u8) -> Vec<u8> {
    let mut id = name(100, f.id);
    id.extend([f.primitive, 2]);
    id.extend(f.class.to_le_bytes());
    id.extend([1, 0, f.instruction, FT]);
    let mut identifier = 550_u16.to_le_bytes().to_vec();
    identifier.extend(f.number.to_le_bytes());
    identifier.extend([1, 0, FT]);
    let mut fields: Vec<(&str, Vec<u8>)> =
        vec![("0001", vec![4, 0, FT]), ("FRID", id), ("FOID", identifier)];
    if !f.attributes.is_empty() {
        fields.push(("ATTF", attributes(&f.attributes)));
    }
    if !f.national.is_empty() {
        let wide = national_level == 2;
        let mut field = Vec::new();
        for (code, text) in &f.national {
            field.extend(code.to_le_bytes());
            field.extend_from_slice(text);
            field.push(UT);
            if wide {
                field.push(0);
            }
        }
        field.push(FT);
        if wide {
            field.push(0);
        }
        fields.push(("NATF", field));
    }
    if !f.links.is_empty() {
        let mut pointers = Vec::new();
        for &(number, relation) in &f.links {
            pointers.extend(550_u16.to_le_bytes());
            pointers.extend(number.to_le_bytes());
            pointers.extend([1, 0, relation, UT]);
        }
        pointers.push(FT);
        fields.push(("FFPT", pointers));
    }
    if !f.spatial.is_empty() {
        let mut pointers = Vec::new();
        for &(kind, id, orientation, usage, mask) in &f.spatial {
            pointers.extend(name(kind, id));
            pointers.extend([orientation, usage, mask]);
        }
        pointers.push(FT);
        fields.push(("FSPT", pointers));
    }
    fields.extend(f.extra.iter().cloned());
    borrowed(&fields)
}
