import { describe, expect, it } from "vitest";
import {
  acceleratorFromEvent,
  azureVoiceName,
  deliveryLabel,
  formatBytes,
  formatMs,
  formatSpeed,
  keycaps,
} from "./format";

const ev = (key: string, code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
  key,
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("acceleratorFromEvent", () => {
  it("builds canonical accelerators from physical keys", () => {
    expect(acceleratorFromEvent(ev("r", "KeyR", { ctrlKey: true, altKey: true }))).toBe("Ctrl+Alt+R");
    // Shift changes e.key but not e.code
    expect(acceleratorFromEvent(ev("R", "KeyR", { ctrlKey: true, altKey: true, shiftKey: true }))).toBe(
      "Ctrl+Alt+Shift+R",
    );
    expect(acceleratorFromEvent(ev("=", "Equal", { ctrlKey: true, altKey: true }))).toBe("Ctrl+Alt+Equal");
    expect(acceleratorFromEvent(ev("F9", "F9"))).toBe("F9");
  });

  it("waits while only modifiers are held", () => {
    expect(acceleratorFromEvent(ev("Control", "ControlLeft", { ctrlKey: true }))).toBeNull();
    expect(acceleratorFromEvent(ev("Alt", "AltLeft", { altKey: true }))).toBeNull();
  });
});

describe("formatting", () => {
  it("formats sizes, speeds and durations", () => {
    expect(formatBytes(349_886_476)).toBe("334 MB");
    expect(formatBytes(0)).toBe("0 MB");
    expect(formatSpeed(1)).toBe("1.0×");
    expect(formatSpeed(1.25)).toBe("1.25×");
    expect(formatMs(850.4)).toBe("850 ms");
    expect(formatMs(2412)).toBe("2.41 s");
    expect(formatMs(null)).toBe("—");
  });

  it("labels deliveries and voices for people", () => {
    expect(deliveryLabel("natural")).toBe("Natural");
    expect(deliveryLabel("sad")).toBe("Sad");
    expect(deliveryLabel("customerservice")).toBe("Customer service");
    expect(deliveryLabel("narration-professional")).toBe("Narration (professional)");
    expect(azureVoiceName("en-US-AvaNeural")).toBe("Ava");
    expect(azureVoiceName("en-US-AvaMultilingualNeural")).toBe("Ava");
    expect(keycaps("Ctrl+Alt+Equal")).toEqual(["Ctrl", "Alt", "="]);
  });
});
