import { describe, expect, it } from "vitest";
import { formatMinor } from "./api";

describe("formatMinor", () => {
  it("keeps zero at normal currency precision", () => {
    expect(formatMinor(0, "USD")).toContain("0.00");
  });

  it("does not hide non-zero sub-cent spend", () => {
    expect(formatMinor(0.000000001, "USD")).toContain("0.00000000001");
    expect(formatMinor(0.00372, "USD")).toContain("0.0000372");
    expect(formatMinor(0.01, "USD")).toContain("0.0001");
    expect(formatMinor(0.1, "USD")).toContain("0.001");
  });

  it("uses standard currency precision for cent-scale spend", () => {
    expect(formatMinor(1, "USD")).toContain("0.01");
    expect(formatMinor(125, "USD")).toContain("1.25");
  });
});
