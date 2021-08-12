import React, { useEffect, useRef, useState } from "react";
import type {
  LatLon,
  NavCueBundle,
  RegionSummary,
  RouteAlternative,
  SnappedOverlay,
} from "../types";

interface MapCanvasProps {
  region: RegionSummary | null;
  alternatives: RouteAlternative[];
  selectedRouteId: string | null;
  activeOverlays: SnappedOverlay[];
  originNode: number;
  destNode: number;
  replayPos: LatLon | null;
  navCues: NavCueBundle | null;
  offlineMode: boolean;
  onSelectLandmarkNode: (nodeId: number, role: "origin" | "dest") => void;
  onProbeOffRoute: (pos: LatLon) => void;
}

export const MapCanvas: React.FC<MapCanvasProps> = ({
  region,
  alternatives,
  selectedRouteId,
  activeOverlays,
  originNode,
  destNode,
  replayPos,
  navCues,
  offlineMode,
  onSelectLandmarkNode,
  onProbeOffRoute,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1.0);
  const [dragStart, setDragStart] = useState<{ x: number; y: number } | null>(null);
  const [pickMode, setPickMode] = useState<"none" | "origin" | "dest" | "offroute">("none");

  const projectPoint = (pt: LatLon, width: number, height: number): [number, number] => {
    if (!region) return [width / 2, height / 2];
    const { min_lat, max_lat, min_lon, max_lon } = region.bbox;
    const pad = 42;
    const lonSpan = Math.max(0.01, max_lon - min_lon);
    const latSpan = Math.max(0.01, max_lat - min_lat);
    const nx = (pt.lon - min_lon) / lonSpan;
    const ny = 1 - (pt.lat - min_lat) / latSpan;
    const baseX = pad + nx * (width - 2 * pad);
    const baseY = pad + ny * (height - 2 * pad);
    const cx = width / 2;
    const cy = height / 2;
    return [(baseX - cx) * zoom + cx + pan.x, (baseY - cy) * zoom + cy + pan.y];
  };

  const unprojectPoint = (px: number, py: number, width: number, height: number): LatLon | null => {
    if (!region) return null;
    const { min_lat, max_lat, min_lon, max_lon } = region.bbox;
    const pad = 42;
    const cx = width / 2;
    const cy = height / 2;
    const baseX = (px - cx - pan.x) / zoom + cx;
    const baseY = (py - cy - pan.y) / zoom + cy;
    const nx = (baseX - pad) / (width - 2 * pad);
    const ny = (baseY - pad) / (height - 2 * pad);
    return {
      lon: min_lon + nx * (max_lon - min_lon),
      lat: max_lat - ny * (max_lat - min_lat),
    };
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !region) return;
    const rect = canvas.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(300, Math.floor(rect.width * dpr));
    canvas.height = Math.max(240, Math.floor(rect.height * dpr));
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const w = rect.width;
    const h = rect.height;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Background water / terrain base.
    ctx.fillStyle = offlineMode ? "#0d131a" : "#090f17";
    ctx.fillRect(0, 0, w, h);

    // Stylized Lake Washington water polygon for geographic context.
    const lakeCoords: LatLon[] = [
      { lat: 47.675, lon: -122.275 },
      { lat: 47.655, lon: -122.235 },
      { lat: 47.610, lon: -122.210 },
      { lat: 47.555, lon: -122.220 },
      { lat: 47.560, lon: -122.265 },
      { lat: 47.600, lon: -122.270 },
      { lat: 47.640, lon: -122.285 },
    ];
    ctx.beginPath();
    lakeCoords.forEach((pt, i) => {
      const [x, y] = projectPoint(pt, w, h);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.closePath();
    ctx.fillStyle = "rgba(18, 49, 78, 0.45)";
    ctx.fill();
    ctx.strokeStyle = "rgba(56, 189, 248, 0.18)";
    ctx.lineWidth = 1;
    ctx.stroke();

    // Coordinate grid.
    ctx.strokeStyle = "rgba(255,255,255,0.035)";
    ctx.lineWidth = 1;
    for (let gx = 0; gx < w; gx += 64) {
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, h);
      ctx.stroke();
    }
    for (let gy = 0; gy < h; gy += 64) {
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(w, gy);
      ctx.stroke();
    }

    const overlayByEdge = new Map<number, SnappedOverlay>();
    activeOverlays.forEach((ov) => overlayByEdge.set(ov.edge_id, ov));

    // Base road network from offline vector geometry.
    for (const edge of region.edges) {
      if (edge.geometry.length < 2) continue;
      ctx.beginPath();
      edge.geometry.forEach((pt, idx) => {
        const [x, y] = projectPoint(pt, w, h);
        if (idx === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      const ov = overlayByEdge.get(edge.id);
      if (ov?.effect.is_closed) {
        ctx.strokeStyle = "#f43f5e";
        ctx.lineWidth = 4;
        ctx.setLineDash([6, 4]);
      } else if (edge.class === "ferry") {
        ctx.strokeStyle = "rgba(56, 189, 248, 0.45)";
        ctx.lineWidth = 2;
        ctx.setLineDash([4, 4]);
      } else if (edge.class === "motorway" || edge.class === "motorway_link") {
        ctx.strokeStyle = edge.toll_facility_id ? "#785c27" : "#324860";
        ctx.lineWidth = 3.2;
        ctx.setLineDash([]);
      } else {
        ctx.strokeStyle = "#223142";
        ctx.lineWidth = 2;
        ctx.setLineDash([]);
      }
      ctx.stroke();
      ctx.setLineDash([]);
    }

    // Draw non-selected route alternatives first, then selected route on top.
    const ordered = [...alternatives].sort((a, b) =>
      a.route_id === selectedRouteId ? 1 : b.route_id === selectedRouteId ? -1 : 0
    );

    ordered.forEach((alt) => {
      const isSelected = alt.route_id === selectedRouteId || (!selectedRouteId && alt === alternatives[0]);
      if (alt.polyline.length < 2) return;

      // Uncertainty band halo proportional to P90-P50 spread.
      const spreadRatio = Math.min(1.0, (alt.distribution.p90_sec - alt.distribution.p50_sec) / 400);
      if (isSelected) {
        ctx.beginPath();
        alt.polyline.forEach((pt, i) => {
          const [x, y] = projectPoint(pt, w, h);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        });
        ctx.strokeStyle = `rgba(56, 189, 248, ${0.16 + spreadRatio * 0.14})`;
        ctx.lineWidth = 14 + spreadRatio * 8;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.stroke();
      }

      ctx.beginPath();
      alt.polyline.forEach((pt, i) => {
        const [x, y] = projectPoint(pt, w, h);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.strokeStyle = isSelected ? "#38bdf8" : "rgba(148, 163, 184, 0.5)";
      ctx.lineWidth = isSelected ? 5 : 3;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    });

    // Draw active incident markers.
    activeOverlays.forEach((ov) => {
      const edge = region.edges.find((e) => e.id === ov.edge_id);
      if (!edge || edge.geometry.length === 0) return;
      const mid = edge.geometry[Math.floor(edge.geometry.length / 2)];
      const [x, y] = projectPoint(mid, w, h);
      ctx.beginPath();
      ctx.arc(x, y, 8, 0, Math.PI * 2);
      ctx.fillStyle = ov.effect.is_closed ? "#f43f5e" : "#f59e0b";
      ctx.fill();
      ctx.strokeStyle = "#090e14";
      ctx.lineWidth = 2;
      ctx.stroke();

      ctx.fillStyle = "#fef3c7";
      ctx.font = "600 10px ui-monospace, monospace";
      ctx.fillText(ov.effect.is_closed ? "CLOSED" : "WZDX", x + 11, y + 3);
    });

    // Draw landmarks & origin/destination pins.
    region.landmarks.forEach((lm) => {
      const [x, y] = projectPoint({ lat: lm.lat, lon: lm.lon }, w, h);
      const isOrig = lm.node_id === originNode;
      const isDest = lm.node_id === destNode;
      ctx.beginPath();
      ctx.arc(x, y, isOrig || isDest ? 7 : 4.5, 0, Math.PI * 2);
      ctx.fillStyle = isOrig ? "#10b981" : isDest ? "#f43f5e" : "#94a3b8";
      ctx.fill();
      ctx.strokeStyle = "#090e14";
      ctx.lineWidth = 1.5;
      ctx.stroke();

      ctx.fillStyle = isOrig || isDest ? "#f8fafc" : "#cbd5e1";
      ctx.font = isOrig || isDest ? "700 11px sans-serif" : "10px sans-serif";
      ctx.fillText(lm.label, x + 9, y + 3);
    });

    // Draw live replay vehicle position if active.
    if (replayPos) {
      const [vx, vy] = projectPoint(replayPos, w, h);
      ctx.beginPath();
      ctx.arc(vx, vy, 8, 0, Math.PI * 2);
      ctx.fillStyle = "#fbbf24";
      ctx.fill();
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 2;
      ctx.stroke();
    }
  }, [region, alternatives, selectedRouteId, activeOverlays, originNode, destNode, replayPos, pan, zoom, offlineMode]);

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!region || pickMode === "none") return;
    const rect = e.currentTarget.getBoundingClientRect();
    const pt = unprojectPoint(e.clientX - rect.left, e.clientY - rect.top, rect.width, rect.height);
    if (!pt) return;
    if (pickMode === "offroute") {
      onProbeOffRoute(pt);
      setPickMode("none");
      return;
    }
    let bestNode = region.landmarks[0]?.node_id ?? 0;
    let bestDist = Infinity;
    region.landmarks.forEach((lm) => {
      const d = Math.hypot(lm.lat - pt.lat, lm.lon - pt.lon);
      if (d < bestDist) {
        bestDist = d;
        bestNode = lm.node_id;
      }
    });
    onSelectLandmarkNode(bestNode, pickMode);
    setPickMode("none");
  };

  return (
    <div className="map-container">
      <canvas
        ref={canvasRef}
        className="map-canvas"
        onMouseDown={(e) => {
          if (pickMode === "none") {
            setDragStart({ x: e.clientX - pan.x, y: e.clientY - pan.y });
          }
        }}
        onMouseMove={(e) => {
          if (dragStart) {
            setPan({ x: e.clientX - dragStart.x, y: e.clientY - dragStart.y });
          }
        }}
        onMouseUp={() => setDragStart(null)}
        onMouseLeave={() => setDragStart(null)}
        onWheel={(e) => {
          e.preventDefault();
          const factor = e.deltaY < 0 ? 1.12 : 0.89;
          setZoom((z) => Math.max(0.6, Math.min(5.0, z * factor)));
        }}
        onClick={handleCanvasClick}
      />

      <div className="map-overlay-hud">
        <div className={`hud-card ${navCues?.high_speed_hud_mode ? "high-speed" : ""}`}>
          <div className="muted" style={{ fontSize: 10, textTransform: "uppercase" }}>
            {navCues?.high_speed_hud_mode
              ? "High-Speed Simplified HUD (>54 mph)"
              : navCues?.offline_fallback_active
                ? "Offline Tile & Nav Cue Fallback"
                : "Next Lawful Maneuver"}
          </div>
          <div>{navCues?.primary_cue_text ?? "Select origin and destination"}</div>
        </div>

        <div className="hud-card row">
          <button onClick={() => setPickMode(pickMode === "origin" ? "none" : "origin")}>
            {pickMode === "origin" ? "Click Map (Origin)..." : "Pick Origin"}
          </button>
          <button onClick={() => setPickMode(pickMode === "dest" ? "none" : "dest")}>
            {pickMode === "dest" ? "Click Map (Dest)..." : "Pick Dest"}
          </button>
          <button onClick={() => setPickMode(pickMode === "offroute" ? "none" : "offroute")}>
            {pickMode === "offroute" ? "Click Off-Route..." : "Test Off-Route"}
          </button>
          <button
            onClick={() => {
              setPan({ x: 0, y: 0 });
              setZoom(1.0);
            }}
          >
            Reset View
          </button>
        </div>
      </div>
    </div>
  );
};
