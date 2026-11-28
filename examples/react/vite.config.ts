import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { pdfSamplePlugin } from "../shared/sample-server-plugin.js";

export default defineConfig({
  plugins: [react(), pdfSamplePlugin()],
  server: { port: 5196 },
});
