/**
 * Small fixtures shared by the tests of the row editor and the field cells:
 * a column definition with a derived label, and a write that succeeds.
 */
import type { ColumnDef } from "../lib/api";
import type { FieldWrite } from "../state/detail";

/** A column `key` of `kind`, labelled with the key capitalised and optional unless `extra` says otherwise. */
export const column = (key: string, kind: ColumnDef["kind"], extra: Partial<ColumnDef> = {}): ColumnDef => ({
  key,
  label: key.charAt(0).toUpperCase() + key.slice(1),
  kind,
  required: false,
  ...extra,
});

/** A write or clear the backend accepted. */
export const ok = (): Promise<FieldWrite> => Promise.resolve({ ok: true });
