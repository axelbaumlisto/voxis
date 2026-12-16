/**
 * Tests for the export-only ProfileShare card (Advanced & About).
 */
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";

const exportProfileFileMock = vi.fn();

vi.mock("../../../lib/commands", () => ({
  exportProfileFile: (...a: unknown[]) => exportProfileFileMock(...a),
}));

import ProfileShare from "../ProfileShare";
import en from "../../../i18n/locales/en.json";

function setPlatform(platform: string) {
  Object.defineProperty(navigator, "platform", {
    value: platform,
    configurable: true,
  });
}

beforeEach(() => {
  exportProfileFileMock.mockReset().mockResolvedValue({ passphrase: null });
});

afterEach(() => setPlatform(""));

describe("ProfileShare (export-only)", () => {
  it("renders an export-only form with an OS-aware placeholder", () => {
    setPlatform("Linux x86_64");
    const { rerender } = render(<ProfileShare label="Export profile" />);
    const input = screen.getByTestId("profile-share-export-path") as HTMLInputElement;
    expect(input.placeholder).toBe("~/Desktop/voxis-profile.vxp");
    expect(screen.queryByTestId("profile-share-start-button")).toBeNull();
    expect(screen.queryByTestId("profile-share-qr")).toBeNull();

    setPlatform("Win32");
    rerender(<ProfileShare label="Export profile" />);
    expect(
      (screen.getByTestId("profile-share-export-path") as HTMLInputElement).placeholder
    ).toBe("C:\\Users\\you\\Desktop\\voxis-profile.vxp");
  });

  it("validates a blank destination path with a localized error", async () => {
    render(<ProfileShare label="Export profile" />);
    fireEvent.click(screen.getByTestId("profile-share-export-button"));
    const error = await screen.findByTestId("profile-share-export-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveTextContent(en.settings.profileExportPathRequired);
    expect(exportProfileFileMock).not.toHaveBeenCalled();
  });

  it("shows loading while exporting and success after completion", async () => {
    let resolve!: (value: { passphrase: string | null }) => void;
    exportProfileFileMock.mockReturnValue(
      new Promise((r) => {
        resolve = r;
      })
    );
    render(<ProfileShare label="Export profile" />);
    fireEvent.change(screen.getByTestId("profile-share-export-path"), {
      target: { value: "/tmp/voxis-profile.vxp" },
    });
    fireEvent.click(screen.getByTestId("profile-share-export-button"));
    await waitFor(() =>
      expect(screen.getByTestId("profile-share-export-button")).toHaveTextContent(
        en.settings.exporting
      )
    );
    expect(screen.getByTestId("profile-share-export-button")).toBeDisabled();

    resolve({ passphrase: null });
    await waitFor(() =>
      expect(screen.getByTestId("profile-share-export-success")).toHaveTextContent(
        en.settings.profileExportSuccess
      )
    );
    expect(exportProfileFileMock).toHaveBeenCalledWith("/tmp/voxis-profile.vxp", null);
  });

  it("reveals the generated passphrase once and offers copy", async () => {
    exportProfileFileMock.mockResolvedValue({ passphrase: "one two three four five six" });
    render(<ProfileShare label="Export profile" />);
    fireEvent.change(screen.getByTestId("profile-share-export-path"), {
      target: { value: "/tmp/voxis-profile.vxp" },
    });
    fireEvent.click(screen.getByTestId("profile-share-export-button"));
    const value = await screen.findByTestId("profile-share-export-passphrase-value");
    expect(value.textContent).toBe("one two three four five six");
    fireEvent.click(screen.getByTestId("profile-share-copy-passphrase"));
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(
      "one two three four five six"
    );
  });

  it("does not reveal anything for a caller-supplied passphrase", async () => {
    render(<ProfileShare label="Export profile" />);
    fireEvent.change(screen.getByTestId("profile-share-export-path"), {
      target: { value: "/tmp/voxis-profile.vxp" },
    });
    fireEvent.change(screen.getByTestId("profile-share-export-passphrase"), {
      target: { value: "my own words" },
    });
    fireEvent.click(screen.getByTestId("profile-share-export-button"));
    await waitFor(() =>
      expect(exportProfileFileMock).toHaveBeenCalledWith("/tmp/voxis-profile.vxp", "my own words")
    );
    expect(screen.queryByTestId("profile-share-export-passphrase-reveal")).toBeNull();
  });

  it("shows a localized error when export fails", async () => {
    exportProfileFileMock.mockRejectedValue(new Error("failed to write profile file"));
    render(<ProfileShare label="Export profile" />);
    fireEvent.change(screen.getByTestId("profile-share-export-path"), {
      target: { value: "/tmp/voxis-profile.vxp" },
    });
    fireEvent.click(screen.getByTestId("profile-share-export-button"));
    const error = await screen.findByTestId("profile-share-export-error");
    expect(error).toHaveTextContent(en.settings.profileExportError);
    expect(error.textContent).not.toContain("/tmp/");
  });
});
