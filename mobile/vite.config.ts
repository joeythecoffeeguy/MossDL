import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({ plugins: [react()], build: { outDir: "dist", target: "chrome83" }, server: { port: 1421, strictPort: true } });
