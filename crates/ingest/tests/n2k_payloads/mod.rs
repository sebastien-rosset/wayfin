//! The payloads that the locks of the NMEA 2000 decoders and of the store mapping are run over.

use ingest::n2k::pgn::Definition;

/// The numbers with a hand-written decoder.
pub const NUMBERS: &[u32] = &[
    59392, 59904, 60928, 126983, 126984, 126985, 126986, 126987, 126988, 126992, 126993, 126996,
    126998, 127233, 127237, 127245, 127250, 127251, 127252, 127257, 127258, 127488, 127489, 127490,
    127491, 127493, 127494, 127495, 127496, 127497, 127498, 127500, 127501, 127502, 127503, 127504,
    127505, 127506, 127507, 127508, 127509, 127510, 127511, 127512, 127513, 127514, 127744, 127745,
    127746, 127747, 127748, 127749, 127750, 127751, 128000, 128001, 128259, 128267, 128275, 128776,
    128777, 128778, 129025, 129026, 129027, 129028, 129029, 129033, 129038, 129039, 129040, 129041,
    129044, 129283, 129284, 129285, 129291, 129301, 129302, 129539, 129540, 129793, 129794, 129795,
    129797, 129798, 129801, 129802, 129809, 129810, 129813, 130306, 130310, 130311, 130312, 130313,
    130314, 130316, 130320, 130321, 130322, 130323, 130324, 130576, 130577, 130578, 65001, 65002,
    65003, 65004, 65005, 65006, 65007, 65008, 65009, 65010, 65011, 65012, 65013, 65014, 65015,
    65016, 65017, 65018, 65019, 65020, 65021, 65022, 65023, 65024, 65025, 65026, 65027, 65028,
    65029, 65030,
];

/// A fast packet holds at most this many bytes.
const LONGEST: usize = 223;

/// A repeatable stream of bytes.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

pub fn set(payload: &mut [u8], offset: usize, bits: usize, value: u64) {
    for i in 0..bits.min(64) {
        let at = offset + i;
        if let Some(byte) = payload.get_mut(at / 8) {
            let mask = 1 << (at % 8);
            *byte = if value >> i & 1 == 1 {
                *byte | mask
            } else {
                *byte & !mask
            };
        }
    }
}

/// The edges of a field: zero, one, both sides of the sign, the top three (which mean "not available",
/// "out of range" and "reserved"), numbers of every size and, of a narrow field, every value.
pub fn edges(bits: usize) -> Vec<u64> {
    if bits == 0 || bits > 64 {
        return Vec::new();
    }
    if bits <= 8 {
        return (0..1u64 << bits).collect();
    }
    let top = u64::MAX >> (64 - bits);
    let half = top >> 1;
    let mut values = vec![
        0,
        1,
        2,
        half - 2,
        half - 1,
        half,
        half + 1,
        half + 2,
        top - 3,
        top - 2,
        top - 1,
        top,
    ];
    // Each size of number, both ways from zero, so that the limits of a quantity are crossed.
    for k in 2..bits - 1 {
        let n = 1u64 << k;
        values.extend([n, n + n / 2, top - n, top - n - n / 2]);
    }
    // Spread through the range.
    values.extend((1..64).map(|i| top / 64 * i));
    values
}

/// The payloads of one definition: each field at its edges beside fields of small and of random values,
/// then random payloads of every length.
pub fn payloads(definition: Option<&Definition>, random: &mut Random, mut each: impl FnMut(&[u8])) {
    let fields = definition.map_or(&[][..], |d| d.fields);
    let matched = |p: &mut [u8]| {
        for f in fields {
            if let Some(value) = f.match_value {
                set(p, f.bit_offset.into(), f.bit_length.into(), value as u64);
            }
        }
    };
    let mut bases = [vec![0; LONGEST], vec![0xff; LONGEST], vec![0x11; 64]];
    for base in &mut bases {
        matched(base);
        each(base);
        for f in fields.iter().filter(|f| f.match_value.is_none()) {
            for value in edges(f.bit_length.into()) {
                let mut p = base.clone();
                set(&mut p, f.bit_offset.into(), f.bit_length.into(), value);
                each(&p);
            }
        }
    }
    for round in 0..3000 {
        let length = if round % 2 == 0 {
            (random.next() % 40) as usize
        } else {
            (random.next() % (LONGEST as u64 + 1)) as usize
        };
        let mut p: Vec<u8> = (0..length).map(|_| random.next() as u8).collect();
        if round % 4 != 3 {
            matched(&mut p);
        }
        each(&p);
    }
}

/// FNV-1a: the same on every machine and every compiler.
pub fn hash(into: &mut u64, text: &str) {
    for byte in text.bytes() {
        *into = (*into ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
}
