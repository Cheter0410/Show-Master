import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** Sockets opened so far; none ever answers by itself (a computer without power, a dead router). */
let socks: FakeSocket[] = [];
class FakeSocket {
  static OPEN = 1;
  readyState = 0;
  closed = false;
  onmessage: ((e: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(readonly url: string) {
    socks.push(this);
  }
  send() {}
  close() {
    this.closed = true;
  }
}

beforeEach(() => {
  socks = [];
  vi.useFakeTimers();
  vi.resetModules();
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("location", { protocol: "http:", host: "show:7400", pathname: "/remote" });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("connection", () => {
  it("gives up a connection attempt that gets no answer and tries again", async () => {
    const { connect, disconnect } = await import("./connection");
    const { setApp } = await import("./store");
    setApp({ token: "t" });
    connect();
    expect(socks.length).toBe(1);
    await vi.advanceTimersByTimeAsync(9000);
    expect(socks[0].closed).toBe(true);
    expect(socks.length).toBeGreaterThan(1);
    disconnect();
  });
});

describe("failover", () => {
  it("forgets the backup when the main no longer names one", async () => {
    const fetched = vi.fn(async () => ({}));
    vi.stubGlobal("fetch", fetched);
    const { noteFailover, startFailover } = await import("./failover");
    const { setApp } = await import("./store");
    noteFailover("http://backup:7400/");
    noteFailover(null);
    setApp({ everConnected: true, conn: "lost" });
    startFailover();
    await vi.advanceTimersByTimeAsync(5000);
    expect(fetched).not.toHaveBeenCalled();
  });
});
