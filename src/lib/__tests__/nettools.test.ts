import { describe, expect, it } from "vitest";
import { certExpiryText, certTone, dnsSummary, formatBytes, hostProblem, parseHeaders, parseQuery, portProblem, resultText, statusTone, tcpSummary, tlsVerdict, urlProblem } from "$lib/nettools";
import type { DnsResult, TlsOut } from "$lib/types";

describe("input checks", () => {
  it("accepts hosts and refuses URLs, paths and spaces", () => {
    for (const ok of ["example.com", "10.0.0.1", "::1", "my_host"]) expect(hostProblem(ok)).toBeNull();
    for (const bad of ["", "  ", "http://x", "a b", "x/y", "-x", "a@b", "x?y"]) expect(hostProblem(bad), bad).not.toBeNull();
  });
  it("checks ports", () => {
    expect(portProblem(443)).toBeNull();
    expect(portProblem(0)).not.toBeNull();
    expect(portProblem(0, true)).toBeNull();
    expect(portProblem(65536)).not.toBeNull();
    expect(portProblem("80")).toBeNull();
    expect(portProblem("x")).not.toBeNull();
  });
  it("reads headers and says which line is wrong", () => {
    expect(parseHeaders("Accept: text/html\nX-A:b: c\n\n")).toEqual({ pairs: [["Accept", "text/html"], ["X-A", "b: c"]], error: null });
    expect(parseHeaders("Accept: x\nnonsense").error).toBe('Line 2 is not "Name: value".');
    expect(parseHeaders("bad name: x").error).not.toBeNull();
  });
  it("reads query lines", () => {
    expect(parseQuery("a=1\nflag\nb = x=y").pairs).toEqual([["a", "1"], ["flag", ""], ["b", "x=y"]]);
  });
  it("wants http(s) without credentials in the address", () => {
    expect(urlProblem("https://example.com/a?b=1")).toBeNull();
    expect(urlProblem("ftp://x")).not.toBeNull();
    expect(urlProblem("https://user:pw@example.com")).not.toBeNull();
    expect(urlProblem("http://")).not.toBeNull();
  });
});

describe("words for results", () => {
  it("formats sizes", () => {
    expect(formatBytes(12)).toBe("12 B");
    expect(formatBytes(2048)).toBe("2.0 KiB");
    expect(formatBytes(5 * 1024 * 1024, true)).toBe("at least 5.0 MiB");
  });
  it("tones", () => {
    expect(statusTone(204)).toBe("success");
    expect(statusTone(301)).toBe("neutral");
    expect(statusTone(404)).toBe("warning");
    expect(statusTone(502)).toBe("danger");
    expect(certTone(-1)).toBe("danger");
    expect(certTone(5)).toBe("warning");
    expect(certTone(90)).toBe("success");
    expect(certTone(null)).toBe("neutral");
    expect(certExpiryText(-3)).toBe("expired 3 days ago");
    expect(certExpiryText(1)).toBe("1 day left");
  });
  it("does not call an untrusted certificate trusted", () => {
    const base: TlsOut = { host: "h", port: 443, verified: false, verify_error: "unknown issuer", protocol: "TLSv1.3", cipher: null, chain: [], error: null };
    const v = tlsVerdict(base);
    expect(v.tone).toBe("danger");
    expect(v.text).toContain("Not trusted");
    expect(tlsVerdict({ ...base, verified: true, verify_error: null }).tone).toBe("success");
    expect(tlsVerdict({ ...base, error: "refused" }).text).toBe("refused");
  });
  it("tcp success is not application health", () => {
    expect(tcpSummary({ host: "h", port: 1, addresses: [], connected_to: "1.2.3.4:1", connect_ms: 4, error: null })).toContain("not that the service works");
  });
  it("summarises dns", () => {
    const r: DnsResult = { name: "a.b", record_type: "MX", status: "no_records", records: [], resolvers: [], ms: 1, error: null };
    expect(dnsSummary(r)).toBe("a.b exists but has no MX records");
    expect(dnsSummary({ ...r, status: "not_found" })).toBe("a.b does not exist");
  });
  it("copies a result as text", () => {
    const t = resultText("ports", { address: "127.0.0.1", port: 80, state: "in_use", detail: "Port 80 is already used by another program." });
    expect(t).toBe("127.0.0.1:80: Already in use. Port 80 is already used by another program.");
  });
});
