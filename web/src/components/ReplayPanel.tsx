import React, { useEffect, useState } from "react";
import type { CausalReplayReport, LatLon } from "../types";

interface ReplayPanelProps {
  replay: CausalReplayReport | null;
  onStartReplay: () => void;
  onTickPosition: (pos: LatLon | null) => void;
}

export const ReplayPanel: React.FC<ReplayPanelProps> = ({
  replay,
  onStartReplay,
  onTickPosition,
}) => {
  const [tickIdx, setTickIdx] = useState(0);
  const [playing, setPlaying] = useState(false);

  useEffect(() => {
    if (!replay || replay.ticks.length === 0) {
      onTickPosition(null);
      return;
    }
    const clamped = Math.min(tickIdx, replay.ticks.length - 1);
    onTickPosition(replay.ticks[clamped].position);
  }, [replay, tickIdx, onTickPosition]);

  useEffect(() => {
    if (!playing || !replay || replay.ticks.length === 0) return;
    const timer = window.setInterval(() => {
      setTickIdx((prev) => {
        if (prev + 1 >= replay.ticks.length) {
          setPlaying(false);
          return prev;
        }
        return prev + 1;
      });
    }, 900);
    return () => window.clearInterval(timer);
  }, [playing, replay]);

  const activeTick = replay?.ticks[Math.min(tickIdx, (replay?.ticks.length ?? 1) - 1)];

  return (
    <div className="card">
      <h3>Causal Known-At Replay</h3>
      <div className="row" style={{ marginBottom: 8 }}>
        <button
          className="primary"
          onClick={() => {
            setTickIdx(0);
            setPlaying(true);
            onStartReplay();
          }}
        >
          Run Causal Replay
        </button>
        {replay && (
          <button onClick={() => setPlaying((p) => !p)}>{playing ? "Pause" : "Play"}</button>
        )}
      </div>

      {replay && activeTick && (
        <div>
          <div className="metric-row">
            <span>
              Tick {activeTick.tick_index + 1}/{replay.ticks.length}
            </span>
            <span>Elapsed {(activeTick.cumulative_elapsed_sec / 60).toFixed(1)} min</span>
            <span>Toll ${(activeTick.cumulative_toll_cents / 100).toFixed(2)}</span>
          </div>
          <div style={{ fontSize: 11, color: "#cbd5e1", marginTop: 4 }}>
            Hysteresis: {activeTick.decision.reason}
          </div>
          <div className="metric-row muted">
            <span>Realized: {(replay.realized_duration_sec / 60).toFixed(1)} min</span>
            <span>
              P50 {(replay.predicted_p50_sec / 60).toFixed(1)} / P90{" "}
              {(replay.predicted_p90_sec / 60).toFixed(1)}
            </span>
          </div>
        </div>
      )}
    </div>
  );
};
