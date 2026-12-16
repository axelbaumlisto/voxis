import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import fs from "node:fs";
import path from "node:path";
import ConfirmDialog from "../ConfirmDialog";

function renderDialog(overrides: Partial<React.ComponentProps<typeof ConfirmDialog>> = {}) {
  const onConfirm = vi.fn();
  const onCancel = vi.fn();
  const utils = render(
    <ConfirmDialog
      title="Delete item?"
      message="This cannot be undone."
      onConfirm={onConfirm}
      onCancel={onCancel}
      {...overrides}
    />
  );
  return { ...utils, onConfirm, onCancel };
}

describe("ConfirmDialog", () => {
  it("renders an accessible modal dialog labelled by title and message", () => {
    renderDialog();

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAttribute("aria-modal", "true");
    const titleId = dialog.getAttribute("aria-labelledby");
    const messageId = dialog.getAttribute("aria-describedby");
    expect(titleId).toBeTruthy();
    expect(messageId).toBeTruthy();
    expect(document.getElementById(titleId!)).toHaveTextContent("Delete item?");
    expect(document.getElementById(messageId!)).toHaveTextContent(
      "This cannot be undone."
    );
  });

  it("renders explicit Cancel and Delete buttons by default", () => {
    renderDialog();

    const dialog = screen.getByRole("dialog");
    const cancel = screen.getByRole("button", { name: "Cancel" });
    const confirm = screen.getByRole("button", { name: "Delete" });
    expect(dialog).toContainElement(cancel);
    expect(dialog).toContainElement(confirm);
    expect(confirm).toHaveClass("danger");
  });

  it("supports custom labels and variant", () => {
    renderDialog({ confirmLabel: "Discard", cancelLabel: "Keep", variant: "primary" });

    expect(screen.getByRole("button", { name: "Keep" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Discard" })).toHaveClass("primary");
  });

  it("disables the confirm action while confirmDisabled is true", () => {
    const { onConfirm } = renderDialog({ confirmDisabled: true });

    const confirm = screen.getByRole("button", { name: "Delete" });
    expect(confirm).toBeDisabled();
    fireEvent.click(confirm);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("focuses Cancel initially and calls onConfirm only on confirm click", () => {
    const { onConfirm, onCancel } = renderDialog();

    const cancel = screen.getByRole("button", { name: "Cancel" });
    const confirm = screen.getByRole("button", { name: "Delete" });
    expect(cancel).toHaveFocus();

    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("calls onCancel on Cancel click and does not confirm", () => {
    const { onConfirm, onCancel } = renderDialog();

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("cancels on Escape without confirming", () => {
    const { onConfirm, onCancel } = renderDialog();

    fireEvent.keyDown(document, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("traps Tab and Shift+Tab focus inside the dialog", () => {
    renderDialog();

    const cancel = screen.getByRole("button", { name: "Cancel" });
    const confirm = screen.getByRole("button", { name: "Delete" });
    expect(cancel).toHaveFocus();

    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(confirm).toHaveFocus();

    fireEvent.keyDown(document, { key: "Tab" });
    expect(cancel).toHaveFocus();

    confirm.focus();
    fireEvent.keyDown(document, { key: "Tab" });
    expect(cancel).toHaveFocus();
  });

  it("cancels when the overlay is clicked but not when the dialog is clicked", () => {
    const { onCancel } = renderDialog();

    fireEvent.click(screen.getByRole("dialog"));
    expect(onCancel).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("dialog").parentElement!);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("returns focus to the previously focused element on unmount", () => {
    const trigger = document.createElement("button");
    trigger.textContent = "Trigger";
    document.body.appendChild(trigger);
    trigger.focus();

    const { unmount } = renderDialog();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();

    unmount();
    expect(trigger).toHaveFocus();
    trigger.remove();
  });

  it("keeps production code free of window.confirm", () => {
    const srcDir = path.resolve(process.cwd(), "src");
    const offenders: string[] = [];

    const walk = (dir: string) => {
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          if (entry.name === "__tests__" || entry.name === "test") continue;
          walk(full);
        } else if (/\.(ts|tsx)$/.test(entry.name)) {
          const content = fs.readFileSync(full, "utf8");
          if (/\bwindow\.confirm\s*\(/.test(content)) {
            offenders.push(path.relative(srcDir, full));
          }
        }
      }
    };

    walk(srcDir);
    expect(offenders).toEqual([]);
  });
});
