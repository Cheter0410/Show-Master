// Desktop Live mode: the show dashboard. No structural editing is reachable from here.
import { QuitButton } from "./AppMenu";
import { useState } from "react";
import { transport } from "../commands";
import { Checks } from "../components/Checks";
import { Clocks } from "../components/Clocks";
import { CueList } from "../components/CueList";
import { MasterFader, Meters } from "../components/Meters";
import { NextPanel } from "../components/NextPanel";
import { GoToBox, LogView, Notes, StatusBar } from "../components/Panels";
import { Transport } from "../components/Transport";
import { useApp } from "../store";
import { ModeSwitch } from "./ModeSwitch";
import { RehearsalBar } from "../components/RehearsalBar";
import { COARSE_POINTER, useMedia } from "../platform";

type Panel = "cues" | "checks" | "clocks" | "mix" | "notes" | "log";
const PANELS: { id: Panel; label: string }[] = [
  { id: "cues", label: "Cues" }, { id: "clocks", label: "Clocks" }, { id: "mix", label: "Meters" }, { id: "notes", label: "Notes" }, { id: "log", label: "Log" },
];
const CHECKS: { id: Panel; label: string } = { id: "checks", label: "Checks" };

export function LiveDashboard({ canEdit }: { canEdit: boolean }) {
  const [follow, setFollow] = useState(true);
  // Phones show one panel at a time (tabs); wider screens show everything at once.
  const [panel, setPanel] = useState<Panel>("cues");
  const name = useApp((s) => s.doc?.show.name ?? "");
  const paused = useApp((s) => s.doc?.paused_all ?? false);
  const rehearsal = useApp((s) => s.doc?.mode === "rehearsal");
  // Checks are for rehearsal only: leaving it goes back to the cues.
  const checks = rehearsal && panel === "checks";
  const shown = panel === "checks" ? "cues" : panel;
  const testing = useApp((s) => s.tick?.channel_test != null);
  const coarse = useMedia(COARSE_POINTER);
  const compact = useMedia("(max-width: 899px), (max-height: 560px)");
  return (
    <div className={`live-screen${rehearsal ? " is-rehearsal" : ""}`} data-testid="live-dashboard">
      <header className="live-top">
        <span className={`live-badge${rehearsal ? " rehearsal" : ""}`}>{rehearsal ? "REHEARSAL" : "LIVE"}</span>
        <span className="live-name ellipsis">{name}</span>
        {paused ? <span className="tag tag-paused big">ALL PAUSED</span> : null}
        <span className="spacer" />
        <label className="check live-follow">
          <input type="checkbox" checked={follow} onChange={(e) => setFollow(e.target.checked)} />
          <span>Follow<span className="live-follow-long"> playhead</span></span>
        </label>
        <span className="live-goto"><GoToBox /></span>
        {canEdit ? <ModeSwitch /> : null}
        {canEdit ? <QuitButton className="live-quit" /> : null}
      </header>
      <RehearsalBar />
      <div className="live-grid" data-panel={shown}>
        <nav className="live-tabs" role="tablist" aria-label="Panels">
          {(rehearsal ? [...PANELS, CHECKS] : PANELS).map((t) => (
            <button key={t.id} role="tab" aria-selected={(checks ? "checks" : shown) === t.id} className={`r-tab${(checks ? "checks" : shown) === t.id ? " on" : ""}`} onClick={() => setPanel(t.id)} data-testid={`live-tab-${t.id}`}>
              {t.label}{t.id === "checks" && testing ? <i className="tab-playing" title="A test is playing" /> : null}
            </button>
          ))}
        </nav>
        <div className={`live-cues${rehearsal ? " has-tabs" : ""}`}>
          {rehearsal ? (
            <nav className="live-cuetabs" role="tablist" aria-label="Cues or checks">
              <button role="tab" aria-selected={!checks} className={`r-tab${checks ? "" : " on"}`} onClick={() => setPanel("cues")}>Cues</button>
              <button role="tab" aria-selected={checks} className={`r-tab${checks ? " on" : ""}`} onClick={() => setPanel("checks")} data-testid="cuetab-checks">Checks{testing ? <i className="tab-playing" title="A test is playing" /> : null}</button>
            </nav>
          ) : null}
          {checks ? <Checks /> : <CueList variant={coarse ? "touch" : "desktop"} selectable follow={follow} gutterSetsPlayhead onPlayhead={(id) => void transport.setPlayhead(id)} />}
        </div>
        <div className="live-next">
          <NextPanel following={compact ? 1 : 3} compact={compact} />
        </div>
        <div className="live-clocks">
          <Clocks canControl compact={compact} />
        </div>
        <div className="live-transport">
          <Transport hold={coarse} grid={compact} />
        </div>
        <div className="live-tools">
          <div className="live-mix">
            <Meters canControl />
            <MasterFader canControl touch={coarse} />
          </div>
          <Notes editable />
          <LogView />
        </div>
      </div>
      <StatusBar />
    </div>
  );
}
