import React, { useEffect, useRef, useState } from "react";
import type {
  IsochroneResult,
  LatLon,
  NavCueBundle,
  RegionSummary,
  RouteAlternative,
  SnappedOverlay,
} from "../types";
import { unprojectFromCanvas, type ViewportTransform } from "../utils/geoMath";
import {
  renderCartographicBase,
  renderIncidentsAndLandmarksLayer,
  renderIsochroneLayer,
  renderRoadNetworkLayer,
  renderRouteAlternativesLayer,
} from "../utils/mapLayers";

interface MapCanvasProps {
  region: RegionSummary | null;
  alternatives: RouteAlternative[];
  selectedRouteId: string | null;
  activeOverlays: SnappedOverlay[];
  originNode: number;
  destNode: number;
  waypointNodes?: number[];
  isochrone?: IsochroneResult | null;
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
  waypointNodes = [],
  isochrone = null,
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

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !region) return;
    const rect = canvas.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(300, Math.floor(rect.width * dpr));
    canvas.height = Math.max(240, Math.floor(rect.height * dpr));
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const vp: ViewportTransform = {
      width: rect.width,
      height: rect.height,
      zoom,
      panX: pan.x,
      panY: pan.y,
      bbox: region.bbox,
    };
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const overlayByEdge = new Map<number, SnappedOverlay>();
    activeOverlays.forEach((ov) => overlayByEdge.set(ov.edge_id, ov));

    renderCartographicBase(ctx, vp, offlineMode);
    renderRoadNetworkLayer(ctx, vp, region, overlayByEdge, zoom >= 1.15);
    renderIsochroneLayer(ctx, vp, isochrone);
    renderRouteAlternativesLayer(ctx, vp, alternatives, selectedRouteId);
    renderIncidentsAndLandmarksLayer(
      ctx,
      vp,
      region,
      activeOverlays,
      originNode,
      destNode,
      waypointNodes,
      replayPos
    );
  }, [
    region,
    alternatives,
    selectedRouteId,
    activeOverlays,
    originNode,
    destNode,
    waypointNodes,
    isochrone,
    replayPos,
    pan,
    zoom,
    offlineMode,
  ]);

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!region || pickMode === "none") return;
    const rect = e.currentTarget.getBoundingClientRect();
    const pt = unprojectFromCanvas(e.clientX - rect.left, e.clientY - rect.top, {
      width: rect.width,
      height: rect.height,
      zoom,
      panX: pan.x,
      panY: pan.y,
      bbox: region.bbox,
    });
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
