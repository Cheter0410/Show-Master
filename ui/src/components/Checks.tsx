// The Checks tab of Rehearsal mode: what is tried out before a rehearsal or show and has no
// place in Live. Light buttons are added in Edit on the show computer.
import type { CheckLine } from "../api";
import { run } from "../commands";
import { toast, useApp } from "../store";
import { IconClock, IconLight, IconPicture, IconReset, IconSound, IconStop } from "./icons";

const WORDS: Record<CheckLine["status"], string> = { ok: "OK", warn: "CHECK", error: "PROBLEM", busy: "…", off: "–" };
const NONE: never[] = [];

export function Checks() {
  return (
    <div className="checks" data-testid="checks">
      <ShowCheck />
      <div className="checks-col">
        <Outputs />
        <Lights />
        <TimecodeTest />
        <Pictures />
      </div>
    </div>
  );
}

function ShowCheck() {
  const check = useApp((s) => s.doc?.checks ?? null);
  const row = (l: CheckLine, i: number) => (
    <li key={i} className={`ck ck-${l.status}`}>
      <b className="ck-word">{WORDS[l.status]}</b>
      <span>
        <b>{l.name}</b>
        <span className="ck-detail">{l.detail}</span>
      </span>
    </li>
  );
  return (
    <section>
      <h3>Show</h3>
      <p className="muted">Is everything there that the show needs?</p>
      <div className="checks-row">
        <button className="btn" disabled={check?.busy} onClick={() => void run({ cmd: "run_checks" })} data-testid="run-checks">
          <IconReset /> {check?.busy ? "Checking…" : "Check now"}
        </button>
      </div>
      {check ? <ul className="ck-list">{check.show.map(row)}</ul> : null}
      {check && check.network.length > 0 ? (
        <>
          <p className="muted">Network</p>
          <ul className="ck-list">{check.network.map(row)}</ul>
        </>
      ) : null}
    </section>
  );
}

function Outputs() {
  const test = useApp((s) => s.tick?.channel_test ?? null);
  const busy = useApp((s) => (s.tick?.active.length ?? 0) > 0);
  const names = useApp((s) => s.doc?.test_outputs ?? NONE) as string[];
  return (
    <section>
      <h3>Sound</h3>
      <p className="muted">Every output says its name. Last comes a subwoofer test on the main outputs together: 5 s of noise below 100 Hz.</p>
      <div className="checks-row">
        {test ? (
          <>
            <button className="btn primary" onClick={() => void run({ cmd: "channel_test", on: false })} data-testid="output-test">
              <IconStop /> Stop test
            </button>
            <b className="checks-now" role="status">
              {test.output === 0 ? "Preparing the voice…" : test.sub ? `Subwoofer test: ${test.name}` : `Output ${test.output}: ${test.name}`}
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
      <p className="muted">One output, over and over:</p>
      <div className="checks-row checks-small">
        {names.map((n, i) => {
          const on = test?.output === i + 1;
          return (
            <button key={i} className={`btn${on ? " primary" : ""}`} disabled={busy} aria-pressed={on} onClick={() => void run({ cmd: "channel_test", on: !on, output: i + 1 })}>
              <IconSound /> {i + 1} {n}
            </button>
          );
        })}
      </div>
    </section>
  );
}

function Lights() {
  const show = useApp((s) => s.doc?.show ?? null);
  const running = useApp((s) => !!s.tick?.tc.running && !s.tick?.tc_test);
  const lights = (show?.cue_lists ?? []).filter((l) => l.light).flatMap((l) => l.cues);
  return (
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
        {lights.some((c) => c.kind.type === "timecode") ? (
          <button className="btn" disabled={!running} onClick={() => void run({ cmd: "tc_stop" })} title="Ends a test run that follows the timecode">
            <IconStop /> Stop timecode
          </button>
        ) : null}
      </div>
    </section>
  );
}

function TimecodeTest() {
  const test = useApp((s) => !!s.tick?.tc_test);
  const position = useApp((s) => (s.tick?.tc_test ? s.tick.tc.position : ""));
  const why = useApp((s) => {
    const t = s.tick;
    if (!t || t.tc_test) return "";
    if (!t.tc.ltc && !t.tc.mtc) return "LTC and MTC are off: Setup > Timecode";
    if (t.tc.running) return "The timecode is running";
    return t.active.length > 0 ? "Stop the cues playing first" : "";
  });
  return (
    <section>
      <h3>Timecode</h3>
      <p className="muted">Sends timecode from 23:50:00:00 for a minute. No cue starts.</p>
      <div className="checks-row">
        <button className={`btn${test ? " primary" : ""}`} disabled={!test && why !== ""} onClick={() => void run({ cmd: "timecode_test", on: !test })} data-testid="tc-test">
          {test ? <IconStop /> : <IconClock />} {test ? "Stop timecode test" : "Test timecode"}
        </button>
        {test ? <b className="checks-now num">{position}</b> : why ? <span className="muted">{why}</span> : null}
      </div>
    </section>
  );
}

function Pictures() {
  const screens = useApp((s) => s.doc?.screens ?? NONE) as { app: string; target: string; name: string; on: boolean }[];
  return (
    <section>
      <h3>Test picture</h3>
      <p className="muted">On the outputs of Lantern and Beamweave. It goes off when Rehearsal ends.</p>
      {screens.length === 0 ? <p>No Lantern or Beamweave in this show or on the network.</p> : null}
      <div className="checks-row">
        {screens.map((s) => (
          <button
            key={s.app + s.target}
            className={`btn${s.on ? " primary" : ""}`}
            aria-pressed={s.on}
            title={s.target}
            onClick={() => void run({ cmd: "test_picture", app: s.app, target: s.target, on: !s.on })}
          >
            <IconPicture /> {s.app} · {/^(127\.|localhost)/.test(s.target) ? "show computer" : s.name || s.target}
          </button>
        ))}
      </div>
    </section>
  );
}
