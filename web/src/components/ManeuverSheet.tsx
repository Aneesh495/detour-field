import React from "react";
import type { NavCueBundle, RouteAlternative } from "../types";
import { exportRouteSummaryCsv, formatCurrencyCents, formatDistanceKm, formatDurationMin } from "../utils/formatting";

interface ManeuverSheetProps {
  alternatives: RouteAlternative[];
  selectedRoute: RouteAlternative | null;
  navCues: NavCueBundle | null;
}

export const ManeuverSheet: React.FC<ManeuverSheetProps> = ({
  alternatives,
  selectedRoute,
  navCues,
}) => {
  const downloadCsv = () => {
    const csv = exportRouteSummaryCsv(alternatives);
    const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "detour-field-routes.csv";
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="card">
      <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
        <h3 style={{ margin: 0 }}>Turn-by-Turn &amp; Export</h3>
        <button onClick={downloadCsv} disabled={alternatives.length === 0}>
          Export CSV
        </button>
      </div>

      {selectedRoute && (
        <div className="metric-row muted" style={{ marginBottom: 6 }}>
          <span>Route: {selectedRoute.route_id}</span>
          <span>{formatDistanceKm(selectedRoute.distance_m)}</span>
          <span>{formatDurationMin(selectedRoute.distribution.p50_sec)}</span>
        </div>
      )}

      {navCues ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {navCues.cues.map((cue) => (
            <div
              key={cue.step_index}
              style={{
                padding: "5px 6px",
                background: "#0e151f",
                borderRadius: 4,
                border: cue.advisory_flag ? "1px solid #f59e0b" : "1px solid #253447",
              }}
            >
              <div className="row" style={{ justifyContent: "space-between" }}>
                <span>
                  {cue.step_index}. {cue.maneuver}
                </span>
                <span className="mono muted">{Math.round(cue.distance_m)}m</span>
              </div>
              {(cue.toll_cents > 0 || cue.advisory_flag) && (
                <div className="row" style={{ marginTop: 2, gap: 6 }}>
                  {cue.toll_cents > 0 && (
                    <span className="pill warn" style={{ fontSize: 10, padding: "1px 5px" }}>
                      Toll {formatCurrencyCents(cue.toll_cents)}
                    </span>
                  )}
                  {cue.advisory_flag && (
                    <span className="pill danger" style={{ fontSize: 10, padding: "1px 5px" }}>
                      Active Advisory
                    </span>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>
      ) : (
        <div className="muted">No cues available.</div>
      )}
    </div>
  );
};
