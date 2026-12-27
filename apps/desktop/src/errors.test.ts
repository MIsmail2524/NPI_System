import { describe, expect, it } from "vitest";
import { friendly } from "./toast";

describe("error messages people can act on", () => {
  it("shows the server's own words without the technical prefix", () => {
    expect(friendly("conflict: a quotation that is billed cannot become open")).toBe("A quotation that is billed cannot become open");
    expect(friendly("Error: invalid request: valid for 1 to 90 days")).toBe("Valid for 1 to 90 days");
  });
  it("explains network, sign-out, permission and server problems", () => {
    expect(friendly("network: error sending request")).toMatch(/Cannot reach the server/);
    expect(friendly("You have been signed out. Sign in again; nothing you saved is lost.")).toMatch(/signed out/);
    expect(friendly("server error 403: forbidden")).toMatch(/not allowed/);
    expect(friendly("not found")).toMatch(/Not found/);
    expect(friendly("internal error")).toMatch(/went wrong on the server/);
    expect(friendly("too many tries; wait a minute and try again")).toMatch(/Wait a minute/);
  });
  it("never shows raw codes for these", () => {
    for (const raw of ["server error 500: internal", "server error 404: not_found"]) {
      expect(friendly(raw)).not.toMatch(/server error/);
    }
  });
});
