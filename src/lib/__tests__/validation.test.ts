import { describe, it, expect } from "vitest";
import {
  clampNumericValue,
  isNumericInputAllowed,
  isValidApiUrl,
  parseNumericInput,
  validateNumericValue,
  validateProvider,
} from "../validation";

describe("isValidApiUrl", () => {
  it("accepts valid https URL", () => {
    expect(isValidApiUrl("https://api.example.com/v1")).toBe(true);
  });

  it("accepts valid http URL", () => {
    expect(isValidApiUrl("http://localhost:8080")).toBe(true);
  });

  it("accepts https URL with path and query", () => {
    expect(isValidApiUrl("https://api.openai.com/v1/chat/completions?timeout=30")).toBe(true);
  });

  it("rejects invalid URL", () => {
    expect(isValidApiUrl("not-a-url")).toBe(false);
  });

  it("rejects empty string", () => {
    expect(isValidApiUrl("")).toBe(false);
  });

  it("rejects ftp protocol", () => {
    expect(isValidApiUrl("ftp://files.example.com")).toBe(false);
  });

  it("rejects file protocol", () => {
    expect(isValidApiUrl("file:///etc/passwd")).toBe(false);
  });

  it("rejects URL without protocol", () => {
    expect(isValidApiUrl("api.example.com/v1")).toBe(false);
  });
});

describe("validateProvider", () => {
  it("returns errors for empty provider", () => {
    const errors = validateProvider({});
    expect(errors).toContain("Name is required");
    expect(errors).toContain("API URL is required");
    expect(errors).toContain("At least one model is required");
  });

  it("returns no errors for valid provider", () => {
    const errors = validateProvider({
      name: "Test Provider",
      api_url: "https://api.test.com/v1",
      models: [{ id: "model1", name: "Model 1" }],
    });
    expect(errors).toHaveLength(0);
  });

  it("returns error for empty name", () => {
    const errors = validateProvider({
      name: "   ",
      api_url: "https://api.test.com",
      models: [{ id: "model1", name: "Model 1" }],
    });
    expect(errors).toContain("Name is required");
  });

  it("returns error for invalid URL", () => {
    const errors = validateProvider({
      name: "Test",
      api_url: "not-a-valid-url",
      models: [{ id: "model1", name: "Model 1" }],
    });
    expect(errors).toContain("API URL must be a valid HTTP/HTTPS URL");
  });

  it("returns error for empty models array", () => {
    const errors = validateProvider({
      name: "Test",
      api_url: "https://api.test.com",
      models: [],
    });
    expect(errors).toContain("At least one model is required");
  });

  it("accepts http URL for local development", () => {
    const errors = validateProvider({
      name: "Local Provider",
      api_url: "http://localhost:8080/v1",
      models: [{ id: "local-model", name: "Local Model" }],
    });
    expect(errors).toHaveLength(0);
  });
});

describe("numeric rule validation", () => {
  it("allows zero as a sentinel only when allowZero is set", () => {
    expect(validateNumericValue(0, { min: 5, max: 10, allowZero: true })).toBeNull();
    expect(validateNumericValue(0, { min: 5, max: 10 })).toBe("range");
  });

  it("reports range errors for normal bounds", () => {
    expect(validateNumericValue(5, { min: 0, max: 10 })).toBeNull();
    expect(validateNumericValue(11, { min: 0, max: 10 })).toBe("range");
    expect(validateNumericValue(-1, { min: 0, max: 10 })).toBe("range");
  });

  it("uses friendly too_large/too_small only when wideBounds is explicit", () => {
    const wide = { min: 1, max: 4294967295, wideBounds: true };
    expect(validateNumericValue(4294967296, wide)).toBe("too_large");
    expect(validateNumericValue(4294967295, wide)).toBeNull();
    // A large max alone no longer changes the error kind.
    expect(validateNumericValue(4294967296, { min: 1, max: 4294967295 })).toBe(
      "range"
    );
    const lower = { min: 10, max: 100, wideBounds: true };
    expect(validateNumericValue(5, lower)).toBe("too_small");
    expect(validateNumericValue(1000, lower)).toBe("too_large");
  });

  it("validates signed input prefixes and clamps values", () => {
    expect(isNumericInputAllowed("-12", true)).toBe(true);
    expect(isNumericInputAllowed("-", true)).toBe(true);
    expect(isNumericInputAllowed("-12", false)).toBe(false);
    expect(parseNumericInput(" -42 ")).toBe(-42);
    expect(parseNumericInput("-")).toBeNull();
    expect(clampNumericValue(-50, { min: 0, max: 10 })).toBe(0);
    expect(clampNumericValue(50, { min: 0, max: 10 })).toBe(10);
  });
});
