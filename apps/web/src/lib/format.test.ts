import { describe, expect, it } from "vitest";
import { formatDuration, formatPaise, maskPhone } from "./format";

describe("format", () => {
  it("formats paise with Indian grouping", () => {
    expect(formatPaise(124000)).toBe("₹1,240");
    expect(formatPaise(12000000)).toBe("₹1,20,000");
    expect(formatPaise(12050)).toBe("₹120.50");
    expect(formatPaise(-5000)).toBe("-₹50");
  });
  it("masks Indian phones", () => {
    expect(maskPhone("+919876543210")).toBe("+91 98•••••210");
  });
  it("formats durations", () => {
    expect(formatDuration(75)).toBe("1:15");
    expect(formatDuration(0)).toBe("0:00");
  });
});
