import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";

const checkForUpdateMock = vi.fn();
const getVersionMock = vi.fn();

vi.mock("../../../lib/commands", () => ({
  checkForUpdate: (...a: unknown[]) => checkForUpdateMock(...a),
}));
vi.mock("@tauri-apps/api/app", () => ({
  getVersion: (...a: unknown[]) => getVersionMock(...a),
}));

import UpdateNotice from "../UpdateNotice";
import en from "../../../i18n/locales/en.json";

beforeEach(() => {
  checkForUpdateMock.mockReset();
  getVersionMock.mockReset().mockResolvedValue("0.2.2");
});

describe("UpdateNotice", () => {
  it("shows the current version and does not auto-check on mount", async () => {
    render(<UpdateNotice label="Check for Updates" />);
    await waitFor(() => {
      expect(screen.getByTestId("app-version")).toHaveTextContent("0.2.2");
    });
    expect(checkForUpdateMock).not.toHaveBeenCalled();
    expect(screen.getByTestId("check-for-update-button")).toHaveTextContent(
      en.settings.checkForUpdate
    );
  });

  it("shows checking, then up-to-date", async () => {
    let resolve!: (value: unknown) => void;
    checkForUpdateMock.mockReturnValue(
      new Promise((r) => {
        resolve = r;
      })
    );
    render(<UpdateNotice label="Check for Updates" />);
    fireEvent.click(screen.getByTestId("check-for-update-button"));
    expect(screen.getByTestId("check-for-update-button")).toHaveTextContent(
      en.settings.updateChecking
    );
    expect(screen.getByTestId("check-for-update-button")).toBeDisabled();

    resolve({
      current_version: "0.2.2",
      latest_version: "0.2.2",
      update_available: false,
      release_url: "",
    });
    expect(await screen.findByTestId("check-for-update-result")).toHaveTextContent(
      "0.2.2"
    );
  });

  it("shows update available with a release link", async () => {
    checkForUpdateMock.mockResolvedValue({
      current_version: "0.2.2",
      latest_version: "0.3.0",
      update_available: true,
      release_url: "https://github.com/axelbaumlisto/voxis/releases/tag/v0.3.0",
    });
    render(<UpdateNotice label="Check for Updates" />);
    fireEvent.click(screen.getByTestId("check-for-update-button"));
    const result = await screen.findByTestId("check-for-update-result");
    expect(result).toHaveTextContent("0.3.0");
    expect(result.querySelector("a")?.getAttribute("href")).toContain("v0.3.0");
  });

  it("shows a localized error without blaming the network", async () => {
    checkForUpdateMock.mockRejectedValue(new Error("failed to reach GitHub: network error"));
    render(<UpdateNotice label="Check for Updates" />);
    fireEvent.click(screen.getByTestId("check-for-update-button"));
    const error = await screen.findByTestId("check-for-update-error");
    expect(error).toHaveTextContent(en.settings.updateCheckFailed);
    expect(error.textContent?.toLowerCase()).not.toMatch(/network|internet|connection/);
  });
});
