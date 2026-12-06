import { describe, expect, it } from "vitest";
import { bindText, emptyDef, entryTone, failureText, isLoopback, openUrl, remainingText, stateOf, stateTone, uptimeText, validateDef } from "$lib/localservices";
import type { LocalServiceDef, ServiceRuntime } from "$lib/types";

const running = (over: Partial<ServiceRuntime> = {}): ServiceRuntime => ({ status: { state: "running" }, address: "127.0.0.1:8080", url: "http://127.0.0.1:8080", started_ms: 0, expires_ms: null, requests: 0, bytes: 0, note: null, ...over });

describe("new definitions", () => {
  it("start loopback-only, with an expiry, and nothing captured", () => {
    const f = emptyDef("http_file_server");
    expect(f.bind_address).toBe("127.0.0.1");
    expect(f.expire_minutes).toBe(30);
    const w = emptyDef("webhook_receiver");
    expect(w.type === "webhook_receiver" && w.capture_body).toBe(false);
  });
});

describe("validateDef", () => {
  const file = (over: Partial<LocalServiceDef> = {}) => ({ ...emptyDef("http_file_server"), directory: "/srv/share", ...over }) as LocalServiceDef;
  it("accepts a good definition", () => {
    expect(validateDef(file())).toEqual({});
    expect(validateDef(emptyDef("webhook_receiver"))).toEqual({});
    expect(validateDef(file({ directory: "C:\\Share" }))).toEqual({});
  });
  it("refuses anything but loopback", () => {
    for (const a of ["0.0.0.0", "192.168.1.5", "::", "host.lan", ""]) expect(validateDef(file({ bind_address: a })).bind_address, a).toBeTruthy();
    for (const a of ["127.0.0.1", "localhost", "::1", "[::1]"]) expect(validateDef(file({ bind_address: a })).bind_address, a).toBeUndefined();
    expect(isLoopback("127.0.0.1.evil.com")).toBe(false);
  });
  it("checks each field", () => {
    expect(validateDef(file({ directory: "" })).directory).toBeTruthy();
    expect(validateDef(file({ directory: "relative/x" })).directory).toBeTruthy();
    expect(validateDef(file({ port: 70000 })).port).toBeTruthy();
    expect(validateDef(file({ expire_minutes: 0 })).expire_minutes).toBeTruthy();
    expect(validateDef(file({ expire_minutes: null })).expire_minutes).toBeUndefined();
    const w = emptyDef("webhook_receiver") as Extract<LocalServiceDef, { type: "webhook_receiver" }>;
    for (const path of ["hook", "/a b", "/a?x", "/a/../b"]) expect(validateDef({ ...w, path }).path, path).toBeTruthy();
    expect(validateDef({ ...w, response_status: 100 }).response_status).toBeTruthy();
    expect(validateDef({ ...w, response_body: "x".repeat(5000) }).response_body).toBeTruthy();
    expect(validateDef({ ...w, history: 5 }).history).toBeTruthy();
    expect(validateDef({ ...w, max_body_kb: 0 }).max_body_kb).toBeTruthy();
  });
});

describe("state words", () => {
  it("a saved service with no runtime is stopped, never running", () => {
    expect(stateOf(undefined)).toBe("stopped");
    expect(stateTone("stopped")).toBe("neutral");
    expect(stateTone("running")).toBe("success");
    expect(stateTone("failed")).toBe("danger");
  });
  it("shows the live address only while running", () => {
    const d = emptyDef("webhook_receiver");
    expect(bindText(d, undefined)).toBe("127.0.0.1:auto");
    expect(bindText(d, running())).toBe("127.0.0.1:8080");
    expect(bindText({ ...d, port: 9000 }, running({ status: { state: "stopped" } }))).toBe("127.0.0.1:9000");
  });
  it("carries the failure reason", () => {
    expect(failureText(running({ status: { state: "failed", message: "Port 80 is already used." } }))).toBe("Port 80 is already used.");
    expect(failureText(running())).toBeNull();
  });
  it("uptime and time left", () => {
    expect(uptimeText(null, 10)).toBe("");
    expect(uptimeText(0, 59_000)).toBe("59s");
    expect(uptimeText(0, 125_000)).toBe("2m 5s");
    expect(uptimeText(0, 3_700_000)).toBe("1h 1m");
    expect(remainingText(null, 0)).toBeNull();
    expect(remainingText(30_000, 0)).toBe("30s left");
    expect(remainingText(600_000, 0)).toBe("10 min left");
  });
  it("opens the endpoint for a receiver and the root for files", () => {
    expect(openUrl(emptyDef("webhook_receiver"), running())).toBe("http://127.0.0.1:8080/webhook");
    expect(openUrl(emptyDef("http_file_server"), running())).toBe("http://127.0.0.1:8080/");
    expect(openUrl(emptyDef("http_file_server"), undefined)).toBeNull();
    expect(entryTone(200)).toBe("success");
    expect(entryTone(413)).toBe("warning");
    expect(entryTone(500)).toBe("danger");
  });
});

import { EXPIRY_CHOICES, portOf, reviewPoints, tunnelTemplate } from "$lib/localservices";

describe("sharing through an SSH tunnel", () => {
  it("builds a remote forward for the running port, and nothing when it is not running", () => {
    const d = emptyDef("http_file_server");
    expect(tunnelTemplate(d, undefined, "h1")).toBeNull();
    const t = tunnelTemplate(d, running({ address: "127.0.0.1:43210" }), "h1")!;
    expect(t.kind).toBe("remote");
    expect(t).toMatchObject({ host_id: "h1", bind_addr: "127.0.0.1", bind_port: 43210, dest_host: "127.0.0.1", dest_port: 43210, auto_start: false });
    expect(portOf(running({ address: "[::1]:9000" }))).toBe(9000);
    expect(portOf(undefined)).toBeNull();
  });
});

describe("the review", () => {
  it("says it is local-only, read-only, and does not start by itself", () => {
    const text = reviewPoints({ ...emptyDef("http_file_server"), directory: "/srv/x" } as LocalServiceDef).join("\n");
    expect(text).toContain("on this computer only");
    expect(text).toContain("read-only");
    expect(text).toContain("does not start by itself");
    expect(text).toContain("dot");
  });
  it("tells a webhook owner what is kept and that outside services can't reach it", () => {
    const w = emptyDef("webhook_receiver");
    const off = reviewPoints(w).join("\n");
    expect(off).toContain("not the body");
    expect(off).toContain("cannot reach an address on this computer");
    expect(off).toContain("never runs anything");
    const on = reviewPoints({ ...w, capture_body: true } as LocalServiceDef).join("\n");
    expect(on).toContain("preview of each request body");
  });
  it("mentions expiry, and offers a way to have none", () => {
    expect(reviewPoints({ ...emptyDef("webhook_receiver"), expire_minutes: 1 }).join("\n")).toContain("after 1 minute.");
    expect(reviewPoints({ ...emptyDef("webhook_receiver"), expire_minutes: null }).join("\n")).toContain("until you stop it");
    expect(EXPIRY_CHOICES.some((c) => c.minutes === null)).toBe(true);
  });
});
