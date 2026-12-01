import { defineConfig } from "vite";
import { pdfSamplePlugin } from "../shared/sample-server-plugin.js";

export default defineConfig({
  plugins: [pdfSamplePlugin()],
  server: { port: 5195 },
});
