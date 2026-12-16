import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";

const exportDiagnosticsMock = vi.fn();
const openMock = vi.fn();

vi.mock("../../../lib/commands", () => ({
  exportDiagnostics: (...a: unknown[]) => exportDiagnosticsMock(...a),
}));
vi.mock("@tauri-apps/plugin-shell", () => ({
  open: (...a: unknown[]) => openMock(...a),
}));

import ExportDiagnostics from "../ExportDiagnostics";
import en from "../../../i18n/locales/en.json";

beforeEach(() => {
  exportDiagnosticsMock.mockReset();
  openMock.mockReset().mockResolvedValue(undefined);
});

describe("ExportDiagnostics", () => {
  it("shows loading, then a localized success without rendering the raw path", async () => {
    let resolve!: (path: string) => void;
    exportDiagnosticsMock.mockReturnValue(
      new Promise<string>((r) => {
        resolve = r;
      })
    );
    render(<ExportDiagnostics label="Export Diagnostics" />);
    fireEvent.click(screen.getByTestId("export-diagnostics-button"));
    expect(screen.getByTestId("export-diagnostics-button")).toHaveTextContent(
      en.settings.exporting
    );
    expect(screen.getByTestId("export-diagnostics-button")).toBeDisabled();

    resolve("/Users/secret/diagnostics-export-1");
    const result = await screen.findByTestId("export-diagnostics-result");
    expect(result).toHaveAttribute("title", "/Users/secret/diagnostics-export-1");
    expect(result).toHaveTextContent(en.settings.exportDiagnosticsSuccess);
    expect(result.textContent).not.toContain("/Users/secret");
    expect(result.textContent).not.toContain("diagnostics-export-1");
  });

  it("copies the path and reveals it in the folder", async () => {
    exportDiagnosticsMock.mockResolvedValue("/tmp/diag-1");
    render(<ExportDiagnostics label="Export Diagnostics" />);
    fireEvent.click(screen.getByTestId("export-diagnostics-button"));
    await screen.findByTestId("export-diagnostics-result");
    fireEvent.click(screen.getByTestId("export-diagnostics-copy"));
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith("/tmp/diag-1");
    fireEvent.click(screen.getByTestId("export-diagnostics-reveal"));
    expect(openMock).toHaveBeenCalledWith("/tmp/diag-1");
  });

  it("shows a localized error on failure", async () => {
    exportDiagnosticsMock.mockRejectedValue(
      new Error(
        JSON.stringify({
          code: "diagnostics_export",
          detail: "failed to write /Users/secret/logs",
        })
      )
    );
    render(<ExportDiagnostics label="Export Diagnostics" />);
    fireEvent.click(screen.getByTestId("export-diagnostics-button"));
    const error = await screen.findByTestId("export-diagnostics-error");
    expect(error).toHaveTextContent(en.errors.diagnostics_export);
    expect(error.textContent).not.toContain("/Users/secret");
  });
});
