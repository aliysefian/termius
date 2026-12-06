import { describe, expect, it } from "vitest";
import { bindExposure } from "$lib/tunnels";

describe("bindExposure", () => {
  it("treats loopback addresses as private", () => {
    for (const a of ["127.0.0.1", "127.0.0.5", "localhost", "LOCALHOST", "::1", "[::1]", " 127.0.0.1 "]) expect(bindExposure(a, false)).toBe("loopback");
  });
  it("warns for anything else a local listener could bind", () => {
    for (const a of ["0.0.0.0", "::", "192.168.1.5", "myhost.lan", ""]) expect(bindExposure(a, false)).toBe("network");
  });
  it("leaves a remote forward to the SSH server", () => {
    for (const a of ["", "*", "127.0.0.1", "0.0.0.0"]) expect(bindExposure(a, true)).toBe("server");
  });
});
