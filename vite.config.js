import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

const host = process.env.TAURI_DEV_HOST;
const rootDir = path.dirname(fileURLToPath(import.meta.url));

// https://vite.dev/config/
export default defineConfig(({ mode }) => {
  const devAiBalance = mode === "dev-ai";
  return {
    plugins: [vue()],
    resolve: {
      alias: {
        "@dev-ai-balance": path.resolve(
          rootDir,
          devAiBalance
            ? "src/dev/devAiBalance.js"
            : "src/dev/devAiBalance.stub.js",
        ),
      },
    },
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
      host: host || false,
      hmr: host
        ? {
            protocol: "ws",
            host,
            port: 1421,
          }
        : undefined,
      watch: {
        ignored: ["**/src-tauri/**"],
      },
    },
    envPrefix: ["VITE_", "TAURI_ENV_*"],
    build: {
      target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
      minify: !process.env.TAURI_ENV_DEBUG ? "oxc" : false,
      sourcemap: !!process.env.TAURI_ENV_DEBUG,
    },
  };
});
