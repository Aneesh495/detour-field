import { useCallback, useEffect, useState } from "react";
import { fetchComplianceAttestation, fetchRouteDiversity } from "../api";
import type {
  GovernanceComplianceAttestation,
  RouteSimilarityMatrix,
  TravelConstraints,
} from "../types";

export interface TelemetryBundleState {
  diversity: RouteSimilarityMatrix | null;
  attestation: GovernanceComplianceAttestation | null;
  refreshing: boolean;
  lastUpdatedEpoch: number;
  refreshAll: () => Promise<void>;
}

export function useNavigationTelemetry(
  originNode: number,
  destNode: number,
  constraints: TravelConstraints,
  revisionKey: string
): TelemetryBundleState {
  const [diversity, setDiversity] = useState<RouteSimilarityMatrix | null>(null);
  const [attestation, setAttestation] = useState<GovernanceComplianceAttestation | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [lastUpdatedEpoch, setLastUpdatedEpoch] = useState(0);

  const refreshAll = useCallback(async () => {
    setRefreshing(true);
    try {
      const [divRes, attRes] = await Promise.all([
        fetchRouteDiversity({
          origin_node: originNode,
          dest_node: destNode,
          constraints,
        }),
        fetchComplianceAttestation(),
      ]);
      setDiversity(divRes);
      setAttestation(attRes);
      setLastUpdatedEpoch(Math.floor(Date.now() / 1000));
    } catch {
      // swallow partial background polling errors safely
    } finally {
      setRefreshing(false);
    }
  }, [originNode, destNode, constraints]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll, revisionKey]);

  return {
    diversity,
    attestation,
    refreshing,
    lastUpdatedEpoch,
    refreshAll,
  };
}
