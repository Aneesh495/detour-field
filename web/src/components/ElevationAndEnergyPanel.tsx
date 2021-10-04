import React from "react";
import type { RegionSummary, RouteAlternative, VehicleProfile } from "../types";
import { extractElevationProfile } from "../utils/geoMath";
import { formatEnergyKwh } from "../utils/formatting";

interface ElevationAndEnergyPanelProps {
  region: RegionSummary | null;
  selectedRoute: RouteAlternative | null;
  vehicle: VehicleProfile;
}

export const ElevationAndEnergyPanel: React.FC<ElevationAndEnergyPanelProps> = ({
  region,
  selectedRoute,
  vehicle,
}) => {
  if (!region || !selectedRoute) {
    return (
      <div className="card">
        <h3>Elevation &amp; Energy Profile</h3>
        <div className="muted">Select a route to inspect elevation, grade, and energy consumption.</div>
      </div>
    );
  }

  const profile = extractElevationProfile(selectedRoute.edge_ids, region.edges, region.nodes);
  const maxElev = Math.max(40, ...profile.map((p) => p.elevationM));
  const maxDist = Math.max(1, ...profile.map((p) => p.distanceKm));
  const maxGrade = profile.reduce((acc, p) => Math.max(acc, Math.abs(p.gradePercent)), 0);
  const gradeWithinLimit = maxGrade <= vehicle.max_grade_percent;

  const svgW = 320;
  const svgH = 90;
  const pointsAttr = profile
    .map((p) => {
      const x = 10 + (p.distanceKm / maxDist) * (svgW - 20);
      const y = svgH - 12 - (p.elevationM / maxElev) * (svgH - 24);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  return (
    <div className="card">
      <h3>Elevation, Grade &amp; Energy</h3>
      <div className="metric-row">
        <span>Net Energy: {formatEnergyKwh(selectedRoute.total_energy_wh)}</span>
        <span className={`pill ${gradeWithinLimit ? "ok" : "danger"}`}>
          Peak Grade: {maxGrade.toFixed(1)}% (Max {vehicle.max_grade_percent.toFixed(1)}%)
        </span>
      </div>

      {profile.length >= 2 && (
        <svg
          viewBox={`0 0 ${svgW} ${svgH}`}
          style={{
            width: "100%",
            height: 90,
            marginTop: 8,
            background: "#0b1017",
            borderRadius: 6,
            border: "1px solid #253447",
          }}
        >
          <polyline fill="none" stroke="#10b981" strokeWidth="2.5" points={pointsAttr} />
          <text x="8" y="14" fill="#8ea3bc" fontSize="9">
            Max {maxElev.toFixed(0)}m
          </text>
          <text x={svgW - 55} y={svgH - 3} fill="#8ea3bc" fontSize="9">
            {maxDist.toFixed(1)} km
          </text>
        </svg>
      )}

      <div className="muted" style={{ fontSize: 11, marginTop: 6 }}>
        Drivetrain: {vehicle.drivetrain} | Mass: {vehicle.mass_kg} kg | Regen Eff:{" "}
        {Math.round(vehicle.regen_efficiency * 100)}%
      </div>
    </div>
  );
};
