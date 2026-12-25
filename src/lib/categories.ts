import type { CategoryDefinition } from "@/lib/types/domain";

export const BUILTIN_CATEGORIES: CategoryDefinition[] = [
  { id: "receipts", label: "Receipts & Warranty" },
  { id: "documents", label: "Documents" },
  { id: "study", label: "Study & Reference" },
  { id: "housing", label: "Housing & Listings" },
  { id: "notes", label: "Notes" },
  { id: "links", label: "Saved Links" },
  { id: "uncategorized", label: "Uncategorized" },
];
