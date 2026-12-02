/**
 * Starts the Vite dev server programmatically on a free port. The preview
 * (`?demo`) exists only in development builds, so `vite preview` cannot serve it.
 *
 * @module
 */
import { createServer as createNetServer } from "node:net";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

/** The `app/ui` directory, where `vite.config.ts` lives. */
const ROOT = fileURLToPath(new URL("../..", import.meta.url));

/** A TCP port that was free a moment ago. */
function freePort() {
  return new Promise((resolve, reject) => {
    const probe = createNetServer();
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const address = probe.address();
      const port = typeof address === "object" && address ? address.port : 0;
      probe.close(() => resolve(port));
    });
  });
}

/**
 * Start the dev server with the project's own config, without file watching or
 * hot reload (nothing edits the sources while shots are taken).
 *
 * @returns {Promise<{ url: string, close: () => Promise<void> }>} The base URL and a function that shuts the server down.
 */
export async function startDevServer() {
  const port = await freePort();
  const server = await createServer({
    root: ROOT,
    logLevel: "warn",
    server: { host: "127.0.0.1", port, strictPort: true, hmr: false, watch: null },
  });
  await server.listen();
  return { url: `http://127.0.0.1:${port}`, close: () => server.close() };
}
