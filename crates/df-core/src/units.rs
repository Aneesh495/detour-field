use std::fmt;
use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

/// Strongly typed distance in meters.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct Meters(pub f64);

impl Meters {
    pub fn km(self) -> f64 {
        self.0 / 1000.0
    }

    pub fn miles(self) -> f64 {
        self.0 / 1609.344
    }
}

impl Add for Meters {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Meters {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl fmt::Display for Meters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 >= 1000.0 {
            write!(f, "{:.2} km", self.km())
        } else {
            write!(f, "{:.0} m", self.0)
        }
    }
}

/// Strongly typed duration in seconds.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct Seconds(pub f64);

impl Seconds {
    pub fn minutes(self) -> f64 {
        self.0 / 60.0
    }

    pub fn hours(self) -> f64 {
        self.0 / 3600.0
    }
}

impl Add for Seconds {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Seconds {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl fmt::Display for Seconds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 >= 60.0 {
            write!(f, "{:.1} min", self.minutes())
        } else {
            write!(f, "{:.0} s", self.0)
        }
    }
}

/// Strongly typed speed in meters per second.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct MetersPerSecond(pub f64);

impl MetersPerSecond {
    pub fn from_mph(mph: f64) -> Self {
        Self(mph * 0.44704)
    }

    pub fn from_kmh(kmh: f64) -> Self {
        Self(kmh / 3.6)
    }

    pub fn mph(self) -> f64 {
        self.0 / 0.44704
    }

    pub fn kmh(self) -> f64 {
        self.0 * 3.6
    }
}

/// Strongly typed monetary amount in US cents.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
pub struct Cents(pub u32);

impl Cents {
    pub fn dollars(self) -> f64 {
        self.0 as f64 / 100.0
    }

    pub fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${:.2}", self.dollars())
    }
}

/// Strongly typed energy in Watt-hours.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct WattHours(pub f64);

impl WattHours {
    pub fn kwh(self) -> f64 {
        self.0 / 1000.0
    }
}

impl Add for WattHours {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

/// Strongly typed tailpipe/grid CO2 emissions in grams.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct GramsCo2(pub f64);

impl GramsCo2 {
    pub fn kg(self) -> f64 {
        self.0 / 1000.0
    }
}
