use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{TimeWindow, VehicleProfile};

/// Normalized road hierarchy class derived from OSM `highway` tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadClass {
    Motorway,
    MotorwayLink,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Residential,
    Service,
    Ferry,
}

impl RoadClass {
    pub fn from_osm_tag(tag: &str) -> Option<Self> {
        match tag {
            "motorway" => Some(Self::Motorway),
            "motorway_link" => Some(Self::MotorwayLink),
            "trunk" | "trunk_link" => Some(Self::Trunk),
            "primary" | "primary_link" => Some(Self::Primary),
            "secondary" | "secondary_link" => Some(Self::Secondary),
            "tertiary" | "tertiary_link" => Some(Self::Tertiary),
            "residential" | "unclassified" | "living_street" => Some(Self::Residential),
            "service" => Some(Self::Service),
            "ferry" => Some(Self::Ferry),
            _ => None,
        }
    }

    /// Default free-flow speed in m/s when OSM `maxspeed` is omitted.
    pub fn default_speed_mps(self) -> f64 {
        match self {
            Self::Motorway => 26.8,     // ~60 mph
            Self::MotorwayLink => 17.9, // ~40 mph
            Self::Trunk => 22.3,        // ~50 mph
            Self::Primary => 15.6,      // ~35 mph
            Self::Secondary => 13.4,    // ~30 mph
            Self::Tertiary => 11.2,     // ~25 mph
            Self::Residential => 8.9,   // ~20 mph
            Self::Service => 6.7,       // ~15 mph
            Self::Ferry => 7.5,         // ~15 knots
        }
    }

    /// Whether vehicles may safely wait at approach nodes (forbidden on motorways/ramps).
    pub fn allows_safe_staging_wait(self) -> bool {
        !matches!(self, Self::Motorway | Self::MotorwayLink | Self::Trunk)
    }

    /// Base stop-and-go factor used in fuel/energy estimation.
    pub fn base_stop_factor(self) -> f64 {
        match self {
            Self::Motorway => 0.15,
            Self::MotorwayLink => 0.45,
            Self::Trunk => 0.35,
            Self::Primary => 0.70,
            Self::Secondary => 0.85,
            Self::Tertiary => 0.95,
            Self::Residential => 1.05,
            Self::Service => 1.15,
            Self::Ferry => 0.05,
        }
    }
}

/// Surface pavement suitability for accessibility and heavy vehicles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceKind {
    Paved,
    Compacted,
    Unpaved,
}

/// Conditional time-window access rule (e.g. lifted/restricted hours, tidal lanes, school zones).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionalAccessRule {
    pub window: TimeWindow,
    pub allow_entry: bool,
    pub hov_only: bool,
    pub speed_cap_mps: Option<f64>,
    pub reason: String,
}

/// Static and conditional access/dimension restrictions compiled for one directed road edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeAccessPolicy {
    pub motor_vehicle_allowed: bool,
    pub hov_required: bool,
    pub hazmat_allowed: bool,
    pub max_height_m: Option<f64>,
    pub max_weight_tons: Option<f64>,
    pub max_width_m: Option<f64>,
    pub wheelchair_curb_friendly: bool,
    pub surface: SurfaceKind,
    pub grade_percent: f64,
    pub school_window: Option<TimeWindow>,
    pub school_speed_mps: Option<f64>,
    pub conditional_rules: Vec<ConditionalAccessRule>,
}

impl Default for EdgeAccessPolicy {
    fn default() -> Self {
        Self {
            motor_vehicle_allowed: true,
            hov_required: false,
            hazmat_allowed: true,
            max_height_m: None,
            max_weight_tons: None,
            max_width_m: None,
            wheelchair_curb_friendly: true,
            surface: SurfaceKind::Paved,
            grade_percent: 0.0,
            school_window: None,
            school_speed_mps: None,
            conditional_rules: Vec::new(),
        }
    }
}

impl EdgeAccessPolicy {
    /// Checks static vehicle compatibility (dimensions, weight, hazmat, grade, surface, wheelchair).
    pub fn supports_vehicle(&self, vehicle: &VehicleProfile, avoid_unpaved: bool) -> bool {
        if !self.motor_vehicle_allowed {
            return false;
        }
        if self.hov_required && !vehicle.has_hov_eligibility {
            return false;
        }
        if vehicle.carries_hazmat && !self.hazmat_allowed {
            return false;
        }
        if let Some(mh) = self.max_height_m
            && vehicle.height_m > mh
        {
            return false;
        }
        if let Some(mw) = self.max_weight_tons
            && vehicle.weight_tons > mw
        {
            return false;
        }
        if let Some(mwid) = self.max_width_m
            && vehicle.width_m > mwid
        {
            return false;
        }
        if avoid_unpaved && self.surface == SurfaceKind::Unpaved {
            return false;
        }
        if vehicle.wheelchair_accessible_required && !self.wheelchair_curb_friendly {
            return false;
        }
        if self.grade_percent.abs() > vehicle.max_grade_percent {
            return false;
        }
        true
    }

    pub fn from_osm_tags(tags: &HashMap<String, String>, class: RoadClass) -> Self {
        let mut policy = Self::default();
        if let Some(cond) = tags
            .get("motor_vehicle:conditional")
            .or_else(|| tags.get("access:conditional"))
        {
            let mut rules = crate::school_zones::parse_multi_conditional_rules(cond);
            if rules.is_empty()
                && let Some(single) = parse_conditional_rule(cond)
            {
                rules.push(single);
            }
            policy.conditional_rules.extend(rules);
        }
        if let Some(access) = tags.get("motor_vehicle").or_else(|| tags.get("access")) {
            let low = access.to_ascii_lowercase();
            let has_allow_cond = policy.conditional_rules.iter().any(|r| r.allow_entry);
            if matches!(low.as_str(), "no" | "private" | "agricultural" | "forestry")
                && !has_allow_cond
            {
                policy.motor_vehicle_allowed = false;
            }
        }
        if tags.get("hov").map(|s| s == "designated").unwrap_or(false) {
            policy.hov_required = true;
        }
        if tags.get("hazmat").map(|s| s == "no").unwrap_or(false)
            || tags
                .get("hazmat:explosive")
                .map(|s| s == "no")
                .unwrap_or(false)
        {
            policy.hazmat_allowed = false;
        }
        policy.max_height_m = tags.get("maxheight").and_then(|s| parse_meters(s));
        policy.max_weight_tons = tags.get("maxweight").and_then(|s| parse_tons(s));
        policy.max_width_m = tags.get("maxwidth").and_then(|s| parse_meters(s));
        policy.surface = match tags
            .get("surface")
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("gravel" | "unpaved" | "dirt" | "sand" | "earth") => SurfaceKind::Unpaved,
            Some("compacted" | "fine_gravel" | "cobblestone") => SurfaceKind::Compacted,
            _ => SurfaceKind::Paved,
        };
        policy.grade_percent = tags
            .get("incline")
            .and_then(|s| parse_incline(s))
            .unwrap_or(0.0);
        if tags.get("wheelchair").map(|s| s == "no").unwrap_or(false)
            || policy.surface == SurfaceKind::Unpaved
            || matches!(class, RoadClass::Motorway | RoadClass::MotorwayLink)
        {
            policy.wheelchair_curb_friendly = false;
        }
        if tags.get("school_zone").map(|s| s == "yes").unwrap_or(false)
            || tags
                .get("maxspeed:conditional")
                .map(|s| s.contains("school"))
                .unwrap_or(false)
        {
            policy.school_window = Some(TimeWindow {
                weekday_mask: TimeWindow::WEEKDAYS,
                start_minute: 7 * 60 + 30,
                end_minute: 9 * 60,
            });
            policy.school_speed_mps = Some(8.94); // 20 mph
        }
        policy
    }
}

/// Parses OSM `maxspeed` string into meters per second.
pub fn parse_maxspeed_mps(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(num) = s.strip_suffix("mph") {
        return num.trim().parse::<f64>().ok().map(|v| v * 0.44704);
    }
    if let Some(num) = s.strip_suffix("km/h") {
        return num.trim().parse::<f64>().ok().map(|v| v / 3.6);
    }
    if let Some(num) = s.strip_suffix("knots") {
        return num.trim().parse::<f64>().ok().map(|v| v * 0.514444);
    }
    s.parse::<f64>().ok().map(|kmh| kmh / 3.6)
}

fn parse_meters(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(m) = s.strip_suffix('m') {
        return m.trim().parse::<f64>().ok();
    }
    if let Some((ft, rem)) = s.split_once('\'') {
        let f = ft.trim().parse::<f64>().ok()?;
        let inches = rem
            .trim()
            .trim_end_matches('"')
            .parse::<f64>()
            .unwrap_or(0.0);
        return Some(f * 0.3048 + inches * 0.0254);
    }
    s.parse::<f64>().ok()
}

fn parse_tons(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    let num = s.trim_end_matches('t').trim();
    num.parse::<f64>().ok()
}

fn parse_incline(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(pct) = s.strip_suffix('%') {
        return pct.trim().parse::<f64>().ok();
    }
    match s.as_str() {
        "up" => Some(4.0),
        "down" => Some(-4.0),
        "steep" => Some(9.5),
        _ => s.parse::<f64>().ok(),
    }
}

/// Parses simplified OSM conditional expression such as `no @ (Mo-Fr 07:00-09:00)` or `yes @ (Mo-Fr 15:00-19:00)`.
pub fn parse_conditional_rule(raw: &str) -> Option<ConditionalAccessRule> {
    let (lhs, rhs) = raw.split_once('@')?;
    let allow_entry = !lhs.trim().eq_ignore_ascii_case("no");
    let hov_only = lhs.to_ascii_lowercase().contains("hov");
    let clean = rhs.trim().trim_start_matches('(').trim_end_matches(')');
    let window = parse_time_window(clean)?;
    Some(ConditionalAccessRule {
        window,
        allow_entry,
        hov_only,
        speed_cap_mps: None,
        reason: format!("OSM conditional: {raw}"),
    })
}

/// Parses expressions like `Mo-Fr 07:00-09:00` or `07:00-19:00`.
pub fn parse_time_window(spec: &str) -> Option<TimeWindow> {
    let parts: Vec<&str> = spec.split_whitespace().collect();
    let (mask, range_str) = match parts.as_slice() {
        [range] => (TimeWindow::ALL_DAYS, *range),
        [days, range] => {
            let d = days.to_ascii_lowercase();
            let mask = if d.contains("mo-fr") {
                TimeWindow::WEEKDAYS
            } else if d.contains("sa-su") {
                TimeWindow::WEEKENDS
            } else {
                TimeWindow::ALL_DAYS
            };
            (mask, *range)
        }
        _ => return None,
    };
    let (start_s, end_s) = range_str.split_once('-')?;
    let start_minute = parse_hhmm(start_s)?;
    let end_minute = parse_hhmm(end_s)?;
    Some(TimeWindow {
        weekday_mask: mask,
        start_minute,
        end_minute,
    })
}

fn parse_hhmm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let hh = h.parse::<u16>().ok()?;
    let mm = m.parse::<u16>().ok()?;
    if hh <= 24 && mm < 60 {
        Some(hh * 60 + mm)
    } else {
        None
    }
}
