export function statusIcon(s: string) {
  switch (s) {
    case "success": case "passed": case "completed": return "test-passed" as const;
    case "failed": case "failure": case "timed_out": return "test-failed" as const;
    case "running": case "in_progress": return "run-play" as const;
    case "canceled": case "cancelled": case "skipped": return "test-ignored" as const;
    default: return "test-pending" as const;
  }
}
