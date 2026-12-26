// The Checks tab of Rehearsal mode: what is tried out before a rehearsal or show and has no
// place in Live - the output test and the light buttons (added in Edit on the show computer).
import { run } from "../commands";
import { toast, useApp } from "../store";
import { IconLight, IconSound, IconStop } from "./icons";

export function Checks() {
  const test = useApp((s) => s.tick?.channel_test ?? null);
  const busy = useApp((s) => (s.tick?.active.length ?? 0) > 0);
  const show = useApp((s) => s.doc?.show ?? null);
  const running = useApp((s) => !!s.tick?.tc.running);
  const lights = (show?.cue_lists ?? []).filter((l) => l.light).flatMap((l) => l.cues);
  return (
    <div className="checks" data-testid="checks">
      <section>
        <h3>Sound</h3>
        <p className="muted">Every output says its name. The front outputs add a subwoofer test: 5 s of noise below 100 Hz.</p>
        <div className="checks-row">
          {test ? (
            <>
              <button className="btn primary" onClick={() => void run({ cmd: "channel_test", on: false })} data-testid="output-test">
                <IconStop /> Stop test
              </button>
              <b className="checks-now" role="status">
                {test.output === 0 ? "Preparing the voice…" : `Output ${test.output}: ${test.name}${test.sub ? " · Subwoofer" : ""}`}
              </b>
            </>
          ) : (
            <>
              <button className="btn" disabled={busy} onClick={() => void run({ cmd: "channel_test", on: true })} data-testid="output-test">
                <IconSound /> Test outputs
              </button>
              {busy ? <span className="muted">Stop the cues playing first</span> : null}
            </>
          )}
        </div>
      </section>
      <section>
        <h3>Light</h3>
        <p className="muted">Work light and test runs, called up on the lighting console.</p>
        {lights.length === 0 ? <p>No light buttons yet. Add them on the show computer in Edit: Lists &gt; Light buttons…</p> : null}
        <div className="checks-row">
          {lights.map((c) => (
            <button
              key={c.id}
              className="btn"
              onClick={async () => {
                if (await run({ cmd: "start_cue", cue: c.id })) toast(`${c.name || "Light"} sent`, "info", 2000);
              }}
            >
              <IconLight /> {c.name || "Light"}
            </button>
          ))}
        </div>
        {lights.some((c) => c.kind.type === "timecode") ? (
          <div className="checks-row">
            <button className="btn" disabled={!running} onClick={() => void run({ cmd: "tc_stop" })} title="Ends a test run that follows the timecode">
              <IconStop /> Stop timecode
            </button>
          </div>
        ) : null}
      </section>
    </div>
  );
}
