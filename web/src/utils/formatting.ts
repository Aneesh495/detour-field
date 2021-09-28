import type { RouteAlternative } from "../types";

export function formatPacificTime(epochSec: number): string {
  const dt = new Date((epochSec - 8 * 3600) * 1000);
  const hh = String(dt.getUTCHours()).padStart(2, "0");
  const mm = String(dt.getUTCMinutes()).padStart(2, "0");
  return `${hh}:${mm} PST`;
}

export function formatPacificDateTime(epochSec: number): string {
  const dt = new Date((epochSec - 8 * 3600) * 1000);
  const y = dt.getUTCFullYear();
  const m = String(dt.getUTCMonth() + 1).padStart(2, "0");
  const d = String(dt.getUTCDate()).padStart(2, "0");
  const hh = String(dt.getUTCHours()).padStart(2, "0");
  const mm = String(dt.getUTCMinutes()).padStart(2, "0");
  return `${y}-${m}-${d} ${hh}:${mm} PST`;
}

export function formatDurationMin(seconds: number): string {
  const mins = seconds / 60;
  return `${mins.toFixed(1)} min`;
}

export function formatCurrencyCents(cents: number): string {
  return `$${(cents / 100).toFixed(2)}`;
}

export function formatDistanceKm(meters: number): string {
  return `${(meters / 1000).toFixed(2)} km`;
}

export function formatEnergyKwh(wh: number): string {
  return `${(wh / 1000).toFixed(2)} kWh`;
}

export function formatPercent(prob: number): string {
  return `${(prob * 100).toFixed(1)}%`;
}

export function shortHash(sha: string, len = 10): string {
  if (!sha) return "n/a";
  return sha.slice(0, len);
}

export function exportRouteSummaryCsv(alternatives: RouteAlternative[]): string {
  const header = [
    "route_id",
    "label",
    "distance_m",
    "p10_sec",
    "p50_sec",
    "p90_sec",
    "missed_arrival_prob",
    "toll_cents",
    "energy_wh",
    "wait_sec",
    "corridor",
  ].join(",");
  const rows = alternatives.map((a) =>
    [
      a.route_id,
      `"${a.label.replace(/"/g, '""')}"`,
      a.distance_m.toFixed(1),
      a.distribution.p10_sec.toFixed(1),
      a.distribution.p50_sec.toFixed(1),
      a.distribution.p90_sec.toFixed(1),
      a.distribution.missed_arrival_prob.toFixed(4),
      a.total_toll_cents,
      a.total_energy_wh.toFixed(1),
      a.total_wait_sec,
      `"${a.road_summary.join(" -> ").replace(/"/g, '""')}"`,
    ].join(",")
  );
  return [header, ...rows].join("\n");
}
