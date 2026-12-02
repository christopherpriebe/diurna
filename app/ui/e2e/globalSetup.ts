/**
 * Starts one Vite dev server for the whole browser suite (the demo exists only
 * in development) and hands its URL to the test files as `inject("baseUrl")`.
 *
 * @module
 */
import type { TestProject } from "vitest/node";
import { startDevServer } from "../scripts/shots/devServer.mjs";
import { resetOutputDir } from "./output.mjs";

declare module "vitest" {
  export interface ProvidedContext {
    /** The dev server's base URL, e.g. `http://127.0.0.1:41234`. */
    baseUrl: string;
  }
}

/**
 * Empty the output folder and start the dev server.
 *
 * @returns A teardown that stops the server.
 */
export default async function setup(project: TestProject): Promise<() => Promise<void>> {
  await resetOutputDir();
  const server = await startDevServer();
  project.provide("baseUrl", server.url);
  return () => server.close();
}
