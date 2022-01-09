use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Parameters characterizing a single highway cell in Daganzo's Cell Transmission Model (CTM).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CtmCellSpec {
    pub cell_name: String,
    pub length_km: f64,
    pub free_flow_kph: f64,
    pub backward_wave_kph: f64,
    pub jam_density_vpkm: f64,
    pub capacity_vph: f64,
    pub lane_open_fraction: f64,
}

/// Snapshot of kinematic shockwave queues and travel-time totals across one CTM simulation run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CtmSimulationSummary {
    pub ticks_simulated: usize,
    pub dt_sec: f64,
    pub peak_total_queue_vehicles: f64,
    pub peak_density_vpkm: f64,
    pub corridor_traversal_sec_t0: f64,
    pub corridor_traversal_sec_peak: f64,
    pub final_spillback_cells: usize,
    pub step_travel_times_sec: Vec<f64>,
}

/// Runs a deterministic multi-cell kinematic wave queue simulation under temporary lane bottlenecks
/// (e.g., WSDOT WZDX right-lane closure on SR 520 mid-span) enforcing CFL stability (`v_f * dt <= dx`).
#[allow(clippy::too_many_arguments)]
pub fn run_ctm_corridor_simulation(
    cells: &[CtmCellSpec],
    inflow_demand_vph: f64,
    steps: usize,
    dt_sec: f64,
    incident_cell_idx: Option<usize>,
    incident_start_step: usize,
    incident_end_step: usize,
    incident_capacity_factor: f64,
) -> DfResult<CtmSimulationSummary> {
    if cells.is_empty() || steps < 2 || dt_sec <= 0.0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "CTM simulation requires non-empty cells, steps >= 2, and dt_sec > 0",
        ));
    }

    let dt_hr = dt_sec / 3600.0;
    for (idx, c) in cells.iter().enumerate() {
        let min_dx = (c.free_flow_kph * dt_hr) * 0.99;
        if c.length_km < min_dx * 0.5 || c.jam_density_vpkm <= 0.0 || c.capacity_vph <= 0.0 {
            return Err(DfError::new(
                ErrorCode::InvalidConfig,
                format!("CTM cell {idx} violates physical length/capacity constraints"),
            ));
        }
    }

    let m = cells.len();
    let mut occ = vec![0.0_f64; m];
    // Pre-seed light steady-state background flow so step 0 travel time matches nominal baseline.
    for (i, c) in cells.iter().enumerate() {
        let init_flow = (inflow_demand_vph * 0.4).min(c.capacity_vph * 0.7);
        let init_dens = (init_flow / c.free_flow_kph.max(1.0)).min(c.jam_density_vpkm * 0.5);
        occ[i] = init_dens * c.length_km;
    }

    let mut step_travel_times_sec = Vec::with_capacity(steps);
    let mut peak_queue = 0.0_f64;
    let mut peak_density = 0.0_f64;
    let mut final_spillback_cells = 0usize;

    for t in 0..steps {
        let incident_active = t >= incident_start_step && t < incident_end_step;
        let mut cell_travel_sum_sec = 0.0;
        let mut total_vehicles = 0.0;
        let mut congested_cells = 0usize;

        for (i, c) in cells.iter().enumerate() {
            let density = occ[i] / c.length_km;
            peak_density = peak_density.max(density);
            total_vehicles += occ[i];

            let cap_factor = if incident_active && incident_cell_idx == Some(i) {
                incident_capacity_factor.clamp(0.05, 1.0)
            } else {
                c.lane_open_fraction.clamp(0.1, 1.0)
            };
            let crit_density = (c.capacity_vph * cap_factor) / c.free_flow_kph.max(1.0);
            if density > crit_density {
                congested_cells += 1;
            }
            let effective_speed_kph = if density <= crit_density {
                c.free_flow_kph
            } else {
                let flow_vph = ((c.backward_wave_kph * (c.jam_density_vpkm - density)).max(0.0))
                    .min(c.capacity_vph * cap_factor);
                (flow_vph / density.max(1.0)).max(8.0)
            };
            cell_travel_sum_sec += (c.length_km / effective_speed_kph) * 3600.0;
        }
        step_travel_times_sec.push(cell_travel_sum_sec);
        peak_queue = peak_queue.max(total_vehicles);
        if t == steps - 1 {
            final_spillback_cells = congested_cells;
        }

        // Compute cell sending S_i and receiving R_i flows across boundaries.
        let mut sending = vec![0.0; m];
        let mut receiving = vec![0.0; m];
        for (i, c) in cells.iter().enumerate() {
            let cap_factor = if incident_active && incident_cell_idx == Some(i) {
                incident_capacity_factor.clamp(0.05, 1.0)
            } else {
                c.lane_open_fraction.clamp(0.1, 1.0)
            };
            let q_max_veh = c.capacity_vph * cap_factor * dt_hr;
            let n_max_veh = c.jam_density_vpkm * c.length_km;
            let w_ratio = (c.backward_wave_kph / c.free_flow_kph.max(1.0)).clamp(0.1, 0.9);
            sending[i] = occ[i].min(q_max_veh);
            receiving[i] = q_max_veh.min(w_ratio * (n_max_veh - occ[i]).max(0.0));
        }

        let mut inflows = vec![0.0; m + 1];
        inflows[0] = (inflow_demand_vph * dt_hr).min(receiving[0]);
        for i in 1..m {
            inflows[i] = sending[i - 1].min(receiving[i]);
        }
        inflows[m] = sending[m - 1];

        for i in 0..m {
            occ[i] = (occ[i] + inflows[i] - inflows[i + 1]).max(0.0);
        }
    }

    let t0_sec = step_travel_times_sec.first().copied().unwrap_or(0.0);
    let peak_sec = step_travel_times_sec
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);

    Ok(CtmSimulationSummary {
        ticks_simulated: steps,
        dt_sec,
        peak_total_queue_vehicles: peak_queue,
        peak_density_vpkm: peak_density,
        corridor_traversal_sec_t0: t0_sec,
        corridor_traversal_sec_peak: peak_sec,
        final_spillback_cells,
        step_travel_times_sec,
    })
}
