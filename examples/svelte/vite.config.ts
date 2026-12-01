import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";
import { pdfSamplePlugin } from "../shared/sample-server-plugin.js";

export default defineConfig({
  plugins: [svelte(), pdfSamplePlugin()],
  server: { port: 5198 },
});
