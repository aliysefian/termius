// Words and colours for File Integrity's states. Colour is never the only signal: each state has a word.
import type { CoverageStatus } from "./coverage";
import type { RecStatus } from "./recommend";
import type { ChangeKind, DetectionStatus, EventState, FimSeverity } from "./model";
import type { PathStatus } from "./engine";

type Tone = "neutral" | "accent" | "danger" | "warning" | "success";

export const COVERAGE_LABEL: Record<CoverageStatus, string> = { protected: "Protected", partial: "Partially protected", not_enabled: "Not enabled", requires_permission: "Requires permission", not_applicable: "Not applicable", unknown: "Unknown" };
export const COVERAGE_TONE: Record<CoverageStatus, Tone> = { protected: "success", partial: "warning", not_enabled: "neutral", requires_permission: "warning", not_applicable: "neutral", unknown: "neutral" };

export const REC_LABEL: Record<RecStatus, string> = { recommended: "Recommended", already_protected: "Already protected", partially_protected: "Partially protected", requires_permission: "Requires permission", not_applicable: "Not applicable", unable_to_verify: "Unable to verify" };
export const REC_TONE: Record<RecStatus, Tone> = { recommended: "accent", already_protected: "success", partially_protected: "warning", requires_permission: "warning", not_applicable: "neutral", unable_to_verify: "neutral" };

export const DETECT_LABEL: Record<DetectionStatus, string> = { detected: "Detected", not_detected: "Not detected", unsupported: "Not supported", permission_denied: "Permission denied", unknown: "Unknown" };

export const SEV_LABEL: Record<FimSeverity, string> = { critical: "Critical", high: "High", medium: "Medium", low: "Low" };
export const SEV_TONE: Record<FimSeverity, Tone> = { critical: "danger", high: "warning", medium: "warning", low: "neutral" };

export const EVENT_LABEL: Record<EventState, string> = { open: "Open", acknowledged: "Acknowledged", resolved: "Resolved" };
export const PATH_LABEL: Record<PathStatus, string> = { unchanged: "Unchanged", changed: "Changed", unavailable: "Not fully checked", unknown: "Not scanned yet" };
export const PATH_TONE: Record<PathStatus, Tone> = { unchanged: "success", changed: "danger", unavailable: "warning", unknown: "neutral" };

export const CHANGE_LABEL: Record<ChangeKind, string> = { content: "Content changed", size: "Size changed", permissions: "Permissions changed", ownership: "Owner changed", created: "Created", deleted: "Deleted", type: "Type changed", symlink: "Link target changed" };

export function ago(ms: number | null | undefined, now = Date.now()): string {
  if (!ms) return "never";
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} d ago`;
}
