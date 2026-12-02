/**
 * Where the browser flow tests write their screenshots: `app/ui/e2e-output/`
 * (git-ignored). Review shots go at the top, failure shots under `failed/`.
 *
 * @module
 */
import { mkdir, rm } from "node:fs/promises";
import { fileURLToPath } from "node:url";

/** The output folder, with a trailing slash. */
export const OUTPUT_DIR = fileURLToPath(new URL("../e2e-output/", import.meta.url));

/** Empty the output folder, so it holds only the shots of the current run. */
export async function resetOutputDir() {
  await rm(OUTPUT_DIR, { recursive: true, force: true });
  await mkdir(OUTPUT_DIR, { recursive: true });
}
