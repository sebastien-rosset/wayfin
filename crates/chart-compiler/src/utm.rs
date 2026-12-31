//! UTM on WGS84 (SPEC-0240): the transverse Mercator series of Krüger to the third order of the
//! flattening, which is within a millimetre in a zone.

#[cfg(test)]
mod tests;

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const K0: f64 = 0.9996;
const EASTING: f64 = 500_000.0;
/// What is added to a northing south of the equator.
const SOUTH: f64 = 10_000_000.0;

/// One zone in one hemisphere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Zone {
    pub(crate) number: u8,
    pub(crate) south: bool,
}

/// The radius of the rectifying sphere, the third flattening and the series' factors.
struct Series {
    radius: f64,
    n: f64,
    forward: [f64; 3],
    back: [f64; 3],
}

fn series() -> Series {
    let n = F / (2.0 - F);
    let (n2, n3) = (n * n, n * n * n);
    Series {
        radius: A / (1.0 + n) * (1.0 + n2 / 4.0 + n2 * n2 / 64.0),
        n,
        forward: [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0,
            61.0 * n3 / 240.0,
        ],
        back: [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0,
            n2 / 48.0 + n3 / 15.0,
            17.0 * n3 / 480.0,
        ],
    }
}

impl Zone {
    fn central(self) -> f64 {
        f64::from(self.number) * 6.0 - 183.0
    }

    /// Easting and northing of a latitude and longitude in degrees.
    pub(crate) fn forward(self, latitude: f64, longitude: f64) -> (f64, f64) {
        let series = series();
        let east = (longitude - self.central()).to_radians();
        let shape = 2.0 * series.n.sqrt() / (1.0 + series.n);
        let sine = latitude.to_radians().sin();
        let t = (sine.atanh() - shape * (shape * sine).atanh()).sinh();
        let xi = t.atan2(east.cos());
        let eta = (east.sin() / t.hypot(1.0)).atanh();
        let (mut x, mut y) = (eta, xi);
        for (order, factor) in series.forward.iter().enumerate() {
            let twice = 2.0 * (order + 1) as f64;
            x += factor * (twice * xi).cos() * (twice * eta).sinh();
            y += factor * (twice * xi).sin() * (twice * eta).cosh();
        }
        let scale = K0 * series.radius;
        let offset = if self.south { SOUTH } else { 0.0 };
        (EASTING + scale * x, offset + scale * y)
    }

    /// The latitude and longitude in degrees of an easting and northing.
    pub(crate) fn inverse(self, easting: f64, northing: f64) -> (f64, f64) {
        let series = series();
        let scale = K0 * series.radius;
        let offset = if self.south { SOUTH } else { 0.0 };
        let xi = (northing - offset) / scale;
        let eta = (easting - EASTING) / scale;
        let (mut xi_prime, mut eta_prime) = (xi, eta);
        for (order, factor) in series.back.iter().enumerate() {
            let twice = 2.0 * (order + 1) as f64;
            xi_prime -= factor * (twice * xi).sin() * (twice * eta).cosh();
            eta_prime -= factor * (twice * xi).cos() * (twice * eta).sinh();
        }
        let chi = (xi_prime.sin() / eta_prime.cosh()).asin();
        // From the conformal latitude: solved by a few turns, each near a hundred times closer.
        let shape = 2.0 * series.n.sqrt() / (1.0 + series.n);
        let mut latitude = chi;
        for _ in 0..8 {
            let sine = latitude.sin();
            latitude = (chi.sin().atanh() + shape * (shape * sine).atanh())
                .tanh()
                .asin();
        }
        let east = eta_prime.sinh().atan2(xi_prime.cos());
        (latitude.to_degrees(), self.central() + east.to_degrees())
    }
}
