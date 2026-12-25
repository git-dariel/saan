import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import App from "./App";
import { MockOrganizerService } from "@/lib/services/mockOrganizerService";
import type { BatchProgressSnapshot } from "@/lib/types/domain";

describe("Phase 02–07 UX, capture, search, library, and details integration", () => {
  it("shows desktop runtime notice when opened outside Tauri without injected service", () => {
    render(<App />);
    expect(
      screen.getByText(/requires the Tauri desktop runtime/i),
    ).toBeInTheDocument();
  });

  it("shows Welcome screen without account, displays local prerequisites with Tesseract install button, and allows starting with empty library", async () => {
    const user = userEvent.setup();
    render(<App service={new MockOrganizerService()} />);

    expect(
      await screen.findByText(/Local-only · No account required/i),
    ).toBeInTheDocument();

    expect(
      await screen.findByText(/Local prerequisites \(offline text reading\)/i),
    ).toBeInTheDocument();

    await user.click(
      await screen.findByRole("button", { name: /Install Tesseract OCR/i }),
    );
    expect(
      await screen.findByText(/Local Tesseract OCR installed successfully/i),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /Start with empty library/i }),
    );

    expect(
      await screen.findByRole("heading", { name: "Home" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Your library is empty/i)).toBeInTheDocument();
  });

  it("supports Ctrl+K search, opens Details with match reasons, edits title/category/tags, and removes item", async () => {
    const user = userEvent.setup();
    render(
      <App service={new MockOrganizerService({ onboardingCompleted: true })} />,
    );

    await screen.findByRole("heading", { name: "Home" });
    await user.keyboard("{Control>}k{/Control}");

    const searchInput = await screen.findByRole("searchbox", {
      name: /Search saved items/i,
    });
    expect(searchInput).toHaveFocus();

    await user.type(searchInput, "resibo");
    const resultBtn = await screen.findByText(
      /Laptop warranty receipt — Northstar Electronics/i,
    );
    await user.click(resultBtn);

    // Match reasons, safe image preview, and literal fields shown in Details.
    expect(await screen.findByText(/Why it matched:/i)).toBeInTheDocument();
    expect(
      await screen.findByAltText(
        /Preview of Laptop warranty receipt — Northstar Electronics/i,
      ),
    ).toBeInTheDocument();
    expect(await screen.findByText("PHP 42,500.00")).toBeInTheDocument();

    // Edit display title + add manual tag.
    const titleInput = screen.getByLabelText(/Display title/i);
    await user.clear(titleInput);
    await user.type(titleInput, "WorkBook 14 Proof");
    await user.click(screen.getByRole("button", { name: "Save title" }));
    expect(
      await screen.findByText(/Display title saved and search index updated/i),
    ).toBeInTheDocument();

    await user.type(
      screen.getByRole("textbox", { name: /Add tag/i }),
      "warranty-claim",
    );
    await user.click(screen.getByRole("button", { name: "Add tag" }));
    expect(await screen.findByText("#warranty-claim")).toBeInTheDocument();

    // Override category and confirm removal dialog.
    const catSelect = screen.getByLabelText(/Category/i);
    await user.selectOptions(catSelect, "documents");
    expect(await screen.findByText(/Category updated/i)).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /Remove from library/i }),
    );
    expect(
      await screen.findByRole("dialog", { name: /Remove from library\?/i }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Remove item" }));
    expect(
      await screen.findByRole("heading", { name: "Library" }),
    ).toBeInTheDocument();
  });

  it("supports folder preview with duplicates/exclusions, confirm import, retry, and pasting note/link", async () => {
    const user = userEvent.setup();
    render(
      <App service={new MockOrganizerService({ onboardingCompleted: true })} />,
    );

    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getByRole("button", { name: "Add item" }));

    expect(
      await screen.findByRole("heading", { name: "Add items" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Choose folder/i }));

    expect(
      await screen.findByText(/Import preview: 4 supported files/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/1 exact duplicate/i)).toBeInTheDocument();
    expect(screen.getByText(/Symlink skipped for safety/i)).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /Confirm import \(3 files\)/i }),
    );

    expect(
      await screen.findByText(/Import progress: 2 of 3 finished/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Retry failed/i }));
    expect(
      await screen.findByText(/Import progress: 3 of 3 finished/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: /Paste Note/i }));
    await user.type(
      screen.getByLabelText(/Note text/i),
      "Router admin reset PIN: sample-1234",
    );
    await user.click(screen.getByRole("button", { name: "Save note" }));
    expect(
      await screen.findByText(/Note saved to your local library/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: /Save Link/i }));
    await user.type(
      screen.getByLabelText(/Link URL/i),
      "https://example.invalid/offline-saved-link",
    );
    await user.click(screen.getByRole("button", { name: "Save link" }));
    expect(
      await screen.findByText(/no network fetch performed/i),
    ).toBeInTheDocument();
  });

  it("supports paginated Library filtering, Settings theme switch, rebuild search index, and export confirmation", async () => {
    const user = userEvent.setup();
    render(
      <App service={new MockOrganizerService({ onboardingCompleted: true })} />,
    );

    await screen.findByRole("heading", { name: "Home" });
    await user.click(screen.getAllByRole("button", { name: /Library/i })[0]!);

    await screen.findByRole("heading", { name: "Library" });
    await user.selectOptions(screen.getByLabelText("Type"), "pdf");
    await waitFor(() => {
      expect(
        screen.getByText(/Resume 2026 — Alex Rivera/i),
      ).toBeInTheDocument();
    });

    await user.click(screen.getAllByRole("button", { name: /Settings/i })[0]!);
    await screen.findByRole("heading", { name: "Settings" });
    await user.click(screen.getByRole("radio", { name: "Dark" }));
    expect(document.documentElement.dataset.theme).toBe("dark");

    await user.click(
      screen.getByRole("button", { name: /Diagnostics & index maintenance/i }),
    );
    await user.click(
      screen.getByRole("button", { name: /Rebuild search index/i }),
    );
    expect(
      await screen.findByText(/Search index rebuilt cleanly/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Export library/i }));
    expect(
      await screen.findByRole("dialog", {
        name: /Export unencrypted backup\?/i,
      }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: /Understand & export ZIP/i }),
    );
    expect(
      await screen.findByText(/Exported unencrypted portable backup v1/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Import backup/i }));
    expect(
      await screen.findByRole("dialog", {
        name: /Import backup into a new library/i,
      }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: /Choose ZIP & restore/i }),
    );
    expect(
      await screen.findByText(/Existing live library was not modified/i),
    ).toBeInTheDocument();
  });

  it("keeps background OCR progress visible across page switches without resetting when leaving Library", async () => {
    const user = userEvent.setup();
    const mock = new MockOrganizerService({ onboardingCompleted: true });
    const capturedListeners: Array<(snap: BatchProgressSnapshot) => void> = [];
    const origSubscribe = mock.subscribeBatchProgress.bind(mock);
    mock.subscribeBatchProgress = async (listener) => {
      capturedListeners.push(listener);
      return origSubscribe(listener);
    };
    mock.getOcrStatus = async () => ({
      engineAvailable: true,
      engineSource: "windows-system",
      tessdataAvailable: true,
      availableLanguages: ["eng"],
      pdfRasterizerAvailable: false,
    });
    mock.reprocessIncompleteItems = async () => ({
      batchId: "ocr-batch-live",
      createdAt: new Date().toISOString(),
      cancelled: false,
      totalCount: 10,
      queuedCount: 7,
      processingCount: 1,
      readyCount: 2,
      partialCount: 0,
      failedCount: 0,
      cancelledCount: 0,
      items: [],
    });

    render(<App service={mock} />);
    await screen.findByRole("heading", { name: "Home" });

    // Go to Library and start background OCR reprocessing.
    await user.click(screen.getAllByRole("button", { name: /Library/i })[0]!);
    await screen.findByRole("heading", { name: "Library" });
    await user.click(
      await screen.findByRole("button", {
        name: /Reprocess partial \/ failed items/i,
      }),
    );

    expect(
      await screen.findByText(
        /Background OCR \/ indexing: 2 of 10 \(2 ready\)/i,
      ),
    ).toBeInTheDocument();

    // Navigate away to Settings and verify progress bar stays mounted and receives live updates.
    await user.click(screen.getAllByRole("button", { name: /Settings/i })[0]!);
    await screen.findByRole("heading", { name: "Settings" });
    expect(
      screen.getByText(/Background OCR \/ indexing: 2 of 10 \(2 ready\)/i),
    ).toBeInTheDocument();

    act(() => {
      for (const listener of capturedListeners) {
        listener({
          batchId: "ocr-batch-live",
          createdAt: new Date().toISOString(),
          cancelled: false,
          totalCount: 10,
          queuedCount: 3,
          processingCount: 1,
          readyCount: 6,
          partialCount: 0,
          failedCount: 0,
          cancelledCount: 0,
          items: [],
        });
      }
    });

    expect(
      await screen.findByText(
        /Background OCR \/ indexing: 6 of 10 \(6 ready\)/i,
      ),
    ).toBeInTheDocument();

    // Navigate back to Library and verify live progress card is still there (6 of 10).
    await user.click(screen.getAllByRole("button", { name: /Library/i })[0]!);
    await screen.findByRole("heading", { name: "Library" });
    expect(
      await screen.findByText(
        /Background OCR reprocessing: 6 of 10 items processed \(6 ready\)/i,
      ),
    ).toBeInTheDocument();
  });

  it("displays exact full-library total and category counts on Home even when recent items are truncated", async () => {
    const mock = new MockOrganizerService({ onboardingCompleted: true });
    // Simulate a library with 245 items where listItems() only returns the latest 2 items
    // (none of which are in `receipts` or `study`).
    mock.listItems = async () => [];
    mock.getLibraryCounts = async () => ({
      totalCount: 245,
      categoryCounts: {
        receipts: 4,
        documents: 19,
        study: 12,
        housing: 2,
        notes: 5,
        links: 3,
      },
    });

    render(<App service={mock} />);
    await screen.findByRole("heading", { name: "Home" });

    expect(
      await screen.findByRole("button", { name: /Receipts & Warranty\s*4/i }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Study & Reference\s*12/i }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /View all \(245\)/i }),
    ).toBeInTheDocument();
    expect(
      screen.getAllByRole("button", { name: /Library\s*245/i })[0],
    ).toBeInTheDocument();
  });
});
