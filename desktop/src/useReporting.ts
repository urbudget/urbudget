import { useEffect, useRef } from "react";
import { engineCall } from "./engineCall";
import type { UpdateState } from "./updates";

// Observe the updater's published state. Do not issue additional Store calls,
// depend on the anonymous count switch or interfere with the installer.
export function useReporting(state: UpdateState) {
  useEffect(() => {
    if (state.channel !== "microsoftStore" && state.channel !== "direct")
      return;
    const channel = state.channel === "microsoftStore" ? "store" : "direct";
    const tick = () =>
      void engineCall("reporting", { action: "tick", channel }).catch(() => {});
    tick();
    const timer = window.setInterval(tick, 3600_000);
    return () => window.clearInterval(timer);
  }, [state.channel]);
  const reported = useRef("");
  useEffect(() => {
    const name = state.error
      ? "updateFailed"
      : state.ready
        ? "updateReady"
        : state.phase === "downloading"
          ? "downloading"
          : state.available
            ? "updateOffered"
            : "";
    if (name && name !== reported.current)
      void engineCall("reporting", { action: "signal", name }).catch(() => {});
    reported.current = name;
  }, [state.phase, state.available, state.ready, state.error]);
}

export function reportingSignal(
  name: "offer" | "checkout" | "setup" | "reports" | "plan" | "assign",
) {
  void engineCall("reporting", { action: "signal", name }).catch(() => {});
}
