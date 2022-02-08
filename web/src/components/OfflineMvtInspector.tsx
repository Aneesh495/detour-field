import React, { useState } from "react";
import { fetchTile } from "../api";
import type { OfflineVectorTile, RegionSummary } from "../types";

interface OfflineMvtInspectorProps {
  region: RegionSummary | null;
}

export const OfflineMvtInspector: React.FC<OfflineMvtInspectorProps> = ({ region }) => {
  const [tileZ, setTileZ] = useState(12);
  const [tileX, setTileX] = useState(656);
  const [tileY, setTileY] = useState(1430);
  const [tile, setTile] = useState<OfflineVectorTile | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const inspectTile = async () => {
    setErr(null);
    try {
      const res = await fetchTile(tileZ, tileX, tileY);
      setTile(res);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setTile(null);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Offline Vector Tile Inspector</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Query prepackaged local Z/{tileZ} vector geometry fallback without external tiles
          </div>
        </div>
        <button className="btn-secondary" type="button" onClick={() => void inspectTile()}>
          Fetch Tile
        </button>
      </div>

      <div className="row" style={{ marginTop: 8, gap: 6 }}>
        <input
          type="number"
          value={tileZ}
          onChange={(e) => setTileZ(Number(e.target.value))}
          aria-label="Tile Z"
          style={{ width: 64 }}
        />
        <input
          type="number"
          value={tileX}
          onChange={(e) => setTileX(Number(e.target.value))}
          aria-label="Tile X"
          style={{ width: 84 }}
        />
        <input
          type="number"
          value={tileY}
          onChange={(e) => setTileY(Number(e.target.value))}
          aria-label="Tile Y"
          style={{ width: 84 }}
        />
        {region && (
          <span className="muted mono" style={{ fontSize: 10 }}>
            Clip {region.clip_sha256.slice(0, 8)}
          </span>
        )}
      </div>

      {err && <div className="error-banner" style={{ marginTop: 6 }}>{err}</div>}

      {tile && (
        <div className="subcard" style={{ marginTop: 8 }}>
          <div className="row" style={{ justifyContent: "space-between", fontSize: 11 }}>
            <strong>
              Tile {tile.z}/{tile.x}/{tile.y}
            </strong>
            <span className="pill ok">{tile.roads.length} road polylines</span>
          </div>
          <div className="muted" style={{ fontSize: 11, marginTop: 4 }}>
            {tile.roads
              .slice(0, 5)
              .map((r) => r.name || `Edge ${r.edge_id}`)
              .join(", ")}
          </div>
        </div>
      )}
    </section>
  );
};
